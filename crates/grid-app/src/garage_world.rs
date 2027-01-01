//! Garage route selection and authored camera changes (docs/GARAGE_WORLD.md).

use bevy::prelude::*;
use grid_formats::{database::Database, game_fs, osd, pssg};
use grid_tools::{
    career::{data::Catalogue, state::Career},
    route::Route,
};
use std::{collections::{HashMap, VecDeque}, error::Error, path::Path, sync::Arc};

use crate::fe_world::{Path3, path};
use crate::garage_look::{Limits, Look, Steer};
use crate::transition::{Fade, Speed};

pub(crate) const DATABASE: &str = "frontend/feNonPersistentDatabase.pssg";
// `init_fe_world_instance` places the garage glyph world in track units.
pub(crate) const TRACK_SCALE: f32 = 0.01;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum HostedMenu {
    MainAndCareer,
    RaceDay,
}

/// `prepare_garage_track` (0x660600): the phase is one-based, the pool order is not.
fn route_for_phase(db: &Database, phase: i32) -> Result<Route, Box<dyn Error>> {
    let order = phase
        .checked_sub(1)
        .filter(|order| *order >= 0)
        .ok_or("garage phase must be positive")?;
    let named = |table: &str, name: &str, parent: Option<(&str, i32)>| -> Option<i32> {
        db.table(table)?
            .rows()
            .find(|row| {
                row.text("name_string_id") == Some(name)
                    && parent.is_none_or(|(field, id)| row.int(field) == Some(id))
            })?
            .int("id")
    };
    let career = named("career", "garage_career", None).ok_or("garage career absent")?;
    let tier =
        named("tier", "garage_tier", Some(("career_id", career))).ok_or("garage tier absent")?;
    let event = named("event", "garage", Some(("tier_id", tier))).ok_or("garage event absent")?;
    let model = db
        .table("event_track_pool")
        .ok_or("track pool absent")?
        .rows()
        .find(|row| row.int("event_id") == Some(event) && row.int("order_index") == Some(order))
        .and_then(|row| row.int("track_model_id"))
        .ok_or_else(|| format!("garage phase {phase} has no track model"))?;
    let routes = crate::career_screen::track_routes(db);
    Route::new(
        routes
            .get(&model)
            .ok_or_else(|| format!("garage track model {model} has no route"))?,
    )
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Pose {
    pub(crate) eye: Vec3,
    pub(crate) target: Vec3,
    pub(crate) up: Vec3,
    pub(crate) fov: f32,
}

impl Pose {
    fn blend(self, next: Self, weight: f32) -> Self {
        Self {
            eye: self.eye.lerp(next.eye, weight),
            target: self.target.lerp(next.target, weight),
            up: self.up.lerp(next.up, weight),
            fov: self.fov + (next.fov - self.fov) * weight,
        }
    }

    fn transform(self) -> Transform {
        Transform::from_translation(self.eye).looking_at(self.target, self.up)
    }
}

struct CameraPath {
    eye: Path3,
    target: Path3,
    saved_up: Vec3,
    fov: f32,
    fov_curve: Option<osd::Curve>,
    roll_curve: Option<osd::Curve>,
}

impl CameraPath {
    fn sample(&self, frame: f32) -> Pose {
        let eye = self.eye.at(frame) * TRACK_SCALE;
        let target = self.target.at(frame) * TRACK_SCALE;
        let up = self.roll_curve.as_ref().map_or(self.saved_up, |curve| {
            // The authored scalar lookAt channel is a camera-local roll in radians
            // (matches the saved Main up vectors in all three garages).
            let level = Transform::IDENTITY.looking_to(target - eye, Vec3::Y);
            level.rotation * Quat::from_rotation_z(curve.sample(frame)) * Vec3::Y
        });
        Pose {
            eye,
            target,
            up,
            fov: self
                .fov_curve
                .as_ref()
                .map_or(self.fov, |curve| curve.sample(frame).to_radians()),
        }
    }
}

/// Camera style duration markup (0x47F0A0): braces flatten the end tangents.
pub(crate) fn styles(xml: &str) -> Result<HashMap<String, osd::Clock>, Box<dyn Error>> {
    let block = xml
        .split_once("<camera>")
        .and_then(|(_, tail)| tail.split_once("</camera>"))
        .ok_or("front-end camera styles absent")?
        .0;
    let mut styles = HashMap::new();
    for style in block.split("<style ").skip(1) {
        let tag = style.split_once("/>").ok_or("unterminated camera style")?.0;
        let attr = |name| {
            tag.split_once(name)?
                .1
                .split_once('"')
                .map(|(value, _)| value)
        };
        let id = attr("id=\"").ok_or("camera style has no id")?;
        let text = attr("duration=\"")
            .ok_or("camera style has no duration")?
            .trim();
        let duration: f32 = text.trim_matches(['{', '}']).parse()?;
        if !duration.is_finite() || duration < 0. {
            return Err(format!("invalid duration of camera style {id}").into());
        }
        let tangents = [
            if text.starts_with('{') { 0. } else { 1. },
            if text.ends_with('}') { 0. } else { 1. },
        ];
        styles.insert(id.to_owned(), osd::Clock { duration, tangents });
    }
    Ok(styles)
}

/// Seconds into `event`, played from `frame`, until its last camera's picture
/// begins to fade to black; else its end.
fn last_shot(event: &osd::Event, frame: f32) -> f32 {
    const STEP: f32 = 1. / 64.;
    const LONGEST: usize = 64 * 120;
    let (mut seen, mut out) = (0, None);
    for i in 0..LONGEST {
        let at = i as f32 * STEP;
        let (_, cues, complete) = event.sample(frame, at);
        for cue in &cues[seen..] {
            match cue.name.as_str() {
                "setcamera" => out = None,
                "overlay" if cue.attribute("fade").is_some_and(|fade| fade.starts_with("fade_to_black")) => {
                    out = out.or(Some(at - STEP));
                }
                _ => {}
            }
        }
        seen = cues.len();
        if complete {
            return out.unwrap_or(at - STEP).max(0.);
        }
    }
    f32::INFINITY
}

struct Blend {
    camera: String,
    started: f32,
    clock: osd::Clock,
}

struct Playback {
    event: osd::Event,
    from: f32,
    started: f32,
    dispatched: usize,
}

/// A flight of the career podium's cameras past one of its boxes: the box's
/// own event and the camera in it (career_podium.rs).
pub(crate) struct Pan {
    pub(crate) event: osd::Event,
    /// The frame the box rests on.
    pub(crate) rest: f32,
    pub(crate) eye: Path3,
    pub(crate) target: Path3,
    pub(crate) up: Vec3,
    /// Radians.
    pub(crate) fov: f32,
}

/// The running [`Pan`].
struct Flight {
    glyph: String,
    /// Where the garage's own animation stood.
    frame: f32,
    /// The cues for the box itself, for career_podium.rs.
    cues: Vec<osd::Cue>,
}

/// `<camera_vibration>`: how far (in the garage's units), how often a second
/// and how long the camera trembles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Vibration {
    scale: f32,
    rate: f32,
    time: f32,
}

pub(crate) struct Shake {
    noise: crate::camera_noise::CameraNoise,
    left: f32,
    time: f32,
}

impl Shake {
    pub(crate) fn new(v: Vibration) -> Self {
        let tweaks = crate::camera_noise::Tweaks { rotation: [v.scale, v.scale, 0.], rate: v.rate };
        Self { noise: crate::camera_noise::CameraNoise::new(tweaks), left: v.time, time: v.time }
    }

    pub(crate) fn shaking(&self) -> bool {
        self.left > 0.
    }

    /// The offset of this frame, dying away evenly (0x47E2A0) [D].
    pub(crate) fn offset(&mut self, delta: f32) -> Vec3 {
        let share = (self.left / self.time).max(0.);
        self.left -= delta;
        let (x, y) = self.noise.angles(delta);
        Vec3::new(x, y, 0.) * share
    }
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let (_, tail) = tag.split_once(&format!("{name}=\""))?;
    tail.split_once('"').map(|(value, _)| value.trim().trim_matches(['{', '}']))
}

/// The camera's shakes by style (`<camera_vibration>`).
pub(crate) fn vibrations(xml: &str) -> HashMap<String, Vibration> {
    let block = xml.split_once("<camera_vibration>").and_then(|(_, tail)| tail.split_once("</camera_vibration>"));
    let styles = block.map_or("", |(block, _)| block).split("<style ").skip(1);
    styles
        .filter_map(|tag| {
            let number = |name| attribute(tag, name)?.parse().ok();
            let v = Vibration { scale: number("scale")?, rate: number("rate")?, time: number("time")? };
            (v.scale > 0. && v.time > 0.).then_some((attribute(tag, "id")?.to_owned(), v))
        })
        .collect()
}

/// The named `<duration>`s of `persistentdatacommon.xml`, in seconds.
fn durations(xml: &str) -> HashMap<String, f32> {
    let tags = xml.split("<duration ").skip(1);
    tags.filter_map(|tag| Some((attribute(tag, "id")?.to_owned(), attribute(tag, "timeperiod")?.parse().ok()?))).collect()
}

/// The share of the travelling picture effect, `feblur`, over the resting one.
#[derive(Clone, Copy, Default)]
struct TravelBlur {
    from: f32,
    to: f32,
    started: f32,
    duration: f32,
}

impl TravelBlur {
    fn at(self, now: f32) -> f32 {
        if self.duration <= 0. {
            return self.to;
        }
        self.from + (self.to - self.from) * ((now - self.started) / self.duration).clamp(0., 1.)
    }
}

#[derive(Resource)]
pub(crate) struct GarageCamera {
    animation: osd::Animation,
    cameras: HashMap<String, CameraPath>,
    styles: HashMap<String, osd::Clock>,
    zone: u8,
    /// The garage's phase (1 to 5), which also picks its ambience.
    phase: i32,
    frame: f32,
    now: f32,
    held: Pose,
    active: Option<String>,
    blends: Vec<Blend>,
    playback: Option<Playback>,
    /// The events of the running presentation that follow `playback`.
    program: VecDeque<osd::Event>,
    presenting: bool,
    /// The presentation waits in the dark after its `_prepare`.
    held_dark: bool,
    /// The presentation is being skipped: it ends when the picture is black.
    skipping: bool,
    fade: Fade,
    travel_blur: TravelBlur,
    /// The share of `FE_pyrbeam`, the picture of an opening box.
    beam: TravelBlur,
    durations: HashMap<String, f32>,
    vibrations: HashMap<String, Vibration>,
    shake: Option<Shake>,
    /// The podium's flights, by box and event.
    pub(crate) pans: HashMap<(String, &'static str), Pan>,
    flight: Option<Flight>,
    /// The `sfx` cues the zone moves fired, played by [`update_camera`].
    sounds: Vec<String>,
    /// The cars that stand in the garage; none if the team could not be read.
    pub(crate) team: Option<crate::garage_cars::Team>,
    /// The designers' free view turns the picture about the car.
    pub(crate) orbit: Option<Mat4>,
    /// The room round the car on show, for the free look (AUTHORED).
    pub(crate) limits: Option<Arc<Limits>>,
    /// View Car runs, whose picture stays until [`Self::skip`] (AUTHORED).
    stays: bool,
    /// Seconds into the flight at which its last camera begins to fade out.
    rest: f32,
    look: Option<Look>,
    /// What was shown last.
    shown: Pose,
}

impl GarageCamera {
    pub(crate) fn load(install: &Path, package: &str, room: &str, zone: u8) -> Result<Self, Box<dyn Error>> {
        let bytes = game_fs::read(install.join(package))?;
        let tree = pssg::read_tree(&bytes)?;
        let scene = osd::read_scene(&tree)?;
        let root = scene
            .node(&format!("{room}_root"))
            .ok_or_else(|| format!("no {room} root in {package}"))?;
        let animations = scene.root_animations(&tree, root)?;
        let [animation] = animations.as_slice() else {
            return Err(format!("{room} expected one animation bank in {package}").into());
        };
        let mut cameras = HashMap::new();
        for camera in &scene.cameras {
            let node = &scene.nodes[camera.node];
            let Some(name) = node.name().strip_prefix("camera=") else {
                continue;
            };
            if scene.node_in(root, node.name()) != Some(camera.node) {
                continue;
            }
            let target_id = format!("target={name}");
            let Some(target) = scene.node_in(root, &target_id) else {
                continue;
            };
            let roll_target = format!("{}#{target_id}", node.name());
            let scalar = |target: &str, semantic| {
                animation.channels.iter().find_map(|channel| {
                    if channel.semantic == semantic
                        && channel.target == target
                        && let [curve] = channel.components.as_slice()
                    {
                        Some(curve.clone())
                    } else {
                        None
                    }
                })
            };
            cameras.insert(
                name.to_owned(),
                CameraPath {
                    eye: path(&scene, &animations, camera.node),
                    target: path(&scene, &animations, target),
                    saved_up: Mat4::from_cols_array(&camera.world)
                        .y_axis
                        .truncate()
                        .normalize(),
                    fov: camera.fov_degrees.to_radians(),
                    fov_curve: scalar(node.name(), osd::Semantic::Fov),
                    roll_curve: scalar(&roll_target, osd::Semantic::LookAt),
                },
            );
        }
        let active = format!("zone_{zone:02}");
        let frame = animation.default_frame;
        let held = cameras
            .get(&active)
            .ok_or_else(|| format!("garage camera {active} absent"))?
            .sample(frame);
        let xml = game_fs::read_to_string(install.join("frontend/persistentdatarender.xml"))?;
        Ok(Self {
            animation: (*animation).clone(),
            cameras,
            styles: styles(&xml)?,
            zone,
            phase: 1,
            frame,
            now: 0.,
            held,
            active: Some(active),
            blends: Vec::new(),
            playback: None,
            orbit: None,
            limits: None,
            stays: false,
            rest: f32::INFINITY,
            look: None,
            shown: held,
            program: VecDeque::new(),
            presenting: false,
            held_dark: false,
            skipping: false,
            fade: Fade::clear(),
            travel_blur: TravelBlur::default(),
            beam: TravelBlur::default(),
            durations: game_fs::read_to_string(install.join("frontend/persistentdatacommon.xml")).map(|xml| durations(&xml))?,
            vibrations: vibrations(&xml),
            shake: None,
            pans: HashMap::new(),
            flight: None,
            team: None,
            sounds: Vec::new(),
        })
    }

    pub(crate) fn zone(&self) -> u8 {
        self.zone
    }

    pub(crate) fn travel_blur(&self) -> f32 {
        self.travel_blur.at(self.now)
    }

    /// Whether it is on its way from one zone to another.
    pub(crate) fn moving(&self) -> bool {
        self.playback.is_some()
    }

    /// Nothing but its slow sway moves it: no way between zones or pages, no
    /// presentation, shake or fade. The player's free look settles too.
    pub(crate) fn settled(&self) -> bool {
        if let Some(look) = &self.look {
            return look.at_rest() && !self.skipping && self.fade.done();
        }
        !self.moving()
            && self.blends.is_empty()
            && !self.presenting
            && !self.held_dark
            && self.flight.is_none()
            && self.shake.is_none()
            && self.fade.done()
    }

    pub(crate) fn beam(&self) -> f32 {
        self.beam.at(self.now)
    }

    pub(crate) fn phase(&self) -> i32 {
        self.phase
    }

    pub(crate) fn enter_zone(&mut self, zone: u8, smooth: bool) -> bool {
        if zone == self.zone {
            return false;
        }
        let suffix = if smooth { "_s" } else { "" };
        let name = format!("zone_{:02}_{zone:02}{suffix}", self.zone);
        let Some(event) = self.animation.event(&name).cloned() else {
            return false;
        };
        self.zone = zone;
        self.playback = Some(Playback {
            event,
            from: self.frame,
            started: self.now,
            dispatched: 0,
        });
        self.advance(0.);
        println!("garage_camera zone={zone:02} smooth={smooth}");
        true
    }

    /// Plays a presentation of the garage (`StateGarageEntryPresentation`):
    /// `<animation>_prepare`, `<animation>`, then the zone's own `enter_NN`
    /// gives the page its view back (0x580E20) [V]. Nothing skips it [D].
    pub(crate) fn present(&mut self, animation: &str) -> bool {
        let names = [format!("{animation}_prepare"), animation.to_owned(), format!("enter_{:02}", self.zone)];
        let Some(events) = names.iter().map(|name| self.animation.event(name).cloned()).collect::<Option<Vec<_>>>() else {
            return false;
        };
        self.program = events.into();
        self.playback = None;
        self.next_event();
        println!("garage_camera presentation={animation}");
        true
    }

    /// [`Self::present`] for View Car: it stays dark after `_prepare` until
    /// [`Self::release`] (`wait_garage_car_load`) [D].
    pub(crate) fn present_held(&mut self, animation: &str) -> bool {
        self.held_dark = self.present(animation);
        self.stays = self.held_dark && self.limits.is_some();
        if self.stays && let Some(limits) = &self.limits {
            limits.ask();
        }
        self.held_dark
    }

    /// Whether View Car's picture is there for the player to turn round.
    pub(crate) fn may_look(&self) -> bool {
        self.stays && self.presenting && !self.held_dark && !self.skipping && self.program.len() == 1
    }

    /// The free look: the player's camera takes over where the flight's is.
    pub(crate) fn steer(&mut self, steer: Steer, delta: f32) {
        if self.may_look() && (self.look.is_some() || !steer.still()) {
            self.look_from_here();
            if let Some(look) = &mut self.look {
                self.shown = look.step(steer, delta);
            }
        }
    }

    fn look_from_here(&mut self) {
        if self.look.is_none() && let Some(around) = self.limits.as_ref().and_then(|limits| limits.ready()) {
            self.look = Some(Look::new(around, self.shown));
            self.playback = None;
            if self.fade.alpha() > 0. {
                self.fade.fade_to_clear(Speed::Quick, "garage_look");
            }
            log_line!("garage_camera event=free_look");
        }
    }

    pub(crate) fn release(&mut self) {
        self.held_dark = false;
    }

    /// Ends a presentation that may be skipped
    /// (`StateGarageSkipablePresentation`, 0x581860): the picture turns black
    /// and the page gets its view back.
    pub(crate) fn skip(&mut self) {
        // Its last event is the page's own `enter_NN`.
        if self.presenting && !self.skipping && !self.program.is_empty() {
            self.skipping = true;
            self.fade.fade_to_black(Speed::Quick, "garage_skip");
        }
    }

    /// Shows a box of the career podium (`StateNewPodiumLevelPresentation`):
    /// the box's own event moves its camera, then the page gets its view back.
    pub(crate) fn present_box(&mut self, glyph: &str, animation: &'static str) -> bool {
        let Some(enter) = self.animation.event(&format!("enter_{:02}", self.zone)).cloned() else { return false };
        let Some(pan) = self.pans.remove(&(glyph.to_owned(), animation)) else { return false };
        let path = CameraPath { eye: pan.eye, target: pan.target, saved_up: pan.up, fov: pan.fov, fov_curve: None, roll_curve: None };
        self.cameras.insert(animation.to_owned(), path);
        // The flow goes there with the picture black (`g_zone_force_podium`).
        self.fade.cover();
        self.flight = Some(Flight { glyph: glyph.to_owned(), frame: self.frame, cues: Vec::new() });
        self.playback = Some(Playback { event: pan.event, from: pan.rest, started: self.now, dispatched: 0 });
        self.frame = pan.rest;
        self.program = VecDeque::from([enter]);
        self.presenting = true;
        println!("garage_camera presentation={animation} box={glyph}");
        true
    }

    /// The box the podium's camera flies past, its frame, and the cues for it
    /// since the last call.
    pub(crate) fn flight(&mut self) -> Option<(&str, f32, Vec<osd::Cue>)> {
        let frame = self.frame;
        self.flight.as_mut().map(|f| (f.glyph.as_str(), frame, std::mem::take(&mut f.cues)))
    }

    pub(crate) fn in_flight(&self) -> bool {
        self.flight.is_some()
    }

    /// Whether a presentation runs; the pages wait for its end.
    pub(crate) fn presenting(&self) -> bool {
        self.presenting
    }

    fn next_event(&mut self) {
        if let Some(flight) = self.flight.take() {
            self.frame = flight.frame;
        }
        let event = self.program.pop_front();
        self.presenting = event.is_some();
        if !self.program.is_empty() {
            self.rest = event.as_ref().map_or(f32::INFINITY, |event| last_shot(event, self.frame));
        } else {
            (self.look, self.stays) = (None, false);
        }
        if let Some(event) = event {
            self.playback = Some(Playback { event, from: self.frame, started: self.now, dispatched: 0 });
        }
    }

    /// The separate SetCamera receiver does not start/restart a zone event.
    pub(crate) fn set_screen_camera(&mut self, suffix: &str) -> bool {
        self.queue(
            &format!("zone_{:02}{suffix}", self.zone),
            "subzone",
            self.now,
        )
    }

    /// Goes over to a page's own camera (`setcamera` of its glyph), as one
    /// goes to a sub-camera; [`Self::set_screen_camera`] comes back.
    pub(crate) fn set_page_camera(&mut self, page: &crate::garage_menu::pages::PageCamera) -> bool {
        const NAME: &str = "page";
        self.cameras.insert(NAME.to_owned(), CameraPath {
            eye: Path3::fixed(page.eye),
            target: Path3::fixed(page.target),
            saved_up: page.up,
            fov: page.fov_degrees.to_radians(),
            fov_curve: None,
            roll_curve: None,
        });
        // `durationIntan` 1, `durationOuttan` 0 [D].
        self.styles.insert(NAME.to_owned(), osd::Clock { duration: page.seconds, tangents: [1., 0.] });
        self.queue(NAME, NAME, self.now)
    }

    fn queue(&mut self, camera: &str, style: &str, started: f32) -> bool {
        let Some(&clock) = self.styles.get(style) else {
            return false;
        };
        if self.blends.len() == 8 || !self.cameras.contains_key(camera) {
            return false;
        }
        self.blends.push(Blend {
            camera: camera.to_owned(),
            started,
            clock,
        });
        true
    }

    #[cfg(test)]
    pub(crate) fn dark(&self) -> bool {
        self.fade.is_black()
    }

    #[cfg(test)]
    pub(crate) fn bright(&self) -> bool {
        self.fade.alpha() == 0.
    }

    /// Whether the player's camera is in use, and the picture on show.
    #[cfg(test)]
    pub(crate) fn looks(&self) -> bool {
        self.look.is_some()
    }

    #[cfg(test)]
    pub(crate) fn seen(&self) -> Pose {
        self.shown
    }

    #[cfg(test)]
    pub(crate) fn step(&mut self, delta: f32) {
        self.advance(delta);
    }

    fn advance(&mut self, delta: f32) -> Pose {
        let before = self.now;
        self.now += delta;
        if self.skipping && (self.program.is_empty() || self.fade.is_black()) {
            self.skipping = false;
            self.held_dark = false;
            if let Some(last) = self.program.pop_back() {
                self.program = VecDeque::from([last]);
                self.next_event();
            }
        }
        // The flight's last picture stays, before it would fade out.
        if self.may_look() && self.playback.as_ref().is_some_and(|play| self.now - play.started >= self.rest) {
            self.look_from_here();
        }
        if self.look.is_some() {
            self.fade.advance_exact(delta);
            return self.shown;
        }
        if self.playback.is_none() && self.presenting && !self.held_dark {
            self.next_event();
        }
        let mut fade_at = before;
        if let Some(mut play) = self.playback.take() {
            let elapsed = self.now - play.started;
            let (frame, cues, complete) = play.event.sample(play.from, elapsed);
            let displayed = (cues.len() > play.dispatched).then(|| self.pose_at(before));
            for (index, cue) in cues.iter().enumerate().skip(play.dispatched) {
                // The moves' `left_current_screen` and `arrived_at_screen`.
                if cue.name == "sfx" {
                    self.sounds.extend(cue.attribute("sample").map(str::to_owned));
                    continue;
                }
                if cue.name == "camera_shake" {
                    let style = cue.attribute("style").and_then(|style| self.vibrations.get(style));
                    self.shake = style.map(|&v| Shake::new(v));
                    continue;
                }
                if !matches!(cue.name.as_str(), "setcamera" | "overlay" | "postfx") {
                    if let Some(flight) = &mut self.flight {
                        flight.cues.push((*cue).clone());
                    }
                    continue;
                }
                // Locate a cue inside this update, so both clocks agree when a
                // frame straddles a command boundary. Garage cues are ordered.
                let mut lo = (before - play.started).max(0.);
                let mut hi = elapsed;
                for _ in 0..18 {
                    let mid = (lo + hi) / 2.;
                    if play.event.sample(play.from, mid).1.len() > index {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                let started = play.started + hi;
                if cue.name == "postfx" {
                    let named = cue.attribute("non_delaying_duration").and_then(|id| self.durations.get(id));
                    let duration = named.map_or(cue.clock.duration.max(0.), |&seconds| seconds);
                    let to = |effect| f32::from(cue.attribute("effect") == Some(effect));
                    self.travel_blur = TravelBlur { from: self.travel_blur.at(started), to: to("feblur"), started, duration };
                    self.beam = TravelBlur { from: self.beam.at(started), to: to("FE_pyrbeam"), started, duration };
                    continue;
                }
                if cue.name == "overlay" {
                    if let Some(fade) = cue.attribute("fade") {
                        self.fade.advance_exact(started - fade_at);
                        fade_at = started;
                        match fade {
                            "fade_to_black" => {
                                self.fade.fade_to_black(Speed::Normal, "garage_zone")
                            }
                            "fade_to_black_instant" => self.fade.cover(),
                            "fade_to_clear" => {
                                self.fade.fade_to_clear(Speed::Normal, "garage_zone")
                            }
                            "fade_to_black_quick" | "fade_to_black_quickest" => {
                                self.fade.fade_to_black(Speed::Quick, "garage_zone");
                            }
                            "fade_to_clear_quick" | "fade_to_clear_quickest" => {
                                self.fade.fade_to_clear(Speed::Quick, "garage_zone");
                            }
                            _ => warn!("Garage overlay event unavailable: {fade}"),
                        }
                    }
                    continue;
                }
                if cue.attribute("reset") == Some("true") {
                    // vtable +0x0C (0x488E50) copies the last displayed pose
                    // to the base slot and clears the pending blends.
                    self.held = displayed.expect("new cue has a previously displayed pose");
                    self.active = None;
                    self.blends.clear();
                }
                if let Some(camera) = cue.attribute("camera") {
                    let style = cue.attribute("style").unwrap_or("default");
                    if !self.queue(camera.trim_start_matches('='), style, started) {
                        warn!("Garage camera request unavailable: {camera} ({style})");
                    }
                }
            }
            play.dispatched = cues.len();
            self.frame = frame;
            if !complete {
                self.playback = Some(play);
            } else if self.presenting && !(self.held_dark && self.program.len() == 2) {
                self.next_event();
            }
        }
        self.fade.advance_exact(self.now - fade_at);
        if let Some(latest) = self
            .blends
            .iter()
            .rposition(|b| self.now - b.started >= b.clock.duration)
        {
            self.active = Some(self.blends[latest].camera.clone());
            self.blends.drain(..=latest);
        }
        let mut pose = self.pose_at(self.now);
        self.shake = self.shake.take().filter(|shake| shake.left > 0.);
        if let Some(shake) = &mut self.shake {
            // [I] It moves what the camera looks at.
            pose.target += shake.offset(delta) * TRACK_SCALE;
        }
        self.shown = pose;
        pose
    }

    fn pose_at(&self, now: f32) -> Pose {
        let mut pose = self
            .active
            .as_ref()
            .map_or(self.held, |name| self.cameras[name].sample(self.frame));
        for blend in &self.blends {
            let weight = if blend.clock.duration == 0. {
                1.
            } else {
                blend
                    .clock
                    .progress((now - blend.started) / blend.clock.duration)
            };
            pose = pose.blend(self.cameras[&blend.camera].sample(self.frame), weight);
        }
        pose
    }
}

pub(crate) fn prepare_preview(
    install: &Path,
    phase: i32,
) -> Result<(Route, GarageCamera), Box<dyn Error>> {
    prepare(install, &grid_tools::read_database(install)?, None, phase, 1)
}

pub(crate) fn prepare(
    install: &Path,
    database: &Database,
    career: Option<&Career>,
    phase: i32,
    zone: u8,
) -> Result<(Route, GarageCamera), Box<dyn Error>> {
    let route = route_for_phase(database, phase)?;
    let mut camera = GarageCamera::load(install, DATABASE, route.track_name(), zone)?;
    camera.phase = phase;
    camera.team = Catalogue::from_database(database)
        .map_err(Box::<dyn Error>::from)
        .and_then(|mut catalogue| {
            catalogue.read_default_livery(install)?;
            crate::garage_cars::Team::load(&catalogue, career)
        })
        .inspect_err(|error| eprintln!("garage cars unavailable: {error}"))
        .ok();
    Ok((route, camera))
}

/// The garage's name in the front end's packages (`garage_01`).
pub(crate) fn room(database: &Database, phase: i32) -> Result<String, Box<dyn Error>> {
    Ok(route_for_phase(database, phase)?.track_name().to_owned())
}

/// Race Day reuses the profile's garage without creating or changing it.
#[cfg(not(target_os = "android"))]
pub(crate) fn prepare_race_day(
    install: &Path,
    data: &Path,
) -> Result<(Route, GarageCamera), Box<dyn Error>> {
    let career = grid_tools::career::save::load(&data.join(crate::career_screen::SAVE)).ok();
    let phase = match &career {
        Some(career) => career_phase(career, &Catalogue::load(install)?),
        None => 1,
    };
    let (route, mut camera) = prepare(install, &grid_tools::read_database(install)?, career.as_ref(), phase, 1)?;
    if !camera.set_screen_camera("_sub") {
        return Err("Race Day garage has no authored sub-camera or blend".into());
    }
    Ok((route, camera))
}

/// The profile uses the same states as 0x4DA570, before any presentation override.
pub(crate) fn career_phase(career: &Career, catalogue: &Catalogue) -> i32 {
    match career.garages(catalogue) {
        3 => 4 + i32::from(catalogue.ranks.get(3)
            .is_some_and(|rank| career.total_reputation() >= rank.reputation_to_unlock / 2)),
        2 => 3,
        _ => 1 + i32::from(career.team_founded),
    }
}

pub(crate) fn install(app: &mut App, camera: GarageCamera, diagnostic: bool) {
    app.insert_resource(camera)
        .add_systems(Update, update_camera.in_set(GarageCameraUpdate));
    if diagnostic {
        app.add_systems(Update, preview_keys.before(GarageCameraUpdate));
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct GarageCameraUpdate;

#[derive(Component)]
struct GarageFade;

fn preview_keys(keys: Res<ButtonInput<KeyCode>>, mut garage: ResMut<GarageCamera>) {
    for (key, zone) in [
        (KeyCode::Digit1, 1),
        (KeyCode::Digit2, 2),
        (KeyCode::Digit3, 3),
        (KeyCode::Digit6, 6),
        (KeyCode::KeyP, 21),
    ] {
        if keys.just_pressed(key) {
            let smooth = garage.zone == 21 && zone == 6;
            garage.enter_zone(zone, smooth);
        }
    }
    if keys.just_pressed(KeyCode::Tab) && garage.zone == 2 && garage.set_screen_camera("_sub") {
        println!("garage_camera zone=02 suffix=_sub");
    }
}

fn update_camera(
    mut commands: Commands,
    time: Res<Time>,
    mut garage: ResMut<GarageCamera>,
    mut viewer: Query<(Entity, &mut Transform, &mut Projection), With<crate::ViewerCamera>>,
    mut overlays: Query<&mut BackgroundColor, With<GarageFade>>,
    sink: Option<Res<crate::hud_sound::HudSink>>,
) {
    let pose = garage.advance(time.delta_secs());
    for sample in garage.sounds.drain(..) {
        if let Some(sink) = &sink {
            sink.send(crate::hud_sound::Message::Sample(sample));
        }
    }
    let alpha = garage.fade.alpha();
    for (camera, mut transform, mut projection) in &mut viewer {
        *transform = pose.transform();
        if let Some(orbit) = garage.orbit {
            *transform = Transform::from_matrix(orbit * transform.to_matrix());
        }
        if let Projection::Perspective(lens) = &mut *projection {
            lens.fov = crate::camera::front_end_fov(pose.fov, lens.aspect_ratio);
        }
        if let Ok(mut colour) = overlays.single_mut() {
            colour.0 = Color::srgba(0., 0., 0., alpha);
        } else {
            commands.spawn((
                GarageFade,
                Pickable::IGNORE,
                crate::transition::fade_layer(camera, alpha),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{path::PathBuf, time::Duration};

    #[test]
    fn the_travel_blur_fades_from_where_it_stood() {
        let fade = TravelBlur { from: 1., to: 0., started: 2., duration: 0.3 };
        assert_eq!(fade.at(1.), 1.);
        assert!((fade.at(2.15) - 0.5).abs() < 1e-5);
        assert_eq!(fade.at(9.), 0.);
        assert_eq!(TravelBlur { from: 0., to: 1., started: 5., duration: 0. }.at(5.), 1.);
    }

    fn near(a: Pose, b: Pose) {
        assert!(
            a.eye.abs_diff_eq(b.eye, 0.0001),
            "eye: {:?} != {:?}",
            a.eye,
            b.eye
        );
        assert!(a.target.abs_diff_eq(b.target, 0.0001));
        assert!(
            a.up.abs_diff_eq(b.up, 0.0001),
            "up: {:?} != {:?}",
            a.up,
            b.up
        );
        assert!((a.fov - b.fov).abs() < 0.0001);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn garage_phases_and_camera_clocks_follow_shipped_data() {
        let install = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let db = grid_tools::read_database(&install).unwrap();
        let catalogue = Catalogue::load(&install).unwrap();
        let mut profile = Career::new();
        assert_eq!(career_phase(&profile, &catalogue), 1);
        profile.team_founded = true;
        assert_eq!(career_phase(&profile, &catalogue), 2);
        let pro = catalogue.ranks[1].reputation_to_unlock;
        profile.reputation[0] = pro;
        assert_eq!(career_phase(&profile, &catalogue), 3);
        let phase_five_threshold = catalogue.ranks[3].reputation_to_unlock / 2;
        let expert = catalogue.ranks[2].reputation_to_unlock;
        profile.reputation[0] = expert;
        profile.reputation[1] = pro;
        profile.reputation[2] = phase_five_threshold - expert - pro - 1;
        assert_eq!(career_phase(&profile, &catalogue), 4);
        profile.reputation[2] += 1;
        assert_eq!(career_phase(&profile, &catalogue), 5);

        let expected = [
            "garage_01/route_0",
            "garage_01/route_1",
            "garage_02/route_0",
            "garage_03/route_0",
            "garage_03/route_1",
        ];
        for (phase, route) in (1..).zip(expected) {
            assert_eq!(
                route_for_phase(&db, phase).unwrap().path(),
                format!("tracks/frontend/{route}")
            );
        }
        assert!(route_for_phase(&db, 0).is_err());
        assert!(route_for_phase(&db, 6).is_err());
        for package in [DATABASE, "frontend/fe_DLC_0.pssg"] {
            for room in 1..=3 {
                let mut camera =
                    GarageCamera::load(&install, package, &format!("garage_{room:02}"), 1).unwrap();
                let main = camera.pose_at(0.);
                let race_day = camera.cameras["zone_01_sub"].sample(camera.frame);
                assert!(camera.set_screen_camera("_sub"));
                near(camera.advance(3.), race_day);
                assert_eq!(camera.zone(), 1);
                assert!(camera.playback.is_none());
                assert!(camera.set_screen_camera(""));
                near(camera.advance(3.), main);
                let career = camera.cameras["zone_02"].sample(1.);
                let quarter = camera.cameras["zone_01-02"].sample(0.296875);
                assert!(camera.enter_zone(2, false));
                near(camera.advance(0.25), main.blend(quarter, 0.5));
                assert_eq!(camera.travel_blur(), 1.);
                let halfway = camera.cameras["zone_01-02"].sample(0.625);
                near(camera.advance(0.25), halfway);
                assert!(camera.playback.is_some());
                near(camera.advance(0.5), career);
                assert!(!camera.enter_zone(2, false));
                assert!(camera.playback.is_none());
                assert!(camera.set_screen_camera("_sub"));
                let sub = camera.cameras["zone_02_sub"].sample(1.);
                near(camera.advance(1.5), career.blend(sub, 0.625));
                assert_eq!(camera.travel_blur(), 0.);
                near(camera.advance(1.5), sub);
                assert!(camera.enter_zone(1, false));
                let quarter = camera.cameras["zone_01-02"].sample(0.703125);
                near(camera.advance(0.25), sub.blend(quarter, 0.5));
                let reverse = camera.advance(0.75);
                near(reverse, main);

                // The camera switches on the black frame, then the overlay clears.
                assert!(camera.enter_zone(2, false));
                camera.advance(1.);
                assert!(camera.enter_zone(3, false));
                near(camera.advance(0.49), career);
                assert_eq!(camera.fade.alpha(), 1.);
                let multiplayer = camera.cameras["zone_03"].sample(1.);
                near(camera.advance(0.02), multiplayer);
                assert_eq!(camera.fade.alpha(), 1.);
                camera.advance(0.49);
                assert!(camera.fade.alpha() < 1e-6);

                let mut podium =
                    GarageCamera::load(&install, package, &format!("garage_{room:02}"), 21)
                        .unwrap();
                let source = podium.pose_at(0.);
                assert!(podium.enter_zone(6, true));
                let quarter = podium.cameras["zone_06"].sample(0.296875);
                near(podium.advance(0.25), source.blend(quarter, 0.15625));
                let select = podium.cameras["zone_06"].sample(1.);
                near(podium.advance(0.75), select);
            }
        }
    }

    /// The sway alone leaves the camera settled; a way to another zone does not.
    #[test]
    #[ignore = "needs GRID_GAME_ROOT"]
    fn the_camera_settles_after_a_way_between_zones() {
        let install = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let (_, mut garage) = prepare_preview(&install, 4).unwrap();
        garage.advance(0.1);
        assert!(garage.settled());
        assert!(garage.enter_zone(2, false));
        garage.advance(0.1);
        assert!(!garage.settled());
        (0..200).for_each(|_| {
            garage.advance(0.1);
        });
        assert!(garage.settled());
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn garage_preview_updates_live_camera_and_projection_from_keys() {
        let install = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let (_, garage) = prepare_preview(&install, 4).unwrap();
        let main = garage.pose_at(0.);
        let career = garage.cameras["zone_02"].sample(1.);
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<ButtonInput<KeyCode>>();
        let entity = app
            .world_mut()
            .spawn((
                crate::ViewerCamera,
                Transform::default(),
                Projection::default(),
            ))
            .id();
        super::install(&mut app, garage, true);
        app.update();
        let press = |app: &mut App, key| {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(key);
            app.update();
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset(key);
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs(1));
            app.update();
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::ZERO);
        };
        let check = |app: &App, pose: Pose| {
            let transform = app.world().get::<Transform>(entity).unwrap();
            assert!(transform.translation.abs_diff_eq(pose.eye, 0.0001));
            assert!(
                transform
                    .rotation
                    .abs_diff_eq(pose.transform().rotation, 0.0001)
            );
            let Projection::Perspective(lens) = app.world().get::<Projection>(entity).unwrap()
            else {
                panic!("perspective")
            };
            assert!((lens.fov - crate::camera::front_end_fov(pose.fov, lens.aspect_ratio)).abs() < 0.0001);
        };
        check(&app, main);
        press(&mut app, KeyCode::Digit2);
        check(&app, career);
        press(&mut app, KeyCode::Digit1);
        check(&app, main);
    }
}
