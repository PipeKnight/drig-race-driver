//! The grid presentation before the route's start-light countdown.

mod letters;
pub(crate) mod name_fit;
mod reveal;
mod test_offer;
pub(crate) mod drift_stage;
#[cfg(not(target_os = "android"))]
pub(crate) use reveal::RIVAL_CUES;
pub(crate) use reveal::{TOUGE_CUE, noise_seed, rival_intro_cue, Grid, Intro, Reveal};
pub(crate) use test_offer::TestTarget;

use bevy::prelude::*;
use grid_formats::{binxml, game_fs, osd, pssg, xml_document};
use grid_tools::route::Route;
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
    /// Metres of one unit of the clip: centimetres under the scale of the
    /// camera's parent (`helper=anim!3`, 4 in the shipped package).
    unit: f32,
    duration: f32,
}

impl Pan {
    fn read(tree: &pssg::Tree<'_>, scene: &osd::Scene<'_>) -> Result<Self, Box<dyn Error>> {
        let root = scene.node("pause_root").ok_or("pause_root missing")?;
        let camera = scene
            .node_in(root, "camera=camera1")
            .ok_or("pan camera missing")?;
        let target = scene
            .node_in(root, "target=camera1")
            .ok_or("pan target missing")?;
        let animations = scene.root_animations(tree, root)?;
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
            unit: Vec3::from_slice(&scene.world(scene.nodes[camera].parent.unwrap_or(root))).length() * 0.01,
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
        // The clip's last key is the live driving rig; its axes are the rig's.
        let eye = base.eye
            + base.rotation * ((sample(&self.camera, frame) - sample(&self.camera, end)) * self.unit);
        let target = base.eye
            + base.rotation * ((sample(&self.target, frame) - sample(&self.camera, end)) * self.unit);
        let up = base.rotation * Vec3::Y;
        crate::camera::Shot {
            eye,
            rotation: Transform::from_translation(eye)
                .looking_at(target, up)
                .rotation,
            // The clip has a lens of its own (42.65 degrees), which the original's
            // race camera does not take (0x4EDA90) and the recordings do not show.
            fov: base.fov,
            near: base.near,
        }
    }
}

struct Source {
    prepare: f32,
    pre_lights: f32,
    hud_on: f32,
    pan_fade_off: f32,
    pan: Pan,
    reveal: Option<reveal::Reveal>,
    scripted_intro: bool,
    staged_pair: bool,
    derby: bool,
    /// A test offer's target and the slot its one car stands on.
    test_offer: Option<(TestTarget, letters::Corners)>,
    /// Whether the cars smoke while the intro's cameras run: on every grid but
    /// Shibuya's (0x59E3CD) and of the staged intros in the derby's (0x59D11A).
    smoke: bool,
    letters: Option<letters::Design>,
}

impl Source {
    fn load(root: &Path, grid: Option<reveal::Grid<'_>>) -> Result<Self, Box<dyn Error>> {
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
        let bytes = game_fs::read(root.join(crate::results_art::PACKAGES[0]))?;
        let tree = pssg::read_tree(&bytes)?;
        let scene = osd::read_scene(&tree)?;
        let scripted_intro = grid.as_ref().is_some_and(|grid| grid.intro.scripted());
        let derby = grid.as_ref().is_some_and(|grid| matches!(grid.intro, Intro::Derby(_)));
        let smoke = derby || grid.as_ref().is_some_and(|grid| !scripted_intro && grid.route.track_name() != "shibuya");
        let intro_state = grid.as_ref().map_or("race_intro", |grid| grid.intro.state());
        let staged_pair = grid.as_ref().is_some_and(|grid| matches!(grid.intro, Intro::DriftGp(_)));
        let test_offer = grid.as_ref().and_then(|grid| match grid.intro {
            Intro::TestOffer(player, target) => Some((target, player.corners)),
            _ => None,
        });
        let reveal = grid.and_then(|grid| {
            let route = grid.route;
            match reveal::Reveal::load(root, grid, &states, &tree, &scene) {
                Ok(reveal) => Some(reveal),
                Err(error) => {
                    warn!("Grid reveal unavailable for {}: {error}", route.path());
                    None
                }
            }
        });
        // The derby intro shows no driver panels; its clip lights only the event
        // title [V, original recorded on both stadium routes].
        let letters = reveal.as_ref().and_then(|reveal| {
            let design = || {
                let state = states.elements.iter().find(|node| attribute(node, "id") == Some(intro_state))
                    .ok_or("staged intro state missing")?;
                let setting = |key| seconds(attribute(state, key));
                let pair = (scripted_intro && !derby).then(|| {
                    Ok::<_, Box<dyn Error>>(crate::post_race::drift_scene::panels::Stand {
                        height: setting("info_glyph_height")?,
                        sideways: setting("info_glyph_sideways_offset")?,
                    })
                }).transpose()?;
                letters::Design::load(&tree, &scene, reveal, pair, test_offer.is_some())
            };
            design().inspect_err(|error| warn!("Race intro lettering unavailable: {error}")).ok()
        });
        Ok(Self {
            letters,
            prepare: pre
                .get("kf_wait")
                .copied()
                .ok_or("pre-race wait key missing")?,
            pre_lights: start
                .get("kf_wait_for_lights")
                .copied()
                .ok_or("start lights key missing")?,
            hud_on: seconds(attribute(pan, "osd_on_time"))?,
            pan_fade_off: seconds(attribute(pan, "fade_off_time"))?,
            pan: Pan::read(&tree, &scene)?,
            reveal,
            scripted_intro,
            staged_pair,
            derby,
            test_offer,
            smoke,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Waiting,
    Prepare,
    Reveal,
    Approach,
    FadeOut,
    Handoff(u8),
    FadeIn,
    Pan,
    PreLights,
    Lights,
}

/// How much longer the original stays black after an intro. [M] Two recordings
/// (Detroit grid and derby) are black for 1.2 s, of which the ends of the fades
/// are 0.4 s. The smoke of the standing cars lives through it (`exhaust_smoke`).
pub(crate) const BLACK_LEFT_OUT: f32 = 0.8;

/// flow.bin (docs/AUDIO_RESEARCH.md §33): `race_intro` (a race's grid intro) runs inside
/// `set_audio_intro`, so Intro; the scripted intros (`race_intro_drift`, `race_intro_dd`,
/// `race_intro_driver_offer`) run inside `set_audio_normal`. The frame delay after either sets
/// no mode, so it keeps the intro's until `pan_to_vehicle` sets StartLine. No reveal (a
/// restart, a skipped intro) sets nothing here.
fn intro_audio_mode(phase: Phase, reveals: bool, scripted: bool) -> Option<usize> {
    use grid_tools::audio_mix::{INTRO, NORMAL};
    (reveals && matches!(phase, Phase::Reveal | Phase::Approach | Phase::FadeOut | Phase::Handoff(_)))
        .then_some(if scripted { NORMAL } else { INTRO })
}

/// Which of the two intro effects the picture takes (`fepause_race_intro` or
/// `fepause_drift_intro`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Picture {
    Grid,
    Staged,
}

#[derive(Resource)]
pub(crate) struct Presentation {
    source: Source,
    phase: Phase,
    elapsed: f32,
    approach: reveal::Playback,
    voice_holds: bool,
    bars_cover_hud: bool,
    /// The bars are this intro's until they are off; later scenes show their own.
    holds_bars: bool,
    segment: u64,
    /// The segment that opens with the intro; a restart does not.
    opens: u64,
    /// The opening's `sfx` keys already played.
    opening_samples: usize,
}

impl Presentation {
    fn new(source: Source) -> Self {
        Self {
            source,
            phase: Phase::Waiting,
            elapsed: 0.,
            approach: reveal::Playback::default(),
            voice_holds: false,
            bars_cover_hud: false,
            holds_bars: true,
            segment: 0,
            opens: 0,
            opening_samples: 0,
        }
    }

    pub(crate) fn lights(&self) -> bool {
        self.phase == Phase::Lights
    }

    /// The pre-race intro's mix mode, while its reveal runs (row 215).
    pub(crate) fn intro_audio_mode(&self) -> Option<usize> {
        intro_audio_mode(self.phase, self.reveals(), self.source.scripted_intro)
    }

    fn reveals(&self) -> bool {
        self.segment == self.opens && self.source.reveal.is_some()
    }

    /// Every intro goes through black to the driving cameras (flow.bin: each
    /// `complete` leads to the same frame delay and pan). AUTHORED (owner, 30
    /// December 2026): black only as long as the two fades need, about 0.4 s; the
    /// original's black lasts [`BLACK_LEFT_OUT`] longer [M].
    fn fades_after_intro(&self) -> bool {
        self.reveals()
    }

    /// Whether an intro runs that a line can be spoken over.
    pub(crate) fn has_intro(&self) -> bool {
        self.source.reveal.is_some()
    }

    pub(crate) fn intro_cue(&self, rival_driver: Option<i32>) -> Option<&'static str> {
        let reveal = self.source.reveal.as_ref()?;
        if !self.source.scripted_intro {
            return reveal.introduces.map(|(_, reason)| reason.speech());
        }
        Some(if self.source.staged_pair {
            rival_intro_cue(rival_driver)
        } else if self.source.derby {
            // 0x5A2636.
            "DemoDerbyHighlight"
        } else if let Some((target, _)) = self.source.test_offer {
            target.cue()
        } else {
            TOUGE_CUE
        })
    }

    /// The HUD sounds of the step from phase `before` to the current one
    /// (docs/AUDIO_RESEARCH.md §55). `look`: the approach camera started its
    /// look at the focus car. The grid intro (StateRaceIntro) plays by code;
    /// the scripted intros sound through their opening's `sfx` keys.
    fn sounds(&mut self, before: Phase, look: bool) -> Vec<crate::hud_sound::Message> {
        use crate::hud_sound::Message::{Fade, Flagged, Sample, StopFlagged};
        const SLOW: &str = "raceintro_cam_move_slow";
        const FAST: &str = "raceintro_cam_move_fast";
        const SHOT: &str = "raceintro_cam_move_1shot";
        let mut out = Vec::new();
        let after = self.phase;
        if self.reveals() && let Some(reveal) = self.source.reveal.as_ref() {
            let fade = reveal.whoosh_fade_ms;
            let grid = !self.source.scripted_intro;
            // 0x59E0D7: the end of the intro's setup.
            if grid && before == Phase::Prepare && after == Phase::Reveal {
                out.push(Sample("raceintro_intro_whack".into()));
            }
            if after == Phase::Reveal || before == Phase::Reveal {
                let elapsed = if after == Phase::Reveal { self.elapsed } else { reveal.duration };
                let fired: Vec<_> = reveal.opening_samples(elapsed).skip(self.opening_samples)
                    .map(|name| Sample(name.to_owned())).collect();
                self.opening_samples += fired.len();
                out.extend(fired);
            }
            // The `reveal_end` cue, 0x59BE60.
            if grid && before == Phase::Reveal && after == Phase::Approach {
                out.extend([Fade(SLOW, fade), Fade(FAST, 0), Flagged(FAST), Fade(SHOT, 0), Flagged(SHOT)]);
            }
            // The `trigger_distance` look, 0x597E30.
            if grid && look {
                out.extend([Fade(FAST, fade), Fade(SLOW, 0), Flagged(SLOW)]);
            }
            // The hand-over to the cameras, 0x58BAF0 and 0x598180.
            let intro = |phase| phase == Phase::Approach || !grid && phase == Phase::FadeOut;
            if intro(before) && !intro(after) {
                if grid {
                    out.extend([Fade(FAST, fade), Fade(SLOW, fade)]);
                }
                out.push(StopFlagged);
            }
        }
        // `BeginStartLightSequence`, 0x424B90.
        if before != Phase::Lights && after == Phase::Lights {
            out.push(StopFlagged);
        }
        out
    }

    fn uses_drift_stage(&self) -> bool {
        self.source.staged_pair && self.stages_intro_actors()
    }

    fn stages_intro_actors(&self) -> bool {
        self.source.scripted_intro && self.reveals()
            && matches!(self.phase, Phase::Waiting | Phase::Prepare | Phase::Reveal | Phase::Approach | Phase::FadeOut)
    }

    fn reset(&mut self, segment: u64) {
        self.phase = Phase::Waiting;
        self.elapsed = 0.;
        self.approach = reveal::Playback::default();
        self.voice_holds = false;
        self.bars_cover_hud = false;
        self.holds_bars = true;
        self.segment = segment;
        self.opening_samples = 0;
    }

    /// The start state S (drv+0x3168) the start controller holds `car` at
    /// (port car index: 0 is the player) in the current phase
    /// (FIRST_CORNER_LIVE §24): the intro's own writes while it runs
    /// ([`reveal::Reveal::start_state`]); S = 1 during the pan (its enter
    /// 0x57A840); S = 0 after each camera state's exit (0x58BAF0, 0x598180,
    /// 0x57A9C0), so through the pre-light wait and the lights, and with
    /// the head cam from the intro's exit on. The exit waits for the fade to
    /// black (0x57DB70), so S stays 1 while the picture fades. Nothing writes S before the
    /// intro's enter [I: 0]. A restart and the no-intro disciplines skip
    /// the intro and take the pan's S = 1 only.
    pub(crate) fn start_state(&self, car: usize) -> u8 {
        match self.phase {
            Phase::Reveal | Phase::Approach if self.reveals() => self
                .source
                .reveal
                .as_ref()
                .map_or(grid_tools::ai_driver::START_STATE_AT_LIGHTS, |reveal| {
                    reveal.start_state(&self.approach, car)
                }),
            // The intro's end puts every car at 1, before the picture fades.
            Phase::FadeOut if self.reveals() => 1,
            Phase::Pan => 1,
            _ => grid_tools::ai_driver::START_STATE_AT_LIGHTS,
        }
    }

    pub(crate) fn camera_locked(&self) -> bool {
        matches!(self.phase, Phase::Waiting | Phase::Prepare | Phase::Reveal | Phase::Approach
            | Phase::FadeOut | Phase::Handoff(_) | Phase::FadeIn | Phase::Pan)
    }

    pub(crate) fn uses_pan_camera(&self, head_cam: bool) -> bool {
        self.phase == Phase::Pan
            || matches!(self.phase, Phase::Waiting | Phase::Prepare | Phase::Handoff(_)) && !head_cam
    }

    // The HUD cue can precede the end of the pan. Let the bars clear
    // before the cue, and respect their slower clock on a stalled frame.
    fn release_bars(&mut self, bars: &mut crate::transition::Borders) {
        if !self.holds_bars {
            return;
        }
        let approaching = self.phase == Phase::Pan
            && self.elapsed + crate::transition::BORDER_SECONDS >= self.source.hud_on;
        // After an intro they leave while the picture is black (0x58BAF0).
        if approaching || self.behind_black() || matches!(self.phase, Phase::FadeIn | Phase::PreLights | Phase::Lights) {
            bars.slide_off();
        }
        self.bars_cover_hud = !bars.off();
        self.holds_bars = !bars.off();
    }

    pub(crate) fn hud_hidden(&self) -> bool {
        self.bars_cover_hud || (self.camera_locked() && self.phase != Phase::FadeIn
            && (self.phase != Phase::Pan || self.elapsed < self.source.hud_on))
    }

    pub(crate) fn framed_reveal(&self, aspect: f32) -> Option<crate::camera::Shot> {
        Some(crate::camera::front_end_scene(self.reveal_shot()?, aspect))
    }

    /// The views in which the names beside the cars are read
    /// ([`reveal::Reveal::reading`]), as a window of `aspect` shows them.
    fn reading(&self, aspect: f32, voice: f32, driving: &crate::Driving) -> Vec<crate::camera::Shot> {
        let Some(reveal) = &self.source.reveal else { return Vec::new() };
        let body = reveal.introduces.and_then(|(car, _)| place_of(driving, car));
        // Steps as fine as the game's; every third view is enough to place lines.
        let views = reveal.reading(voice, driving.runtime.track(), body, 1. / 60.);
        views.iter().step_by(3).chain(views.last()).copied()
            .map(|shot| crate::camera::front_end_scene(shot, aspect)).collect()
    }

    /// The time of the intro's lettering, which stands in the
    /// scene from its first frame until the camera leaves the grid.
    fn letters_frame(&self) -> Option<f32> {
        let reveal = self.source.reveal.as_ref()?;
        if !self.reveals() {
            return None;
        }
        match self.phase {
            Phase::Waiting | Phase::Prepare => Some(0.),
            Phase::Reveal => Some(self.elapsed),
            Phase::Approach | Phase::FadeOut => Some(reveal.duration + self.approach.seconds()),
            _ => None,
        }
    }

    /// The picture effect of the intro's cameras. The in-game cameras bring the
    /// race's own back (0x607BC0 names `Effect_0000` for their view every frame).
    pub(crate) fn intro_picture(&self) -> Option<Picture> {
        self.reveal_shot()?;
        Some(if self.source.scripted_intro { Picture::Staged } else { Picture::Grid })
    }

    /// Whether the standing cars smoke: from the end of the intro's setup to its
    /// exit, which ends the emission (0x58BE8E, 0x598698). In two recordings the
    /// last smoke is gone 7 s after the fade to black begins, as if it ended there.
    pub(crate) fn cars_smoke(&self) -> bool {
        self.source.smoke && self.reveals() && matches!(self.phase, Phase::Reveal | Phase::Approach)
    }

    /// Whether the picture is wholly black between an intro and the start.
    pub(crate) fn behind_black(&self) -> bool {
        self.reveals() && matches!(self.phase, Phase::Handoff(_))
    }

    pub(crate) fn reveal_shot(&self) -> Option<crate::camera::Shot> {
        if !self.reveals() {
            return None;
        }
        let reveal = self.source.reveal.as_ref()?;
        let elapsed = match self.phase {
            Phase::Waiting | Phase::Prepare => 0.,
            Phase::Reveal => self.elapsed,
            Phase::Handoff(_) if self.fades_after_intro() => return None,
            Phase::Approach | Phase::FadeOut | Phase::Handoff(_) => return Some(reveal.approach_shot(&self.approach)),
            _ => return None,
        };
        Some(reveal.shot(elapsed))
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

    fn advance(
        &mut self,
        dt: f32,
        ready: bool,
        head_cam: bool,
        scene: Option<(&grid_tools::track::Track, Option<Vec3>)>,
    ) {
        if !ready || self.lights() {
            return;
        }
        let next_view = if head_cam { Phase::PreLights } else { Phase::Pan };
        let handoff = if self.source.scripted_intro { Phase::Handoff(2) } else { next_view };
        if self.phase == Phase::Waiting {
            self.phase = Phase::Prepare;
        } else if self.phase == Phase::FadeOut {
            // Called only once the picture is black.
            self.phase = Phase::Handoff(2);
        } else if self.phase == Phase::FadeIn {
            self.phase = Phase::PreLights;
        } else if let Phase::Handoff(frames) = self.phase {
            self.phase = match frames {
                1 if head_cam && self.fades_after_intro() => Phase::FadeIn,
                1 => next_view,
                _ => Phase::Handoff(frames - 1),
            };
            self.elapsed = 0.;
        } else {
            self.elapsed += dt;
            let (duration, next) = match self.phase {
                Phase::Prepare => (self.source.prepare, if self.reveals() { Phase::Reveal } else { handoff }),
                Phase::Reveal => (self.source.reveal.as_ref().unwrap().duration, Phase::Approach),
                Phase::Approach => {
                    let (track, focus) = scene.map_or((None, None), |(track, focus)| (Some(track), focus));
                    if self.source.reveal.as_ref().unwrap().advance_approach(&mut self.approach, dt, focus, track, self.voice_holds)
                        && !(self.voice_holds && self.source.scripted_intro)
                    {
                        self.elapsed = 0.;
                        self.phase = Phase::FadeOut;
                    }
                    return;
                }
                Phase::Pan => (self.source.pan.duration, Phase::PreLights),
                Phase::PreLights => (self.source.pre_lights, Phase::Lights),
                _ => return,
            };
            if self.elapsed + f32::EPSILON >= duration {
                self.elapsed = (self.elapsed - duration).max(0.);
                self.phase = next;
                if next == Phase::Approach && let Some((track, _)) = scene {
                    self.source.reveal.as_ref().unwrap().begin_approach(&mut self.approach, track);
                }
            }
        }
    }
}

/// The shared staged results camera and the selected state's timing.
pub(crate) fn drift_results(
    root: &Path,
    grid: Grid<'_>,
    state_id: &str,
) -> Result<crate::post_race::drift_scene::Source, Box<dyn Error>> {
    use crate::post_race::drift_scene::{self, panels};

    let states = game_fs::read(root.join("system/states.bin"))?;
    let states = binxml::read(&states)?;
    let bytes = game_fs::read(root.join(crate::results_art::PACKAGES[0]))?;
    let tree = pssg::read_tree(&bytes)?;
    let scene = osd::read_scene(&tree)?;
    let reveal = Reveal::load_results(root, grid, &states, &tree, &scene, state_id)?;
    let stingers = crate::post_race::drift_scene::stingers(&tree, &scene)?;
    let state = states
        .elements
        .iter()
        .find(|n| attribute(n, "id") == Some(state_id))
        .ok_or("staged results state missing")?;
    let time = |key| seconds(attribute(state, key));
    Ok(drift_scene::Source {
        reveal,
        timing: drift_scene::Timing {
            score_delay: time("pre_score_count_delay")?,
            countup: time("points_countup_time")?,
            text_delay: time("pre_result_text_delay")?,
            pre_fade: time("pre_fade_timeout")?,
        },
        stingers,
        panels: panels::Design::load(&tree, &scene, panels::Stand {
            height: time("info_glyph_height")?,
            sideways: time("info_glyph_sideways_offset")?,
        }),
    })
}

pub(crate) fn install(
    app: &mut App,
    root: &Path,
    reveal_grid: Option<Grid<'_>>,
) -> Result<(), Box<dyn Error>> {
    let source = Source::load(root, reveal_grid)?;
    let staged_pair = source.staged_pair;
    app.insert_resource(Presentation::new(source))
        .add_systems(PreUpdate, advance);
    if staged_pair {
        app.add_systems(PostUpdate, drift_stage::show_rival
            .before(bevy::transform::TransformSystems::Propagate)
            .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate));
    }
    crate::transition::borders(app);
    app.insert_resource(crate::transition::Borders::over_scene());
    Ok(())
}

/// Presents the start of another match on the same track: its pair is
/// introduced like the first one. `restart_leg` leads back to the start of
/// flow.bin's pre-race states, and `skip_race_intro` never skips [D].
#[cfg(not(target_os = "android"))]
pub(crate) fn begin_again(world: &mut World, root: &Path, grid: Grid<'_>, segment: u64) -> Result<(), Box<dyn Error>> {
    let source = Source::load(root, Some(grid))?;
    world.insert_resource(Presentation { opens: segment, segment, ..Presentation::new(source) });
    world.insert_resource(crate::transition::Borders::over_scene());
    Ok(())
}

/// The intro's title and driver panels, once the field and its names are known.
pub(crate) fn install_letters(
    app: &mut App, root: &Path, route: &Route, profile: &crate::settings::Settings,
    driving: &crate::Driving, career_result: Option<&Path>,
) -> Result<(), Box<dyn Error>> {
    if !app.world().contains_resource::<Presentation>() {
        return Ok(());
    }
    letters::plugin(app);
    letter(app.world_mut(), root, route, profile, driving, career_result)
}

pub(crate) fn letter(
    world: &mut World, root: &Path, route: &Route, profile: &crate::settings::Settings,
    driving: &crate::Driving, career_result: Option<&Path>,
) -> Result<(), Box<dyn Error>> {
    let Some(mut presentation) = world.get_resource_mut::<Presentation>() else { return Ok(()) };
    let Some(design) = presentation.source.letters.take() else { return Ok(()) };
    let grid_intro = !presentation.source.scripted_intro;
    let reveal = presentation.source.reveal.as_ref().ok_or("lettering without an intro")?;
    let zone = reveal.lighting().ok_or("race intro has no lighting cue")?.to_owned();
    let test_offer = presentation.source.test_offer;
    let introduced = reveal.introduced.map(|shown| -> Result<_, Box<dyn Error>> {
        let body = if shown.car == 0 { Some(&driving.runtime) } else {
            driving.opponents.as_ref().and_then(|field| field.multi.cars.get(shown.car))
        }.ok_or("the introduced car is missing")?;
        let marker = grid_tools::start_grid::StartGrid::read(root, route)?.slot(&format!("slot_{:02}", shown.slot))?;
        Ok((Mat4::from_cols_array(&body.pose()), marker.corners))
    }).transpose()?;
    let stage = world.get_resource::<drift_stage::Stage>()
        .map(|pair| (pair.markers.each_ref().map(|marker| marker.corners), [pair.player_pose, pair.rival_pose]));
    let touge = world.get_resource::<drift_stage::LoadedPair>()
        .map(|pair| (pair.markers.each_ref().map(|marker| marker.corners), [pair.player_pose, pair.rival_pose]));
    // A test offer's one car stands on its own slot.
    let alone = test_offer.map(|(_, corners)| ([corners; 2], [Mat4::from_cols_array(&driving.runtime.pose()); 2]));
    let race = letters::Race {
        grid_intro,
        test_offer: test_offer.map(|(target, _)| target),
        route,
        event: career_result.and(profile.career_event).map(|event| {
            let result = crate::career_screen::ResultPath::new(career_result.unwrap().to_owned(), None);
            // A driver offer is one race.
            (event, result.round().map_or(0, |(_, round)| round))
        }),
        discipline: profile.discipline.as_deref(),
    };
    // Taken out while the panels are added to the world, then put back.
    let (Some(roster), Some(labels)) = (
        world.remove_resource::<crate::post_race::DriverRoster>(),
        world.remove_resource::<crate::pause_menu::Labels>(),
    ) else {
        return Err("race intro lettering needs the driver roster".into());
    };
    let placed = letters::place(design, world, root, &zone, &race, letters::Cast {
        track: driving.runtime.track(), roster: &roster, labels: &labels, profile,
        touge: touge.is_some(), pair: stage.or(touge).or(alone), introduced,
    });
    world.insert_resource(roster);
    world.insert_resource(labels);
    placed
}

/// Where the body of a car on the grid stands.
fn place_of(driving: &crate::Driving, car: usize) -> Option<Vec3> {
    let runtime = if car == 0 { &driving.runtime } else { driving.opponents.as_ref()?.multi.cars.get(car)? };
    Some(Vec3::from_slice(&runtime.pose()[12..15]))
}

type IntroScene<'w, 's> = (
    Option<Res<'w, crate::camera::Cameras>>,
    Option<ResMut<'w, crate::transition::Fade>>,
    Option<Res<'w, drift_stage::Stage>>,
    Option<Res<'w, drift_stage::LoadedPair>>,
    Local<'s, bool>,
);

type IntroAudio<'w, 's> = (
    Option<ResMut<'w, crate::speech_sound::IntroVoice>>,
    crate::engine_sound::Listening<'w, 's>,
    Option<Res<'w, crate::engine_sound::AudioMode>>,
    Option<Res<'w, crate::hud_sound::HudSink>>,
);

fn advance(
    time: Res<Time<Real>>,
    mut driving: ResMut<crate::Driving>,
    trial: Res<crate::time_trial::Trial>,
    (cameras, mut fade, stage, touge, mut staging): IntroScene,
    mut borders: ResMut<crate::transition::Borders>,
    mut presentation: ResMut<Presentation>,
    (mut voice, listening, mode, sink): IntroAudio,
) {
    use crate::transition::Speed;

    if presentation.segment != driving.segment {
        if presentation.fades_after_intro()
            && matches!(presentation.phase, Phase::FadeOut | Phase::Handoff(_) | Phase::FadeIn | Phase::Pan)
            && let Some(fade) = fade.as_deref_mut().filter(|fade| !fade.loading && !fade.leaving())
        {
            fade.fade_to_clear(Speed::Normal, "discipline_intro_restart");
        }
        presentation.reset(driving.segment);
        *borders = crate::transition::Borders::over_scene();
    }
    let before = presentation.phase;
    let head_cam = cameras.as_deref().is_some_and(crate::camera::Cameras::is_head_cam);
    let wait_for_fade = head_cam
        && (matches!(before, Phase::Handoff(_)) || before == Phase::Prepare && !presentation.reveals());
    let ready = !driving.paused
        && driving.failure.is_none()
        && matches!(
            trial.state.phase(),
            grid_tools::time_trial::Phase::Countdown(_)
        )
        && fade.as_deref().is_none_or(|fade| {
            !fade.loading && !fade.leaving()
                && match before {
                    Phase::FadeOut => fade.is_black(),
                    Phase::FadeIn => fade.done(),
                    _ => !wait_for_fade || fade.done(),
                }
        });
    // Keep a stalled frame from consuming the visible camera pass.
    let focus_car = presentation.source.reveal.as_ref().and_then(|reveal| reveal.introduces).map(|(car, _)| car);
    let focus = if ready && before == Phase::Approach {
        focus_car.and_then(|car| place_of(&driving, car))
    } else {
        None
    };
    let was_looking = presentation.approach.looking();
    let scene = (ready && matches!(before, Phase::Reveal | Phase::Approach))
        .then(|| (driving.runtime.track(), focus));
    let dt = time.delta_secs().min(0.1);
    presentation.voice_holds = ready && voice.as_mut().is_some_and(|voice| voice.advance(dt));
    presentation.advance(dt, ready, head_cam, scene);
    let look = !was_looking && presentation.approach.looking();
    for message in presentation.sounds(before, look) {
        if let Some(sink) = &sink {
            sink.send(message);
        }
    }
    // A harness without the overlay has no system advancing the bars.
    if fade.is_some() && presentation.holds_bars {
        presentation.release_bars(&mut borders);
    }
    if let Some(voice) = voice.as_mut() {
        // A scripted intro speaks from its opening, a grid's as the camera
        // turns to the car (0x597E30).
        let due = if presentation.source.scripted_intro {
            before == Phase::Prepare && presentation.phase == Phase::Reveal
        } else {
            look
        };
        if due {
            voice.start();
        }
        let active = ready && matches!(presentation.phase, Phase::Reveal | Phase::Approach);
        voice.update(&listening, mode.as_deref(), active);
    }
    if let Some(fade) = fade.as_deref_mut() {
        match (before, presentation.phase) {
            (Phase::Approach, Phase::FadeOut) => fade.fade_to_black(Speed::Normal, "discipline_intro"),
            (Phase::Handoff(1), Phase::FadeIn) => fade.fade_to_clear(Speed::Normal, "discipline_intro_head_cam"),
            (Phase::Pan, after)
                if ready && presentation.fades_after_intro() && fade.is_black()
                    && (after != Phase::Pan || presentation.elapsed >= presentation.source.pan_fade_off) =>
            {
                fade.fade_to_clear(Speed::Normal, "discipline_intro_pan");
            }
            _ => {}
        }
    }
    // The post-race results scene can stage the car again independently.
    let poses = stage.filter(|_| presentation.uses_drift_stage())
        .map(|stage| (stage.player_pose, None))
        .or_else(|| touge.filter(|_| presentation.stages_intro_actors())
            .map(|pair| (pair.player_pose, Some(pair.rival_pose))));
    if poses.is_some() || *staging {
        if *staging && poses.is_none() {
            log_line!("race_start_drift_stage event=restored segment={} tick={}", driving.segment, driving.runtime.ticks);
        }
        driving.shown.stage = poses.zip(presentation.source.reveal.as_ref())
            .map(|((player, rival), reveal)| drift_stage::Poses { player, rival, locks: reveal.wheel_locks });
    }
    *staging = poses.is_some();
    if look && let Some(car) = focus_car {
        log_line!("race_start_presentation segment={} focus={} tick={}", driving.segment, car, driving.runtime.ticks);
    }
    if before != presentation.phase {
        log_line!(
            "race_start_presentation segment={} phase={:?} tick={} time_s={:.4}",
            driving.segment,
            presentation.phase,
            driving.runtime.ticks,
            time.elapsed_secs_f64(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Row 215: a grid intro is heard in the Intro mix, a scripted one in Normal, through the
    /// frame delay after it; the pre-race wait, the pan and the lights set nothing here.
    #[test]
    fn the_race_intro_is_heard_in_the_intro_mix() {
        use grid_tools::audio_mix::{INTRO, NORMAL};
        for phase in [Phase::Reveal, Phase::Approach, Phase::Handoff(2), Phase::Handoff(1)] {
            assert_eq!(intro_audio_mode(phase, true, false), Some(INTRO));
            assert_eq!(intro_audio_mode(phase, true, true), Some(NORMAL));
            assert_eq!(intro_audio_mode(phase, false, false), None);
        }
        for phase in [Phase::Waiting, Phase::Prepare, Phase::Pan, Phase::PreLights, Phase::Lights] {
            assert_eq!(intro_audio_mode(phase, true, false), None);
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn race_start_samples_shipped_pan_and_waits_before_lights() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let source = Source::load(&root, None).unwrap();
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
        // 7.5 m ahead of the driving view and 1.6 m above it: over the road before the car.
        let start = base.rotation.inverse() * (first.eye - base.eye);
        assert!(start.abs_diff_eq(Vec3::new(0., 1.59, -7.48), 0.02), "{start}");
        assert_eq!(first.fov, base.fov);
        let last = source.pan.shot(source.pan.duration, base);
        assert!(last.eye.abs_diff_eq(base.eye, 1e-5));
        assert!(last.rotation.abs_diff_eq(base.rotation, 1e-5));
        assert!((last.fov - base.fov).abs() < 1e-5);
        let mut p = Presentation::new(source);
        p.advance(3., false, false, None);
        assert_eq!(p.phase, Phase::Waiting);
        p.advance(0., true, false, None);
        assert_eq!(p.phase, Phase::Prepare);
        assert_eq!(p.start_state(1), 0);
        p.advance(0.1, true, false, None);
        assert_eq!(p.phase, Phase::Pan);
        // Pan enter 0x57A840 holds the field at S = 1 (throttle 0).
        assert_eq!(p.start_state(1), 1);
        p.advance(1.7, true, false, None);
        let mut bars = crate::transition::Borders::over_scene();
        p.release_bars(&mut bars);
        bars.advance(0.2); // a slow frame: the overlay clamps its step
        assert!(p.hud_hidden());
        p.advance(0.2, true, false, None);
        p.release_bars(&mut bars);
        assert!(p.hud_hidden(), "bars still cover the dials at the HUD cue");
        for _ in 0..6 {
            bars.advance(0.05);
            p.release_bars(&mut bars);
        }
        assert!(bars.off());
        assert!(!p.hud_hidden() && p.camera_locked());
        // The closing scene's bars stay.
        let mut closing = crate::transition::Borders::over_scene();
        p.release_bars(&mut closing);
        closing.advance(1.);
        assert!(!closing.off() && !p.hud_hidden());
        p.advance(0.6, true, false, None);
        assert_eq!(p.phase, Phase::PreLights);
        // The staged results show their own bars after the race.
        let mut results = crate::transition::Borders::over_scene();
        p.release_bars(&mut results);
        results.advance(1.);
        assert!(!results.off() && !p.bars_cover_hud);
        // Pan exit 0x57A9C0 restores S = 0 (full throttle) up to the go.
        assert_eq!(p.start_state(1), 0);
        p.advance(0.99, true, false, None);
        assert!(!p.lights());
        p.advance(5., false, false, None);
        assert!(!p.lights());
        p.advance(0.02, true, false, None);
        assert!(p.lights());
        assert_eq!(p.start_state(1), 0);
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
                p.advance(0.25, true, false, None);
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
        let mut p = Presentation::new(Source::load(&root, None).unwrap());
        p.advance(0., true, true, None);
        assert_eq!(p.phase, Phase::Prepare);
        assert!(p.camera_locked() && p.hud_hidden());
        assert!(!p.uses_pan_camera(true));
        assert_eq!(p.start_state(1), 0);
        p.advance(0.1, true, true, None);
        assert_eq!(p.phase, Phase::PreLights);
        // No pan state: nothing writes S, the field stays at S = 0.
        assert_eq!(p.start_state(1), 0);
        assert!(!p.hud_hidden() && !p.uses_pan_camera(true));
        p.advance(0.99, true, true, None);
        assert!(!p.lights());
        p.advance(0.01, true, true, None);
        assert!(p.lights());
    }

    /// Row 568: `race_intro_dd` on both stadium routes, from the standing grid.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_derby_intro_plays_its_own_clip_line_and_camera_sound() {
        use grid_tools::{route, track::Track};

        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for (path, player_slot) in [("route_8", 0), ("route_9", 7)] {
            let route = route::Route::new(&format!("tracks/usa/detroit/{path}")).unwrap();
            let track = Track::read(&game_fs::read(root.join(route.file("track.jpk"))).unwrap()).unwrap();
            let grids = game_fs::read(root.join(route.file("grids.pssg"))).unwrap();
            let tree = pssg::read_tree(&grids).unwrap();
            let pair = [0, 1].map(|slot: usize| {
                grid_formats::grid::read_slot(&tree, format!("slot_{slot:02}").as_bytes(), route.subroute()).unwrap()
            });
            let source = Source::load(&root, Some(Grid {
                route: &route, track: &track, cars: 8, player_slot, introduces: None, intro: Intro::Derby(&pair),
            })).unwrap();
            let reveal = source.reveal.as_ref().expect("the derby reveal loads");
            assert_eq!(reveal.opening.name, "dd_intro_reveal");
            // No driver panels, as in the original.
            assert!(!source.letters.as_ref().unwrap().has_pair() && reveal.lighting() == Some("race_intro"));
            let duration = reveal.duration;
            let mut p = Presentation::new(source);
            assert_eq!(p.intro_cue(None), Some("DemoDerbyHighlight"));
            assert!(p.stages_intro_actors() && !p.uses_drift_stage());
            assert_eq!(p.intro_picture(), Some(Picture::Staged));
            p.advance(0., true, false, None);
            p.advance(0.1, true, false, None);
            assert_eq!((p.phase, p.start_state(0), p.start_state(7)), (Phase::Reveal, 3, 3));
            assert!(p.cars_smoke());
            let middle = (Vec3::from_array(pair[0].center) + Vec3::from_array(pair[1].center)) * 0.5;
            let (mut heard, mut eyes, mut frames) = (Vec::new(), vec![p.reveal_shot().unwrap().eye], 0);
            while matches!(p.phase, Phase::Reveal | Phase::Approach) && frames < 900 {
                let before = p.phase;
                p.advance(1. / 30., true, false, None);
                heard.extend(p.sounds(before, false));
                if let Some(shot) = p.reveal_shot() {
                    assert!(shot.eye.is_finite() && shot.rotation.is_normalized());
                    // The front row stays in front of the camera.
                    let ahead = (shot.rotation * Vec3::NEG_Z).dot((middle - shot.eye).normalize());
                    assert!(ahead > 0.6, "{path} frame {frames}: {ahead}");
                    eyes.push(shot.eye);
                }
                frames += 1;
            }
            println!("{path}: reveal {duration:.2}s, scene {:.2}s, eye {:?} -> {:?}, heard {heard:?}",
                frames as f32 / 30., eyes[0], eyes.last().unwrap());
            assert_eq!(p.phase, Phase::FadeOut);
            use crate::hud_sound::Message::Sample;
            assert_eq!(heard, [Sample("raceintro_cam_move_1shot".into())], "{path}");
            // The camera stays above the road and near the front row.
            assert!(eyes.iter().all(|eye| eye.y > middle.y - 0.5 && eye.distance(middle) < 25.), "{path}");
            assert!(eyes[0].distance(*eyes.last().unwrap()) > 1., "{path}");
            assert!(!p.cars_smoke() && !p.behind_black());
            p.advance(0.1, true, false, None);
            assert_eq!(p.phase, Phase::Handoff(2));
            assert!(p.behind_black());
        }
    }

    /// Rows 925 and 928: every driver's test offer opens on its own scene,
    /// with the target beside the car and the line for its task.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_test_offer_opens_on_its_car_and_target() {
        use crate::post_race::drift_scene::panels::Stand;
        use grid_tools::{car::Car, career::{data::Catalogue, rules}, route, source_vehicle::Runtime};

        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let db = grid_tools::read_database(&root).unwrap();
        let cat = Catalogue::from_database(&db).unwrap();
        let routes = crate::career_screen::track_routes(&db);
        let bank = grid_tools::speech::Bank::load(&root).unwrap();
        let labels = crate::pause_menu::Labels::load(&root);
        let mut seen = std::collections::BTreeMap::new();
        for offer in cat.driver_offers.values().filter(|offer| rules::is_test_offer(offer)) {
            for star in 0..6 {
                let target = TestTarget::of(offer, star).unwrap_or_else(|| panic!("offer {} star {star}", offer.id));
                assert_eq!(TestTarget::parse(&target.to_string()), Some(target));
            }
            let target = TestTarget::of(offer, 3).unwrap();
            let [task, value] = target.texts(&labels, false);
            assert!(!task.contains('_') && !value.contains('_') && value.starts_with(|c: char| c.is_ascii_digit()), "{task} {value}");
            assert!(bank.speeches.iter().any(|line| line.name == target.cue() && !line.variations.is_empty()));
            for race in &offer.races {
                if let Some(path) = routes.get(&race.track_model_id) {
                    seen.entry(path.clone()).or_insert((offer, target, task.clone(), value.clone()));
                }
            }
        }
        assert!(!seen.is_empty());
        for (path, (offer, target, task, value)) in seen {
            let Ok(route) = route::Route::new(&path) else { continue };
            if !root.join(route.file("grids.pssg")).exists() { continue }
            let marker = drift_stage::slot(&root, &route, 0).unwrap();
            let car = Car::new(&cat.vehicles[&offer.vehicle_id.unwrap()].stem).unwrap();
            let runtime = Runtime::load(&root, &route, &car, "slot_00", 200679).unwrap();
            let track = runtime.track();
            let pose = Mat4::from_cols_array(&runtime.pose());
            let body = pose.w_axis.truncate();
            const STARTS: u16 = 8;
            let (mut before, mut end) = (Vec2::ZERO, Vec2::ZERO);
            for start in 0..STARTS {
                let mut source = Source::load(&root, Some(Grid {
                    route: &route, track, cars: 1, player_slot: 0, introduces: None,
                    intro: Intro::TestOffer(&marker, target),
                })).unwrap();
                // The view sways from a random start, a tenth of the screen at San Francisco.
                source.reveal.as_mut().unwrap_or_else(|| panic!("{path}: no intro")).set_start(start * 2657);
                let reveal = source.reveal.as_ref().unwrap();
                let letters = source.letters.as_ref().unwrap();
                assert!(letters.target_panel().is_some() && !letters.has_pair());
                // The panel stands left of the car, over the ground.
                let states = game_fs::read(root.join("system/states.bin")).unwrap();
                let states = binxml::read(&states).unwrap();
                let state = states.elements.iter().find(|node| attribute(node, "id") == Some("race_intro_driver_offer")).unwrap();
                let setting = |key| seconds(attribute(state, key)).unwrap();
                let stand = Stand { height: setting("info_glyph_height"), sideways: setting("info_glyph_sideways_offset") };
                let panel = stand.beside(stand.level(track, marker.corners).unwrap(), marker.corners, pose, false).w_axis.truncate();
                let (name, opening) = (reveal.opening.name.clone(), reveal.duration);
                let mut p = Presentation::new(source);
                assert_eq!(p.intro_cue(None), Some(target.cue()));
                assert!(p.fades_after_intro() && !p.uses_drift_stage());
                p.advance(0., true, false, None);
                p.advance(0.1, true, false, None);
                assert_eq!(p.phase, Phase::Reveal);
                let (mut heard, mut frames, mut on_screen) = (Vec::new(), 0, Vec::new());
                let screen = |shot: crate::camera::Shot, point: Vec3| {
                    let seen = shot.rotation.inverse() * (point - shot.eye);
                    Vec2::new(seen.x * 9. / 16., seen.y) / (-seen.z * (shot.fov * 0.5).tan())
                };
                let (mut fovs, mut last) = (Vec::new(), None);
                while matches!(p.phase, Phase::Reveal | Phase::Approach) && frames < 900 {
                    let before = p.phase;
                    p.advance(1. / 30., true, false, Some((track, None)));
                    heard.extend(p.sounds(before, false));
                    if let Some(shot) = p.reveal_shot() {
                        assert!(shot.eye.is_finite() && shot.rotation.is_normalized(), "{path} frame {frames}");
                        let ahead = |point: Vec3| (shot.rotation * Vec3::NEG_Z).angle_between(point - shot.eye).to_degrees();
                        on_screen.push(screen(shot, body));
                        fovs.push(shot.fov.to_degrees());
                        last = Some((shot.eye.distance(body), ahead(body), ahead(panel)));
                    }
                    frames += 1;
                }
                // Every half second, as in the recording of offer 16.
                let seen: Vec<_> = on_screen.iter().step_by(15).collect();
                println!("{path} start {start} offer {}: {task} {value}, {name} {opening:.2} s of {:.2} s, car on the screen {seen:.2?}, \
                    fov {:.1} -> {:.1}, last (m, deg car, deg panel) {last:?}, heard {heard:?}",
                    offer.id, frames as f32 / 30., fovs[0], fovs.last().unwrap());
                assert_eq!(p.phase, Phase::FadeOut, "{path}");
                let points = [on_screen[on_screen.len() * 5 / 9], *on_screen.last().unwrap()];
                assert!(points[0].x > 0. && points[1].x < 0. && points.iter().all(|p| p.y < 0.), "{path} start {start}: {points:?}");
                before += points[0] / f32::from(STARTS);
                end += points[1] / f32::from(STARTS);
            }
            // [V] The recording: the car comes up right of the middle, below the target, and ends left of it.
            // The point is the body's, so it lies nearer to the middle than the car's nose.
            assert!(before.x > 0.05 && end.x < -0.05 && end.x > -0.5, "{path}: {before} {end}");
            assert!(before.y.max(end.y) < -0.05 && before.y.min(end.y) > -0.5, "{path}: {before} {end}");
        }
    }

    /// Rows 613 and 580: the opening camera of a grid intro sees the title, on
    /// the generic camera group and on the tracks' own ones, and the introduced
    /// car's panel stands beside it.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_kind_of_grid_intro_shows_its_title_and_the_introduced_driver() {
        use crate::{post_race::drift_scene::panels::Stand, scene_letters::Field};
        use grid_tools::{career::intro::Reason, track::Track};

        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        // Path, inverted grid.
        for (path, inverted) in [
            ("usa/detroit/route_0", true),
            ("japan/shibuya/route_1", false),
            ("europe/spa_francorchamps/route_1", true),
            ("europe/spa_francorchamps/route_3", false),
            ("europe/milan/route_0", false),
            ("europe/milan/route_3", false),
            ("usa/san_fran/route_0", false),
            ("usa/san_fran/route_4", false),
        ] {
            let route = Route::new(&format!("tracks/{path}")).unwrap();
            let track = Track::read(&game_fs::read(root.join(route.file("track.jpk"))).unwrap()).unwrap();
            let source = Source::load(&root, Some(Grid {
                route: &route, track: &track, cars: 12, player_slot: 11,
                introduces: Some((4, Reason::EventLeader)), intro: Intro::Grid,
            })).unwrap();
            let design = source.letters.as_ref().expect("the lettering loads");
            let (title, anchor) = design.title();
            let edges: Vec<_> = title.layouts().map(|(field, layout, bounds)| {
                assert_eq!(layout.h_align, 2, "{path}: {field:?} is centred");
                bounds[3] - bounds[0]
            }).collect();
            assert!(edges.iter().all(|width| (width - 370.).abs() < 0.1), "{path}: {edges:?}");
            let lines = [Field::Round, Field::TrackName, Field::TrackType].map(|field| title.middle(anchor, field));
            assert!(lines[0].y > lines[1].y && lines[1].y > lines[2].y, "{path}: {lines:?}");
            assert!((lines[0] - lines[1]).with_y(0.).length() < 0.1, "{path}: {lines:?}");
            let reveal = source.reveal.as_ref().unwrap();
            let seen = (0..20).filter(|step| {
                let shot = reveal.shot(reveal.duration * *step as f32 / 20.);
                let local = shot.rotation.inverse() * (lines[1] - shot.eye);
                let up = (shot.fov / 2.).tan();
                local.z < -0.5 && local.y.abs() < -local.z * up && local.x.abs() < -local.z * up * 16. / 9.
            }).count();
            println!("{path}: title {:?}, seen {seen} of 20 steps", lines[1]);
            assert!(seen >= 8, "{path}: the camera sees the title in {seen} of 20 steps");

            let (panel, shown) = design.introduced().expect("the introduced car's panel loads");
            assert_eq!((shown.car, shown.slot), (4, 3), "{path}");
            assert_eq!(shown.right, inverted, "{path}: slot 3");
            let grids = game_fs::read(root.join(route.file("grids.pssg"))).unwrap();
            let slot = grid_formats::grid::read_slot(&pssg::read_tree(&grids).unwrap(), b"slot_03", route.subroute()).unwrap();
            let stand = Stand { height: shown.height, sideways: 0. };
            let level = stand.level(&track, slot.corners).unwrap();
            let centre = Vec3::from_array(slot.center);
            let place = stand.beside(level, slot.corners, Mat4::from_translation(centre), shown.right);
            let name = panel.middle(place, Field::Name) - centre;
            assert!(name.length() < 6. && name.y > 0.5, "{path}: {name:?}");

            // The intro's picture leaves with its cameras.
            let mut p = Presentation::new(source);
            assert_eq!(p.intro_picture(), Some(Picture::Grid), "{path}");
            assert!(!p.cars_smoke(), "{path}: before the setup ends");
            p.phase = Phase::Reveal;
            assert_eq!(p.cars_smoke(), !path.contains("shibuya"), "{path}");
            p.phase = Phase::Pan;
            assert_eq!((p.intro_picture(), p.cars_smoke()), (None, false), "{path}");
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn pro_touge_reveals_once_then_uses_the_same_lights_on_both_runs() {
        use grid_tools::{route, track::Track};

        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for path in route::HARUNA_RACED {
            let route = route::Route::new(path).unwrap();
            let track = Track::read(&game_fs::read(root.join(route.file("track.jpk"))).unwrap()).unwrap();
            let bytes = game_fs::read(root.join(route.file("grids.pssg"))).unwrap();
            let pair = grid_formats::grid::drift_intro_pair(&pssg::read_tree(&bytes).unwrap(), [1.9, 4.8]).unwrap();
            for (head_cam, player_slot) in [(false, 0), (true, 1)] {
                let source = Source::load(&root, Some(Grid {
                    route: &route,
                    track: &track,
                    cars: 2,
                    player_slot,
                    introduces: None,
                    intro: Intro::Touge(crate::touge_event::Format::Pro, Some(&pair)),
                })).unwrap();
                let reveal = source.reveal.as_ref().unwrap();
                let duration = reveal.duration;
                assert!(duration > 2. && duration < 2.4);
                let mut p = Presentation::new(source);
                p.advance(0., true, head_cam, None);
                p.advance(0.1, true, head_cam, None);
                assert_eq!(p.phase, Phase::Reveal);
                assert!(!p.cars_smoke());
                assert!(p.stages_intro_actors());
                // The drift intro (0x59D050) revs the whole field at S = 3.
                assert_eq!((p.start_state(0), p.start_state(1)), (3, 3));
                let opening = p.reveal_shot().unwrap();
                p.advance(duration, true, head_cam, None);
                assert_eq!(p.phase, Phase::Approach);
                for _ in 0..50 {
                    p.advance(0.1, true, head_cam, None);
                    assert_eq!(p.start_state(1), 3);
                }
                let driver = p.reveal_shot().unwrap();
                assert!(driver.eye.distance(opening.eye) > 1., "{path}");
                assert!(driver.rotation.is_normalized());
                assert_eq!(p.phase, Phase::Approach);
                for _ in 0..30 {
                    if p.phase == Phase::Approach {
                        p.advance(0.1, true, head_cam, None);
                    }
                }
                assert_eq!(p.phase, Phase::FadeOut);
                p.advance(0.1, false, head_cam, None);
                assert_eq!(p.phase, Phase::FadeOut);
                p.advance(0.1, true, head_cam, None);
                let check_handoff = |p: &mut Presentation| {
                    assert_eq!(p.phase, Phase::Handoff(2));
                    assert!(!p.stages_intro_actors());
                    // The intro's exit 0x598180 restored S = 0.
                    assert_eq!(p.start_state(1), 0);
                    p.advance(0.1, false, head_cam, None);
                    assert_eq!(p.phase, Phase::Handoff(2));
                    p.advance(0.1, true, head_cam, None);
                    assert_eq!(p.phase, Phase::Handoff(1));
                    p.advance(0.1, true, head_cam, None);
                    if head_cam && p.reveals() {
                        assert_eq!(p.phase, Phase::FadeIn);
                        assert!(!p.hud_hidden());
                        p.advance(0.1, false, head_cam, None);
                        assert_eq!(p.phase, Phase::FadeIn);
                        p.advance(0.1, true, head_cam, None);
                    }
                    assert_eq!(p.phase, if head_cam { Phase::PreLights } else { Phase::Pan });
                    assert_eq!(p.start_state(1), u8::from(!head_cam));
                    assert!(p.reveal_shot().is_none() && !p.lights());
                    if !head_cam {
                        p.advance(2.5, true, head_cam, None);
                    }
                    p.advance(0.99, true, head_cam, None);
                    assert!(!p.lights());
                    p.advance(0.02, true, head_cam, None);
                    assert!(p.lights());
                    assert_eq!(p.start_state(1), 0);
                };
                check_handoff(&mut p);

                // A restart advances the segment just like run 2. Neither
                // path should show even a frame of the initial reveal.
                for segment in [1, 2] {
                    p.reset(segment);
                    assert!(p.reveal_shot().is_none());
                    p.advance(0., true, head_cam, None);
                    p.advance(0.1, true, head_cam, None);
                    assert!(p.reveal_shot().is_none());
                    check_handoff(&mut p);
                }
            }
        }
    }

    /// Row 569: every head-to-head of the career opens with the drift intro on
    /// its own race's route, with both cars staged and their panels.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_career_head_to_head_opens_on_the_staged_pair() {
        use crate::hud_sound::Message::{Sample, StopFlagged};
        use grid_tools::{route::Route, track::Track};

        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let read = |path: &str| game_fs::read(root.join(path)).unwrap();
        let (schema, data) = (read("database/schema.bin"), read("database/database.bin"));
        let routes = crate::career_screen::track_routes(&grid_formats::database::read(&schema, &data).unwrap());
        let cat = grid_tools::career::Catalogue::load(&root).unwrap();
        let mut opened = 0;
        for event in cat.events.values().filter(|event| event.head_to_head) {
            let path = &routes[&event.races[0].track_model_id];
            println!("head-to-head {} {} discipline={} format={} races={} route={path}",
                event.id, event.name, event.discipline_id, event.competition_format_id, event.races.len());
            let route = Route::new(path).unwrap();
            let track = Track::read(&read(&route.file("track.jpk"))).unwrap();
            let grids = read(&route.file("grids.pssg"));
            let pair = grid_formats::grid::drift_intro_pair(&pssg::read_tree(&grids).unwrap(), [2., 4.8]).unwrap();
            for player_slot in [0, 1] {
                let source = Source::load(&root, Some(Grid {
                    route: &route, track: &track, cars: 2, player_slot, introduces: None,
                    intro: Intro::HeadToHead(Some(&pair)),
                })).unwrap();
                let reveal = source.reveal.as_ref().expect("the reveal loads");
                assert_eq!(reveal.opening.name, "drift_intro_reveal");
                assert!(source.letters.as_ref().unwrap().has_pair() && reveal.lighting().is_some());
                let mut p = Presentation::new(source);
                assert!(p.stages_intro_actors() && !p.uses_drift_stage());
                p.advance(0., true, false, None);
                p.advance(0.1, true, false, None);
                assert_eq!((p.phase, p.start_state(0), p.start_state(1)), (Phase::Reveal, 3, 3));
                let middle = (Vec3::from_array(pair[0].center) + Vec3::from_array(pair[1].center)) * 0.5;
                let (mut heard, mut frames) = (Vec::new(), 0);
                while matches!(p.phase, Phase::Reveal | Phase::Approach) && frames < 900 {
                    let before = p.phase;
                    p.advance(1. / 30., true, false, None);
                    heard.extend(p.sounds(before, false));
                    if let Some(shot) = p.reveal_shot() {
                        let ahead = (shot.rotation * Vec3::NEG_Z).dot((middle - shot.eye).normalize());
                        assert!(ahead > 0.6 && shot.eye.distance(middle) < 25., "{path} frame {frames}: {ahead}");
                    }
                    frames += 1;
                }
                assert_eq!(p.phase, Phase::FadeOut, "{path}");
                assert_eq!(heard, [Sample("raceintro_cam_move_1shot".into())], "{path}");
                let before = p.phase;
                p.advance(0.1, true, false, None);
                assert_eq!((p.phase, p.stages_intro_actors()), (Phase::Handoff(2), false));
                assert_eq!(p.sounds(before, false), [StopFlagged]);
            }
            opened += 1;
        }
        assert!(opened >= 6, "{opened}");
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn drift_gp_releases_the_pair_before_the_common_start() {
        use grid_tools::{route::Route, track::Track};

        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for (path, head_cam) in [
            ("usa/long_beach/route_1", false),
            ("japan/okutama/route_2", true),
            ("europe/donington/route_0", false), // standing-grid fallback
        ] {
            let route = Route::new(&format!("tracks/{path}")).unwrap();
            let track = Track::read(&game_fs::read(root.join(route.file("track.jpk"))).unwrap()).unwrap();
            let bytes = game_fs::read(root.join(route.file("grids.pssg"))).unwrap();
            let tree = pssg::read_tree(&bytes).unwrap();
            let pair = grid_formats::grid::drift_intro_pair(&tree, [2.4, 6.]).unwrap();
            let source = Source::load(&root, Some(Grid {
                route: &route,
                track: &track,
                cars: 2,
                player_slot: 0,
                introduces: None,
                intro: Intro::DriftGp(&pair),
            })).unwrap();
            let duration = source.reveal.as_ref().unwrap().duration;
            let mut p = Presentation::new(source);
            assert!(p.uses_drift_stage());
            assert_eq!(p.source.reveal.as_ref().unwrap().wheel_locks, [Some(-0.8), Some(0.9)]);
            assert_eq!(p.intro_cue(Some(24)), Some("DriftGPIntro_Youichi"));
            assert_eq!(p.intro_cue(Some(246)), Some("DriftGPIntro"));
            let opening = p.reveal_shot().unwrap();
            let narrow = p.framed_reveal(5. / 4.).unwrap();
            assert_eq!(narrow.fov, crate::camera::front_end_fov(opening.fov, 5. / 4.));
            let upright = p.framed_reveal(9. / 16.).unwrap();
            let width = |fov: f32, aspect: f32| (0.5 * fov).tan() * aspect;
            assert!((width(upright.fov, 9. / 16.) - width(narrow.fov, 5. / 4.)).abs() < 1e-5);
            assert_eq!(narrow.eye, opening.eye);
            assert_eq!(narrow.rotation, opening.rotation);
            p.advance(0., true, head_cam, None);
            p.advance(0.1, true, head_cam, None);
            assert_eq!((p.start_state(0), p.start_state(1)), (3, 3), "{path}");
            p.advance(duration, true, head_cam, None);
            for _ in 0..50 {
                p.advance(0.1, true, head_cam, None);
                assert_eq!(p.start_state(1), 3, "{path}");
            }
            assert!(p.uses_drift_stage());
            assert!(p.reveal_shot().unwrap().eye.distance(opening.eye) > 1., "{path}");
            p.voice_holds = true;
            for _ in 0..30 {
                p.advance(0.1, true, head_cam, None);
            }
            assert_eq!(p.phase, Phase::Approach);
            assert!(p.uses_drift_stage());
            p.voice_holds = false;
            p.advance(0.1, true, head_cam, None);
            assert_eq!(p.phase, Phase::FadeOut);
            let last_intro = p.reveal_shot();
            p.advance(0.1, false, head_cam, None);
            assert!(p.uses_drift_stage() && p.reveal_shot() == last_intro);
            p.advance(0.1, true, head_cam, None);
            assert_eq!(p.phase, Phase::Handoff(2));
            assert!(!p.uses_drift_stage() && p.reveal_shot().is_none());
            assert_eq!(p.start_state(1), 0, "{path}");
            p.advance(0.1, true, head_cam, None);
            assert_eq!(p.phase, Phase::Handoff(1));
            p.advance(0.1, true, head_cam, None);
            assert_eq!(p.phase, if head_cam { Phase::FadeIn } else { Phase::Pan });
            assert_eq!(p.start_state(1), u8::from(!head_cam), "{path}");

            p.reset(1);
            assert!(!p.uses_drift_stage() && p.reveal_shot().is_none());
            p.advance(0., true, head_cam, None);
            p.advance(0.1, true, head_cam, None);
            assert_eq!(p.phase, Phase::Handoff(2));
        }
    }

    #[test]
    #[ignore = "needs the original install in GRID_GAME_ROOT"]
    fn drift_gp_results_scene_loads_its_timing_and_loops() {
        use grid_tools::{route, track::Track};

        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for path in [
            "tracks/japan/shibuya/route_0",
            "tracks/japan/yokohama_docks/route_0",
            "tracks/japan/haruna/route_0",
            "tracks/europe/donington/route_0", // standing-grid fallback
        ] {
            let route = route::Route::new(path).unwrap();
            let track = Track::read(&game_fs::read(root.join(route.file("track.jpk"))).unwrap()).unwrap();
            let bytes = game_fs::read(root.join(route.file("grids.pssg"))).unwrap();
            let pair = grid_formats::grid::drift_intro_pair(&pssg::read_tree(&bytes).unwrap(), [2.4, 6.]).unwrap();
            let grid = Grid { route: &route, track: &track, cars: 2, player_slot: 0, introduces: None, intro: Intro::DriftGp(&pair) };
            let crate::post_race::drift_scene::Source { mut reveal, timing, stingers, panels } =
                drift_results(&root, grid, "drift_results_sequence").unwrap();
            assert!(reveal.turns().is_empty());
            reveal.look_at_pair(pair.each_ref().map(|marker| Vec3::from_array(marker.center)));
            // The opening's cue, then one in each turn of the loops.
            assert!(matches!(reveal.turns()[..], [0., next, ..] if (3.9..4.1).contains(&next)), "{path}: {:?}", reveal.turns());
            assert!(panels.is_ok(), "{path}: installed panel bounds and materials");
            // Both panels' reveals carry the two stingers as `sample` keys.
            let samples: Vec<Vec<&str>> = stingers.iter().map(|s| s.samples(0, 60.).1).collect();
            eprintln!("{path}: stingers {samples:?} lengths {:?}", stingers.iter().map(|s| s.seconds()).collect::<Vec<_>>());
            assert_eq!(samples.len(), 2, "{path}");
            for panel in &samples {
                assert_eq!(panel, &["raceout_winlose_prewhoosh", "raceout_winlose_whack"], "{path}");
            }
            assert_eq!(reveal.opening.name, "drift_results_intro", "{path}");
            assert_eq!(reveal.lighting(), Some("race_intro_shibuya_drift"), "{path}");
            // Haruna's night has the clip with the dark light, and the same course.
            let midnight = Intro::Touge(crate::touge_event::Format::Midnight, Some(&pair));
            let night = drift_results(&root, Grid { route: &route, track: &track, cars: 2, player_slot: 0, introduces: None, intro: midnight }, "drift_results_sequence").unwrap();
            let haruna = path.contains("haruna");
            assert_eq!(night.reveal.lighting(), Some(if haruna { "race_intro_haruna_dark_drift" } else { "race_intro_shibuya_drift" }), "{path}");
            eprintln!("{path}: midnight {} cues {:?}", night.reveal.opening.name, night.reveal.results_cues());
            assert_eq!((night.reveal.results_cues().1, night.timing), (Some(1), timing), "{path}");
            assert_eq!(reveal.wheel_locks, [Some(-0.9), Some(0.8)]);
            let (cues, first) = reveal.results_cues();
            eprintln!("{path}: opening {:.2} s cues [{cues}] first loop {first:?}", reveal.duration);
            assert_eq!(first, Some(1), "{path}: reveal_end starts loop_1");
            assert_eq!(
                timing,
                crate::post_race::drift_scene::Timing { score_delay: 1., countup: 5., text_delay: 1.2, pre_fade: 2. }
            );
            // The opening, then the loops in turn, for as long as the scene runs.
            let mut eyes = Vec::new();
            for step in 0..300 {
                let shot = reveal.results_shot(step as f32 * 0.1);
                assert!(shot.eye.is_finite() && shot.rotation.is_finite(), "{path} {step}");
                eyes.push(shot.eye);
            }
            assert!(eyes.windows(2).any(|w| w[0].distance(w[1]) > 0.01), "{path}: the camera moves");
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn race_start_places_the_shipped_reveal_then_hands_off_to_the_saved_view() {
        use grid_tools::{route::Route, track::Track};

        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for (path, cars, focus_slot, head_cam) in [
            ("europe/donington/route_0", 12, 11, false),
            ("europe/donington/route_0", 2, 0, true),
            ("usa/washington/route_0", 12, 7, true),
            ("japan/shibuya/route_0", 12, 6, false),
            ("europe/spa_francorchamps/route_1", 12, 8, true),
            ("europe/spa_francorchamps/route_3", 12, 9, false),
            ("europe/milan/route_0", 12, 3, false),
            ("europe/milan/route_3", 12, 2, false),
            ("usa/san_fran/route_0", 12, 5, false),
            ("usa/san_fran/route_4", 12, 4, false),
        ] {
            let next = if head_cam { Phase::PreLights } else { Phase::Pan };
            let route = Route::new(&format!("tracks/{path}")).unwrap();
            let track = Track::read(&game_fs::read(root.join(route.file("track.jpk"))).unwrap()).unwrap();
            let mut p = Presentation::new(Source::load(&root, Some(reveal::Grid {
                 route: &route, track: &track, cars, player_slot: 0, introduces: Some((focus_slot, grid_tools::career::intro::Reason::DriverInPole)), intro: Intro::Grid,
            })).unwrap());
            let grids = game_fs::read(root.join(route.file("grids.pssg"))).unwrap();
            let tree = pssg::read_tree(&grids).unwrap();
            let slot = format!("slot_{focus_slot:02}");
            let point = grid_formats::grid::read_slot(&tree, slot.as_bytes(), route.subroute()).unwrap().center;
            let scene = Some((&track, Some(Vec3::from_array(point))));
            let first = p.reveal_shot().unwrap();
            p.advance(0., true, head_cam, scene);
            p.advance(0.1, true, head_cam, scene);
            assert_eq!(p.phase, Phase::Reveal);
            // The grid intro's sounds, in the original's order (row 214).
            use crate::hud_sound::Message::{Fade, Flagged, Sample, StopFlagged};
            assert_eq!(p.sounds(Phase::Prepare, false), [Sample("raceintro_intro_whack".into())]);
            assert!(p.sounds(Phase::Reveal, false).is_empty());
            // StateRaceIntro's enter 0x59DC10 revs the field at S = 2.
            let other = (focus_slot + 1) % cars;
            assert_eq!((p.start_state(focus_slot), p.start_state(other)), (2, 2), "{path}");
            p.advance(1.2, true, head_cam, scene);
            let middle = p.reveal_shot().unwrap();
            assert!(middle.eye.distance(first.eye) > 1., "{path}");
            assert!(middle.rotation.is_normalized() && p.hud_hidden());
            assert!(!p.uses_pan_camera(head_cam) && !p.lights());
            p.advance(1.2, false, head_cam, scene);
            assert_eq!(p.reveal_shot(), Some(middle));
            p.advance(1.2, true, head_cam, scene);
            assert_eq!(p.phase, Phase::Approach);
            const SLOW: &str = "raceintro_cam_move_slow";
            const FAST: &str = "raceintro_cam_move_fast";
            const SHOT: &str = "raceintro_cam_move_1shot";
            assert_eq!(p.sounds(Phase::Reveal, false),
                [Fade(SLOW, 100), Fade(FAST, 0), Flagged(FAST), Fade(SHOT, 0), Flagged(SHOT)]);
            let mut frames = 0;
            let mut heard = Vec::new();
            let (mut featured, mut field) = (Vec::new(), Vec::new());
            // The introduced car's line keeps the camera on it past the 3 s.
            let line = if cars == 2 { 90 } else { 0 };
            while p.phase == Phase::Approach && frames < 600 {
                p.voice_holds = frames < line;
                featured.push(p.start_state(focus_slot));
                field.push(p.start_state(other));
                let (before, looking) = (p.phase, p.approach.looking());
                p.advance(0.05, true, head_cam, scene);
                let look = !looking && p.approach.looking();
                heard.extend(p.sounds(before, look));
                frames += 1;
            }
            // `start_look_at` (0x59BE60) revs the looked-at car at S = 3;
            // the rest stay at 2 until `end` holds the field at 1.
            featured.dedup();
            field.dedup();
            println!("{path}: featured S {featured:?}, field S {field:?}");
            assert!(featured.starts_with(&[2, 3]), "{path}: {featured:?}");
            assert!(field.first() == Some(&2) && !field.contains(&3), "{path}: {field:?}");
            assert!(featured.iter().chain(&field).all(|s| (1..=3).contains(s)));
            println!("{path} cars={cars} slot={focus_slot}: approach={:.2}s focus={} next={:?}",
                f64::from(frames) * 0.05, p.approach.focusing(), p.phase);
            // Through black to the saved view.
            assert_eq!((p.phase, p.start_state(focus_slot), p.start_state(other)), (Phase::FadeOut, 1, 1), "{path}");
            assert!(p.reveal_shot().is_some() && p.hud_hidden());
            p.advance(0.1, true, head_cam, scene);
            for _ in 0..if head_cam { 3 } else { 2 } {
                assert!(matches!(p.phase, Phase::Handoff(_) | Phase::FadeIn), "{path}");
                p.advance(0.1, true, head_cam, scene);
            }
            assert_eq!(p.phase, next);
            // One look, then the hand-over cuts what still sounds.
            assert_eq!(heard, [Fade(FAST, 100), Fade(SLOW, 0), Flagged(SLOW),
                Fade(FAST, 100), Fade(SLOW, 100), StopFlagged], "{path}");
            assert_eq!(p.start_state(other), u8::from(!head_cam), "{path}");
            assert!(p.approach.focusing(), "{path} slot={focus_slot}");
            assert!(frames >= 60 && frames > line, "{path}: the look lasts 3 s and the line, not {frames} frames");
            assert!(p.reveal_shot().is_none() && !p.lights());
            assert_eq!(p.hud_hidden(), !head_cam);
            if next == Phase::Pan {
                p.advance(2.5, true, head_cam, scene);
            }
            p.advance(0.99, true, head_cam, scene);
            assert!(!p.lights());
            p.advance(0.02, true, head_cam, scene);
            assert!(p.lights());
            println!("{path} cars={cars}: eye {:?} → {:?}, next={next:?}", first.eye, middle.eye);
            // Restart skips the intro selector, including on a Career grid
            // with a valid reveal. It rejoins the same view/light handoff.
            assert_eq!(p.start_state(other), 0);
            p.reset(1);
            p.advance(0., true, head_cam, scene);
            p.advance(p.source.prepare, true, head_cam, scene);
            assert_eq!(p.phase, next);
            assert!(!p.lights() && !p.approach.focusing());
            // No intro on a restart: only the pan's S = 1.
            assert_eq!(p.start_state(focus_slot), u8::from(!head_cam));
        }
    }

    #[test]
    fn race_start_cutscene_rejects_unbound_relative_keys() {
        let xml = br#"<Cutscene><Timeline name="start">
            <Keyframe name="lights" time="1.0" timeType="relative" relativeTo="absent"/>
        </Timeline></Cutscene>"#;
        assert!(cutscene_keys(xml, "start").is_err());
    }
}
