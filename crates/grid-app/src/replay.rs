//! Race replays ([research](../../../docs/REPLAY.md)): the original records
//! state snapshots, not inputs, and plays them back with interpolation.
//!
//! - Recording: a snapshot of every car (pose, velocity, wheels, wheel
//!   geometry, body deformation, lost wheels) and of the dynamic props
//!   (broken flags, live pieces) at 30 Hz of simulation time [D: the replay
//!   statistics are "@ 30Hz"], encoded into [`stream::Stream`]. Recording
//!   only reads the simulation.
//! - Instant Replay (pause menu, or the Instant Replay key in the race): the
//!   last 10 s [D: 0xDB4FEC, read by StateInstantReplayRewind and 0x63EBC0],
//!   clamped to the in-memory buffer, playing in a loop until Replay Exit.
//! - View Replay (results): the whole recorded race from its start, looping.
//! - Controls (preset 0 / pad preset 4 replay actions): pause, the
//!   rewind/fast-forward shuttle ([`player`]), next/previous camera,
//!   next/previous lap, exit.
//! - Cameras: the route's replay director ([`director`]), then the car's
//!   replay views of `cameras.xml`, then its race views.
//! - Replay Jump In (Flashback) from an Instant Replay: `crate::flashback`
//!   cuts the stream at the chosen frame ([`Replay::cut`]) and holds the
//!   session ([`Replay::freeze`]) through the transition.
//!
//! While a replay plays the simulation is held (`Driving::paused`), the live
//! presentation keeps computing and the replay overwrites it last, so
//! leaving the replay shows the live race again unchanged.
pub mod clip;
pub mod director;
pub mod file;
pub(crate) mod flag_demand;
pub(crate) mod flag_phase;
pub(crate) mod flags;
pub mod frame;
pub(crate) mod opening;
pub mod player;
pub mod save;
pub mod scene;
pub mod stream;
pub mod theatre;
#[cfg(test)]
pub(crate) mod race_tests;

use crate::input::{Action, Actions};
use bevy::{
    camera::primitives::{Aabb, MeshAabb},
    prelude::*,
};
use frame::{Car, Decoder, Deformation, Encoder, Pose, Props, Shared, Snapshot, Wheel, WheelGeometry};
use grid_tools::{
    crowd_flags::InZone,
    source_vehicle::{DELTA, Runtime},
};

/// [D] sample rate of the original's replay stream.
pub const SAMPLE_HZ: u64 = 30;
/// [D] Instant Replay rewind, seconds (0xDB4FEC).
pub const INSTANT_REWIND: f64 = 10.;
/// [D] the replay interface hides its controls after `timeOut="6.0f"`
/// without input (`ScreenReplayInterface`).
pub const INTERFACE_TIMEOUT: f32 = 6.;

/// A tick is sampled when it starts a new 1/30 s of simulation time; a tick
/// is 16 ms, so `floor(tick * 30 * 0.016) = floor(tick * 12 / 25)`.
pub fn sample_due(previous: Option<u64>, tick: u64) -> bool {
    previous.is_none_or(|p| tick > p && tick * 12 / 25 > p * 12 / 25)
}

pub fn seconds(tick: u64) -> f64 {
    tick as f64 * f64::from(DELTA)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The last [`INSTANT_REWIND`] seconds, in memory.
    Instant,
    /// The whole recorded race.
    Full,
}

/// Where the replay was started from; Replay Exit returns there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Race,
    PauseMenu,
    Results,
    /// A saved race (file.rs): leaving it leaves the program's race.
    Saved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Director,
    /// A view of the player's `cameras.xml`.
    View(usize),
}

/// Post-finish replay boundaries share the race's overlay clock.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FinishFade {
    Prepare,
    Reveal,
    Play,
    Loop,
    Exit,
}

impl Session {
    /// Paused, scrubbed or in slow motion (the controller's modes 2, 0xB and 5), as the player
    /// left it, or standing at its end before it rewinds: the mix mode PausedReplay.
    pub(crate) fn wound(&self) -> bool {
        self.opening == Some(opening::Opening::Cover)
            || !self.held && (self.player.mode != player::Mode::Play || self.player.slow)
    }

    /// The race's replay ends: the screen darkens (`c_post_post_replay_hide_transition_noise`).
    pub(crate) fn leaving(&self) -> bool {
        self.finish_fade == Some(FinishFade::Exit)
    }
}

pub struct Session {
    pub kind: Kind,
    pub origin: Origin,
    /// The terminal-damage replay (flow `c_in_terminal_damage_loop`, state
    /// `instant_race_replay_silent` terminal="true", interface
    /// `terminal_replay_interface`): the director shows the zones'
    /// `TERMINAL` cameras; the image is the ordinary one (the preceding
    /// `terminal_fade` ends on Effect_0000).
    pub terminal: bool,
    pub player: player::Player,
    /// Whether the race was paused before the replay (`driving.paused` is set
    /// while one plays).
    pub(crate) resume_paused: bool,
    finish_fade: Option<FinishFade>,
    /// The rewind on the black screen (`opening`), and whether the end leads to it again.
    pub(crate) opening: Option<opening::Opening>,
    rewinds: bool,
    pub cameras: Vec<Choice>,
    pub camera: usize,
    /// The state shown this frame.
    pub shown: Option<Snapshot>,
    /// Frame numbers holding each car's deformation at the replay time, and
    /// those projected into the meshes.
    deformation: Vec<Option<u32>>,
    projected: Option<Vec<Option<u32>>>,
    /// The director's activation and the tick it happened at.
    activation: Option<(director::Activation, u64)>,
    shots: Option<Shots>,
    history: crate::camera::History,
    /// The car view `history` belongs to.
    view: Option<usize>,
    last_time: Option<f64>,
    hidden: Vec<(Entity, Visibility)>,
    idle: f32,
    laps: Vec<f64>,
    /// Collision one-shots of the frames the replay crossed forward this
    /// frame (`Replay::shots_between`), played by `collision_sound::replayed`.
    pub heard: Vec<frame::Shot>,
    /// The recorded contacts of the ticks of `advanced`, for `contact_sparks`.
    pub touched: Vec<frame::Touch>,
    /// Replay ticks crossed forward this frame, at most [`MAX_ADVANCED`].
    pub advanced: u32,
    /// The ticks crossed this frame in either direction, at most [`MAX_ADVANCED`]: the tyre and
    /// whine models, which the original also runs in a rewind.
    pub sounded: u32,
    /// The player did not step this frame: a flashback freeze, a finish
    /// replay's fade or its first-sample preparation, an opening rewind. The shown frame is held,
    /// so its sounds take the paused replay level (row 95).
    pub held: bool,
    /// The part to save as a clip (save.rs).
    pub marks: clip::Marks,
    /// Each shown car's words with its replayed state written in, for the
    /// tyre and whine models (`ReplayedWords`); car 0 is the player.
    pub words: Vec<ReplayedWords>,
    /// The audio camera of the shot shown (4139F0's view class, set by `frame_camera`): a
    /// director trackside shot is DetachedMultiCar, a car view its rig's class. `None` until
    /// the first shot is placed; the listeners then use the live view.
    pub audio_camera: Option<grid_tools::audio_mix::Camera>,
}

impl Session {
    /// A whole race is on show, after it or from its file: the replays a part
    /// can be saved of.
    pub(crate) fn can_mark(&self) -> bool {
        self.kind == Kind::Full && matches!(self.origin, Origin::Results | Origin::Saved)
    }
}

/// The most replay ticks the tyre and whine models run in one frame (fast
/// forward); more are skipped, as a seek is.
pub const MAX_ADVANCED: u32 = 8;
/// A forward step longer than this (ticks) is a seek: its one-shots are not
/// played.
pub(crate) const SEEK_TICKS: u64 = 60;

/// The collision one-shots played since the last recorded frame
/// (`collision_sound::tick`); the next replay frame takes them
/// (`Replay::record`). The original records the same messages
/// (`BroadcastMessage_AudioCollsion`, 42D580) into the replay's collision
/// channel (0x68A250, +0x2234); docs/REPLAY.md 2.7.
#[derive(Resource, Default)]
pub struct PendingShots(
    pub Vec<frame::Shot>,
    /// What each car drags over the road since the last tick and its flat tyres' wear
    /// (`frame::Effects::touching`, `worn`).
    pub Vec<([u32; 2], [u8; 4])>,
);

/// The contacts since the last recorded frame that could start an effect
/// (`contact_sparks::tick`), taken by the next one as [`PendingShots`] are.
#[derive(Resource, Default)]
pub struct PendingTouches(pub Vec<frame::Touch>);
impl PendingTouches {
    /// Per frame, that is per two ticks. AUTHORED; twelve cars in a heap stay
    /// below it.
    pub const LIMIT: usize = 64;
}

impl PendingShots {
    /// Bound while nothing records (a replay or a Flashback re-run holds it).
    pub const LIMIT: usize = 256;
    pub fn push(&mut self, shot: frame::Shot) {
        if self.0.len() < Self::LIMIT {
            self.0.push(shot);
        }
    }
}

/// One car's vehicle and physical words with the replayed state written over
/// a copy of the live words taken when the replay started: what the tyre
/// driver (`tyre_audio::Driver::tick`) and the gear whine
/// (`engine_audio_whine::Input::vehicle`) read. The original has no recorded
/// tyre or whine channel; the port regenerates both from the replayed cars
/// (docs/REPLAY.md 3.2) [I].
pub struct ReplayedWords {
    pub vehicle: Vec<u32>,
    pub physical: Vec<u32>,
}
impl ReplayedWords {
    pub fn of(runtime: &Runtime) -> Self {
        Self {
            vehicle: runtime.state.car.owner.vehicle.to_vec(),
            physical: runtime.state.car.owner.physical.to_vec(),
        }
    }
    /// Writes `car`'s recorded state into the words. The rest (wheel radius
    /// `+F4`, the gear tables, the driven wheels, the fuel flag, the front
    /// mass fraction) does not change in a race.
    pub fn show(&mut self, car: &Car) {
        fn put(words: &mut [u32], offset: usize, x: f32) {
            if let Some(w) = words.get_mut(offset / 4) {
                *w = x.to_bits();
            }
        }
        for (i, x) in car.pose.to_mat4().to_cols_array().into_iter().enumerate() {
            put(&mut self.physical, 0x1d0 + i * 4, x);
        }
        for (i, x) in car.velocity.to_array().into_iter().enumerate() {
            put(&mut self.physical, 0x220 + i * 4, x);
        }
        let e = &car.effects;
        let v = &mut self.vehicle;
        put(v, 0x15a0, e.mass);
        if let Some(w) = v.get_mut(0x196c / 4) {
            *w = u32::from(e.gear);
        }
        put(v, 0x1974, e.shift_time);
        put(v, 0x185c, e.drive_throttle);
        // Never leak the live car's punctures or detachments into a replay.
        for (bank, offset) in [0x22e0, 0x22e4].into_iter().enumerate() {
            if let Some(word) = v.get_mut(offset / 4) {
                *word = u32::from_le_bytes(std::array::from_fn(|i| {
                    (e.wheel_exclusions >> (4 * bank + i)) & 1
                }));
            }
        }
        for i in 0..4 {
            let o = 0x1990 + i * 0x150;
            for (j, x) in car.geometry[i].anchor.into_iter().enumerate() {
                put(v, o + j * 4, x);
            }
            // The recorded displacement is the lower of +40 and +4C [I].
            put(v, o + 0x40, car.wheels[i].displacement);
            put(v, o + 0x110, car.wheels[i].phase);
            let w = &e.wheels[i];
            if let Some(t) = v.get_mut((o + 0xc0) / 4) {
                *t = w.token;
            }
            put(v, o + 0xe0, w.radius);
            put(v, o + 0x104, w.omega);
            put(v, o + 0x138, w.load);
        }
    }
}

/// A director shot's camera at the replay samples since its activation: the
/// original records its camera state at 30 Hz and interpolates it (0x7F7810,
/// 0x81A110); the port steps it at each sample from the activation, so
/// seeking and rewinding show the same shot.
struct Shots {
    camera: usize,
    /// Frame of the activation.
    first: usize,
    state: director::State,
    shots: Vec<director::Shot>,
}

struct FlagActor {
    role: grid_tools::crowd_flags::Role,
    clips: flag_phase::Clips,
    state: flag_phase::State,
    previous: flag_phase::State,
}

#[derive(Resource)]
pub struct Replay {
    pub stream: stream::Stream,
    encoder: Encoder,
    decoder: Decoder,
    recorded: Option<(u64, u64)>,
    /// The last (segment, tick) whose lap events were read.
    seen: Option<(u64, u64)>,
    flag_cues: flags::Lane,
    flag_demand: flag_demand::History,
    flag_actors: Vec<FlagActor>,
    flag_tick: Option<(u64, u64)>,
    /// Player lap starts, ticks.
    laps: Vec<u64>,
    pub director: Option<director::Director>,
    /// The two directions have independent zone and camera indices.
    /// Keep the other leg ready without reading files on a driving tick.
    other_director: Option<director::Director>,
    director_subroute: u8,
    /// Camera index last applied to the viewer by `frame_camera`, only for an
    /// authored Static shot. An active director zone alone does not set it.
    pub(crate) static_track_camera: Option<usize>,
    /// Director zone entries of the player's car: (tick, zone).
    entries: Vec<(u64, usize)>,
    last_target: Option<Vec3>,
    pub session: Option<Session>,
    request: Option<(Kind, Origin)>,
    /// The replay ended this frame: its exit key belongs to it.
    pub exited: bool,
    /// What the ended replay hid, for `present` to show again.
    ending: Option<Vec<(Entity, Visibility)>>,
    /// Flashback state for the panel (`crate::flashback`).
    pub flashback: Option<FlashbackStatus>,
    /// A jump-in holds the session: no replay input.
    frozen: bool,
    /// The Flashback transition's camera (`crate::flashback`).
    pub flash_camera: Option<FlashCamera>,
    /// The requested session is the terminal-damage replay, anchored at the
    /// crash time (simulation seconds) when known.
    terminal_request: Option<Option<f64>>,
    /// The screen is fading to black for `request`; whether the race was paused before.
    covered: Option<bool>,
    /// That session plays the crash in slow motion ([`player::Player::crash`]), up to the time
    /// when the wreck screen opened.
    crash_slow_request: Option<Option<f64>>,
    /// The recording is a saved race: nothing is recorded, and [`Self::left`]
    /// asks to leave once its replay ended.
    saved: bool,
    left: bool,
    /// The file the recording came from.
    played: Option<Box<Played>>,
}

/// What a clip of a saved race takes over from its file.
struct Played {
    path: std::path::PathBuf,
    meta: file::Meta,
    go: Option<u64>,
    crashes: Vec<(u64, [f32; 3])>,
}

/// The camera a Flashback transition state selects [D 0x579D70]; flash 1's
/// selectReplayCamera keeps the replay's own camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlashCamera {
    /// selectOnCarCamera: the player car's `replay_driver2` view.
    OnCar,
    /// restoreInGameCamera: the camera the player drove with.
    InGame,
}

/// What the replay panel shows of Flashback.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FlashbackStatus {
    pub remaining: u32,
    /// A jump-in is possible at the replay time (the original's icon test,
    /// 0x542A00: 0x937150 and 0x4CAD80).
    pub possible: bool,
}

impl Replay {
    pub fn new(stream: stream::Stream, director: Option<director::Director>) -> Self {
        Self {
            stream,
            encoder: Encoder::default(),
            decoder: Decoder::default(),
            recorded: None,
            seen: None,
            flag_cues: flags::Lane::default(),
            flag_demand: flag_demand::History::default(),
            flag_actors: Vec::new(),
            flag_tick: None,
            laps: Vec::new(),
            director,
            other_director: None,
            director_subroute: 0,
            static_track_camera: None,
            entries: Vec::new(),
            last_target: None,
            session: None,
            request: None,
            exited: false,
            ending: None,
            flashback: None,
            frozen: false,
            flash_camera: None,
            terminal_request: None,
            covered: None,
            crash_slow_request: None,
            saved: false,
            left: false,
            played: None,
        }
    }

    /// Plays a saved race in place of the one just built, which never runs.
    pub fn play(&mut self, saved: file::Saved) {
        self.clear();
        let file::Saved { path, meta, side, stream } = saved;
        self.stream = stream;
        self.laps = side.laps;
        let zones = self.director.as_ref().map_or(0, |d| d.zones.len() as u64);
        self.entries = side.entries.into_iter().filter(|e| e.1 < zones).map(|(t, z)| (t, z as usize)).collect();
        self.flag_cues = flags::Lane::load(&side.cues);
        self.flag_demand = flag_demand::History::load(&side.demand, meta.ticks.1);
        self.played = Some(Box::new(Played { path, meta, go: side.go, crashes: side.crashes }));
        self.saved = true;
        self.request(Kind::Full, Origin::Saved);
    }

    /// The replay came from a file: the race behind it never runs.
    pub fn is_saved(&self) -> bool {
        self.saved
    }

    #[cfg(test)]
    pub fn saved_for_test() -> Self {
        let mut replay = Self::new(stream::Stream::new(Default::default(), None), None);
        replay.saved = true;
        replay
    }

    /// The whole recording for a saved replay, with its first and last tick;
    /// `None` without one, or when it came from a file itself.
    pub fn save(&self) -> Option<(file::Side, stream::Export, (u64, u64))> {
        let race = (!self.saved).then(|| self.stream.export()).flatten()?;
        let frames = self.stream.frames();
        Some((self.side(), race, (self.stream.tick(frames.start), self.stream.tick(frames.end - 1))))
    }

    /// Start and crashes are the race's own; the saver adds them.
    fn side(&self) -> file::Side {
        file::Side {
            laps: self.laps.clone(),
            entries: self.entries.iter().map(|&(t, z)| (t, z as u64)).collect(),
            cues: self.flag_cues.save(),
            demand: self.flag_demand.save(),
            go: self.played.as_ref().and_then(|p| p.go),
            crashes: self.played.as_ref().map(|p| p.crashes.clone()).unwrap_or_default(),
        }
    }

    /// The marked part of the shown replay for a clip: where its frames are
    /// read, which ones, and what playback needs beside them.
    fn clip(&self) -> Option<(clip::Source, clip::Part, file::Side)> {
        let session = self.session.as_ref()?;
        let (start, end) = session.marks.part((session.player.start, session.player.end))?;
        let near = |time: f64| (time / f64::from(DELTA)).round() as u64;
        let part = clip::part(&self.stream, (near(start), near(end)), |t| self.activation_at(t).map(|a| a.1))?;
        let source = match &self.played {
            Some(played) => clip::Source::File(played.path.clone()),
            None => clip::Source::Race(self.stream.export()?),
        };
        let side = self.side().until(part.ticks.1);
        Some((source, part, side))
    }

    /// The first tick shown when frames before it are only there to compute
    /// the first picture (a clip).
    pub fn begins(&self) -> Option<u64> {
        self.played.as_ref().filter(|p| p.meta.clip).map(|p| p.meta.ticks.0)
    }

    /// Diagnostics `replay_capture`: the offscreen capture waits for the
    /// replay to have played that long.
    pub fn capture_pending(&self) -> bool {
        let Some(seconds) = crate::settings::diagnostics().replay_capture else {
            return false;
        };
        self.session
            .as_ref()
            .is_none_or(|s| s.player.time - s.player.loop_from < seconds - 1e-6 && !s.player.at_end())
    }

    /// Flashback jump-in at `tick`, a recorded sample in memory: the later
    /// frames, laps and director entries are forgotten and recording goes on
    /// from it [D 0x93DDA0 cuts the stream at the frame at or before the
    /// replay time].
    pub fn cut(&mut self, segment: u64, tick: u64) -> bool {
        let Some(frame) = self.stream.at_or_before(tick) else {
            return false;
        };
        if self.stream.tick(frame) != tick || !self.stream.truncate(frame) {
            return false;
        }
        // Shared items and the per-frame words are written whole again; the
        // frame numbers after the cut are recorded anew.
        self.encoder = Encoder::default();
        self.decoder = Decoder::default();
        // The session's camera shots may reach past the cut (they run one
        // frame ahead of the replay time); they are made again from the cut
        // stream (the frame camera would index a frame no longer recorded).
        if let Some(s) = self.session.as_mut() {
            s.shots = None;
        }
        self.recorded = Some((segment, tick));
        self.seen = Some((segment, tick));
        let states: Vec<_> = self.flag_actors.iter()
            .map(|actor| self.flag_state_at(actor, tick).unwrap_or_default())
            .collect();
        for (actor, state) in self.flag_actors.iter_mut().zip(states) {
            actor.state = state;
            actor.previous = state;
        }
        self.flag_tick = Some((segment, tick));
        self.flag_cues.cut(segment, tick);
        self.flag_demand.cut(segment, tick);
        self.laps.retain(|&t| t <= tick);
        self.entries.retain(|&(t, _)| t <= tick);
        self.last_target = self
            .snapshot(frame)
            .and_then(|s| s.cars.first().map(|c| c.pose.translation()));
        true
    }

    /// Holds the session paused at `time` (the jump-in frame) with no input.
    pub fn freeze(&mut self, time: f64) {
        if let Some(session) = &mut self.session {
            session.player.time = time.clamp(session.player.start, session.player.end);
            session.player.mode = player::Mode::Pause;
            session.player.shuttle = 1.;
            session.idle = INTERFACE_TIMEOUT;
            self.frozen = true;
        }
    }

    /// Ends the session as Replay Exit does, without its key; the live view
    /// and HUD come back in `present`.
    pub fn finish(&mut self) -> Option<Origin> {
        self.frozen = false;
        self.flash_camera = None;
        let session = self.session.take()?;
        self.ending = Some(session.hidden);
        self.exited = true;
        Some(session.origin)
    }

    /// What the touch controls show of the replay on the screen; `saves` when
    /// the program can save one ([`save::Saver`]).
    pub(crate) fn touch_buttons(&self, saves: bool) -> crate::touch_controls::ReplayButtons {
        let Some(session) = self.session.as_ref().filter(|_| !self.frozen) else { return Default::default() };
        let marks = (saves && session.can_mark()).then(|| (session.marks.start.is_some(), session.marks.end.is_some()));
        let paused = session.player.mode != player::Mode::Play;
        crate::touch_controls::ReplayButtons {
            awake: paused || session.idle < INTERFACE_TIMEOUT,
            laps: session.kind == Kind::Full,
            flashback: session.kind == Kind::Instant && self.flashback.is_some_and(|f| f.possible),
            marks,
            // A race from a file is saved already, a part of it is not.
            save: marks.is_some() && (session.marks.any() || session.origin == Origin::Results),
            paused,
            slow: session.player.slow,
        }
    }

    /// A finger is on the screen.
    pub(crate) fn touched(&mut self) {
        if let Some(session) = &mut self.session {
            session.idle = 0.;
        }
    }

    /// The menus leave the input alone while this is true.
    pub fn owns_input(&self) -> bool {
        self.session.is_some() || self.exited || self.request.is_some()
    }

    pub fn request(&mut self, kind: Kind, origin: Origin) {
        self.request = Some((kind, origin));
        self.terminal_request = None;
        self.crash_slow_request = None;
    }

    /// The wreck screen's Replay: the terminal-damage replay of the
    /// [`INSTANT_REWIND`] seconds before the crash at `wreck` (simulation
    /// seconds) up to now; without a crash time, the last
    /// [`INSTANT_REWIND`] seconds. The original's replay-state handler
    /// 0x63EBC0 sets the window END to the replay's start and START to
    /// max(crash − 10 s [0xDB4FE4], oldest frame) (0x91CC00); rewind stops
    /// at START. Flashback stays possible, as the original's
    /// `terminal_replay_interface` has a `jump_in` link.
    pub fn request_terminal(&mut self, wreck: Option<f64>) {
        self.request = Some((Kind::Instant, Origin::Results));
        self.terminal_request = Some(wreck);
        self.crash_slow_request = None;
    }

    /// The wreck screen's Slow Motion, an extra: the same replay, begun with
    /// the crash in slow motion ([`player::Player::crash`]); the wreck screen
    /// opened at `shown`.
    pub fn request_crash_slow(&mut self, wreck: Option<f64>, shown: Option<f64>) {
        self.request_terminal(wreck);
        self.crash_slow_request = Some(shown);
    }

    /// A replay is on the screen.
    pub(crate) fn playing(&self) -> bool {
        self.session.is_some()
    }

    /// The final crash plays in slow motion, with the picture effect of
    /// `StateTerminalDamageReplay`.
    pub(crate) fn crash_slow(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.player.crash_end.is_some())
    }

    fn clear(&mut self) {
        self.covered = None;
        self.stream.clear();
        self.encoder = Encoder::default();
        self.decoder = Decoder::default();
        self.recorded = None;
        self.seen = None;
        self.flag_cues = flags::Lane::default();
        self.flag_demand = flag_demand::History::default();
        self.flag_tick = None;
        for actor in &mut self.flag_actors {
            actor.state = flag_phase::State::default();
            actor.previous = actor.state;
        }
        self.laps.clear();
        self.entries.clear();
        self.last_target = None;
    }

    fn record_flag_cues(&mut self, segment: u64, tick: u64, zone: InZone) {
        let frames = self.stream.frames();
        let oldest = (!frames.is_empty()).then(|| self.stream.tick(frames.start));
        let newest = frames.last().map(|index| self.stream.tick(index));
        // The push that fills the spool can still accept the last frame.
        let recordable = !self.stream.full() || newest.is_some_and(|last| tick <= last);
        let previous = self.flag_cues.live().filter(|view| view.segment == segment)
            .map(|view| view.zone);
        self.flag_cues.observe(segment, tick, zone, recordable, oldest);
        self.flag_demand.record(segment, tick, recordable, oldest);
        if !self.flag_actors.is_empty() && self.flag_tick != Some((segment, tick)) {
            let prior_tick = self.flag_tick.replace((segment, tick));
            if prior_tick.is_none_or(|(previous_segment, previous_tick)| {
                previous_segment != segment || previous_tick > tick
            }) {
                for actor in &mut self.flag_actors {
                    actor.state = flag_phase::State::default();
                    actor.previous = actor.state;
                }
                return;
            }
            let cues: Vec<_> = previous.into_iter().flat_map(|old| old.edges(zone)).collect();
            let demand = self.flag_demand.live()
                .map_or_else(flag_demand::Demand::default, |sample| sample.demand);
            for actor in &mut self.flag_actors {
                actor.previous = actor.state;
                let phase = actor.state.frame(&actor.clips).phase;
                actor.state.step(&actor.clips, actor.role, demand, &cues);
                let next = actor.state.frame(&actor.clips).phase;
                if phase != next {
                    println!("crowd_flag_phase role={:?} segment={segment} tick={tick} from={phase:?} to={next:?}", actor.role);
                }
            }
        }
    }

    pub(crate) fn install_crowd_flag_profiles(
        &mut self,
        profiles: Vec<(grid_tools::crowd_flags::Role, flag_phase::Clips)>,
    ) {
        self.flag_actors = profiles.into_iter().map(|(role, clips)| FlagActor {
            role, clips, state: flag_phase::State::default(), previous: flag_phase::State::default(),
        }).collect();
        self.flag_tick = None;
    }

    pub(crate) fn crowd_flag_pose(
        &self,
        role: grid_tools::crowd_flags::Role,
        shown_seconds: f64,
    ) -> Option<flag_phase::Pose> {
        let actor = self.flag_actors.iter().find(|actor| actor.role == role)?;
        // Evaluate from the preceding state; a cue arriving on the next
        // tick must not start a flag action early. Demand for T -> T+1 is
        // recorded on T+1, in both the forward and archived paths.
        let fraction = |tick| (shown_seconds - seconds(tick)) / f64::from(DELTA);
        let mut state = actor.state;
        let mut demand = flag_demand::Demand::default();
        let mut alpha = 0.;
        if self.session.is_some() {
            // An expired input prefix falls back to authored idle.
            state = flag_phase::State::default();
            if let Some(tick) = self.crowd_flag_replay_tick()
                && let Some(recorded) = self.flag_state_at(actor, tick)
            {
                state = recorded;
                if tick < self.stream.tick(self.stream.frames().end - 1)
                    && let Some(next) = self.flag_demand.recorded(tick + 1)
                {
                    demand = next.shown.demand;
                    alpha = fraction(tick);
                }
            }
        } else if let Some((_, tick)) = self.flag_tick
            && tick > 0 && shown_seconds < seconds(tick)
            && let Some(next) = self.flag_demand.live()
            && next.tick == tick
        {
            state = actor.previous;
            demand = next.demand;
            alpha = fraction(tick - 1);
        }
        Some(state.pose(&actor.clips, role, demand, alpha))
    }

    fn flag_state_at(&self, actor: &FlagActor, tick: u64) -> Option<flag_phase::State> {
        let cues = self.flag_cues.recorded(tick)?;
        let demand = self.flag_demand.recorded(tick)?;
        if cues.segment != demand.segment
            || cues.tick != demand.shown.tick
            || cues.prefix_missing
            || demand.prefix_missing
            || cues.initial_zone != InZone::default()
        {
            return None;
        }
        let first = demand.samples().next()?;
        if first.tick != cues.initial_tick {
            return None;
        }
        let seed = flag_phase::Seed {
            tick: first.tick, state: flag_phase::State::default(), demand: first.demand,
        };
        flag_phase::replay_at(
            &actor.clips, actor.role, seed, tick, cues.edges(), demand.samples(),
        ).map(|shown| shown.state)
    }

    pub(crate) fn restore_crowd_flag_seed(&mut self, driving: &crate::Driving) {
        self.flag_cues.restore_missing_seed(
            driving.segment,
            driving.runtime.ticks,
            crowd_flag_zone(driving),
        );
    }

    #[allow(dead_code, reason = "Cue view for the future authored marshal pose consumer")]
    pub(crate) fn crowd_flag_cues(&self) -> Option<flags::View<'_>> {
        if self.session.is_none() {
            return self.flag_cues.live();
        }
        self.flag_cues.recorded(self.crowd_flag_replay_tick()?)
    }

    /// Records the completed normal camera selection for the next fixed tick.
    /// Its replay counterpart only reads the saved view history.
    pub(crate) fn publish_crowd_flag_demand(
        &mut self,
        segment: u64,
        tick: u64,
        demand: flag_demand::Demand,
    ) {
        if self.session.is_none() {
            self.flag_demand.publish(segment, tick, demand);
        }
    }

    #[allow(dead_code, reason = "Called by the future authored marshal pose consumer")]
    pub(crate) fn crowd_flag_replay_demand(&self) -> Option<flag_demand::View<'_>> {
        self.flag_demand.recorded(self.crowd_flag_replay_tick()?)
    }

    #[allow(dead_code, reason = "Called by the future authored marshal pose consumer")]
    pub(crate) fn live_crowd_flag_demand(&self) -> Option<flag_demand::Sample> {
        if self.session.is_some() {
            return None;
        }
        self.flag_demand.live()
    }

    fn crowd_flag_replay_tick(&self) -> Option<u64> {
        let session = self.session.as_ref()?;
        let frames = self.stream.frames();
        if frames.is_empty() || !session.player.time.is_finite() {
            return None;
        }
        let tick = (session.player.time / f64::from(DELTA)).max(0.0).floor() as u64;
        Some(tick.clamp(self.stream.tick(frames.start), self.stream.tick(frames.end - 1)))
    }

    /// Bind the recording to the actual grid, including a return to the
    /// first grid on a whole-event restart. A missing director leaves the
    /// car views available, never the other direction's trackside shots.
    fn prepare_recording(&mut self, segment: u64, tick: u64, subroute: u8, shots: &mut Vec<frame::Shot>) {
        let switched = self.director_subroute != subroute;
        if switched || self.seen.is_some_and(|(s, t)| s != segment || tick < t) {
            self.clear();
            shots.clear();
        }
        if switched {
            std::mem::swap(&mut self.director, &mut self.other_director);
            self.director_subroute = subroute;
            log_line!(
                "drive_race_replay version=1 event=direction subroute={subroute} director_cameras={} zones={}",
                self.director.as_ref().map_or(0, |d| d.cameras.len()),
                self.director.as_ref().map_or(0, |d| d.zones.len()),
            );
        }
    }

    /// Records the cars and props if `tick` is due (see [`sample_due`]).
    /// `shots` holds the collision one-shots played since the last frame
    /// ([`PendingShots`]); the frame takes them. `touching` is each car's
    /// (`frame::Effects::touching`, `worn`).
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        segment: u64,
        runtimes: &[&Runtime],
        smoking: Option<usize>,
        props: Option<Props>,
        lost: impl Fn(usize, usize) -> Option<Mat4>,
        parts: impl Fn(usize) -> Vec<frame::Part>,
        shots: &mut Vec<frame::Shot>,
        touches: &mut Vec<frame::Touch>,
        touching: &[([u32; 2], [u8; 4])],
    ) {
        let Some(player) = runtimes.first() else {
            shots.clear();
            touches.clear();
            return;
        };
        // The race holds while a replay plays. A Flashback re-runs its ticks
        // from a checkpoint before the cut frame under the session (over
        // several frames); recording those as a rewound race would clear the
        // stream, so recording resumes when the session ends.
        if self.session.is_some() {
            shots.clear();
            touches.clear();
            return;
        }
        let tick = player.ticks;
        self.prepare_recording(segment, tick, player.route().subroute(), shots);
        // Of this race, not of the one before a restart.
        touches.retain(|t| t.tick <= tick && tick - t.tick < SEEK_TICKS);
        // Lap starts of the player (Started, then every Finished).
        if self.seen != Some((segment, tick)) {
            self.seen = Some((segment, tick));
            for event in &player.lap_events {
                use grid_world::lap_timing::Event;
                if matches!(event, Event::Started { .. } | Event::Finished(_)) {
                    self.laps.push(tick);
                }
            }
        }
        if !sample_due(self.recorded.map(|(_, t)| t), tick) || self.stream.full() {
            return;
        }
        let snapshot = Snapshot {
            tick,
            cars: runtimes
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let mut car = car(r, |w| lost(i, w), parts(i));
                    if i > 0 {
                        // Only the player has damage loops (457BE0); the engine's
                        // level also makes it smoke.
                        car.effects.damage = frame::DamageEffects { engine: car.effects.damage.engine, ..Default::default() };
                    }
                    car.effects.staged_smoke = smoking == Some(i);
                    (car.effects.touching, car.effects.worn) = touching.get(i).copied().unwrap_or_default();
                    car
                })
                .collect(),
            props,
            shots: std::mem::take(shots),
            touches: std::mem::take(touches),
        };
        let target = snapshot.cars[0].pose.translation();
        if let Some(d) = &self.director {
            if let Some(from) = self.last_target {
                self.entries.extend(d.crossed(from, target).into_iter().map(|zone| (tick, zone)));
            } else if let Some(zone) = d.opening_zone(target) {
                self.entries.push((tick, zone));
            }
        }
        self.last_target = Some(target);
        self.stream.record(&mut self.encoder, &snapshot);
        self.recorded = Some((segment, tick));
    }

    /// The collision one-shots of the frames after tick `after` up to tick
    /// `upto`, oldest first.
    pub fn shots_between(&mut self, after: u64, upto: u64) -> Vec<frame::Shot> {
        let Some(mut i) = self.stream.at_or_before(upto) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        while let Some(frame) = self.stream.read(i).and_then(|b| frame::decode(&b)) {
            if frame.tick <= after {
                break;
            }
            found.push(frame.shots);
            if i <= self.stream.frames().start {
                break;
            }
            i -= 1;
        }
        found.into_iter().rev().flatten().collect()
    }

    /// The recorded contacts after tick `after` up to tick `upto`.
    pub fn touches_between(&mut self, after: u64, upto: u64) -> Vec<frame::Touch> {
        let frames = self.stream.frames();
        let Some(mut i) = self.stream.at_or_before(upto) else {
            return Vec::new();
        };
        // The ticks after a frame are in the next one.
        if self.stream.tick(i) < upto && i + 1 < frames.end {
            i += 1;
        }
        let mut found = Vec::new();
        while let Some(frame) = self.stream.read(i).and_then(|b| frame::decode(&b)) {
            if frame.tick <= after {
                break;
            }
            found.push(frame.touches);
            if i <= frames.start {
                break;
            }
            i -= 1;
        }
        found.into_iter().rev().flatten().filter(|t| t.tick > after && t.tick <= upto).collect()
    }

    /// Frame `frame` with its shared items resolved.
    pub fn snapshot(&mut self, frame: usize) -> Option<Snapshot> {
        let Replay {
            decoder, stream, ..
        } = self;
        decoder.snapshot(frame, |n| stream.read(n))
    }

    /// Where each car's deformation shown at `frame` was written.
    fn deformation_frames(&mut self, frame: usize) -> Vec<Option<u32>> {
        let Some(decoded) = self.stream.read(frame).and_then(|b| frame::decode(&b)) else {
            return Vec::new();
        };
        decoded
            .cars
            .iter()
            .map(|c| match &c.deformation {
                None => None,
                Some(Shared::Inline(_)) => Some(frame as u32),
                Some(Shared::At(at)) => Some(*at),
            })
            .collect()
    }

    /// The interpolated state at `time` (simulation seconds).
    pub fn state_at(&mut self, time: f64) -> Option<Snapshot> {
        let tick = time / f64::from(DELTA);
        let i = self.stream.at_or_before(tick.max(0.).floor() as u64)?;
        let a = self.snapshot(i)?;
        let next = i + 1;
        if next >= self.stream.frames().end {
            return Some(a);
        }
        let Some(b) = self.snapshot(next) else {
            return Some(a);
        };
        let span = (b.tick - a.tick) as f64;
        let t = ((tick - a.tick as f64) / span).clamp(0., 1.) as f32;
        let since = ((tick - a.tick as f64).max(0.) * f64::from(DELTA)) as f32;
        Some(frame::interpolate(&a, &b, t, since))
    }

    /// The director's activation at `tick`.
    #[cfg(test)]
    pub fn activation(&self, tick: u64) -> Option<director::Activation> {
        self.activation_at(tick).map(|(a, _)| a)
    }

    /// The director's activation at `tick` and the tick of that activation
    /// (0 for the initial camera).
    pub fn activation_at(&self, tick: u64) -> Option<(director::Activation, u64)> {
        let terminal = self.session.as_ref().is_some_and(|s| s.terminal);
        self.activation_for(tick, terminal)
    }

    /// [`Self::activation_at`] for an ordinary (`terminal` false) or a
    /// terminal-damage replay.
    fn activation_for(&self, tick: u64, terminal: bool) -> Option<(director::Activation, u64)> {
        let d = self.director.as_ref()?;
        let n = self.entries.partition_point(|&(t, _)| t <= tick);
        self.entries[..n]
            .iter()
            .rev()
            .find_map(|&(t, z)| {
                let zone = &d.zones[z];
                // A zone without a terminal camera keeps its ordinary one [I].
                let a = if terminal {
                    zone.terminal.clone().or_else(|| zone.activation.clone())
                } else {
                    zone.activation.clone()
                };
                a.map(|a| (a, t))
            })
            .or_else(|| d.initial.clone().map(|a| (a, 0)))
    }

    /// The player's car in frame `frame`: tick, pose and velocity.
    fn player_in(
        decoder: &mut Decoder,
        stream: &mut stream::Stream,
        frame: usize,
    ) -> Option<(u64, Pose, Vec3)> {
        let f = decoder.snapshot(frame, |n| stream.read(n))?;
        let car = f.cars.first()?;
        Some((f.tick, car.pose, car.velocity))
    }

    /// The trackside camera `camera` activated at tick `from`, at `time`;
    /// `true` when the shot is new.
    fn director_shot(&mut self, camera: usize, from: u64, time: f64) -> Option<(director::Shot, bool)> {
        let Replay {
            director,
            stream,
            decoder,
            session,
            ..
        } = self;
        let camera = director.as_ref()?.cameras.get(camera).map(|c| (camera, c))?;
        let session = session.as_mut()?;
        let tick = time / f64::from(DELTA);
        let frames = stream.frames();
        let i = stream.at_or_before(tick.max(0.).floor() as u64)?;
        let first = stream.at_or_before(from).unwrap_or(frames.start).max(frames.start);
        let mut shots = session
            .shots
            .take()
            .filter(|s| s.camera == camera.0 && s.first == first && i >= first);
        let fresh = shots.is_none();
        if fresh {
            let (_, pose, velocity) = Self::player_in(decoder, stream, first)?;
            let (state, shot) = camera.1.start(&pose, velocity);
            shots = Some(Shots {
                camera: camera.0,
                first,
                state,
                shots: vec![shot],
            });
        }
        let mut s = shots?;
        let last = (i + 1).min(frames.end - 1).max(first);
        let mut previous = stream.tick(first + s.shots.len() - 1);
        while first + s.shots.len() <= last {
            let Some((tick, pose, velocity)) = Self::player_in(decoder, stream, first + s.shots.len()) else {
                break;
            };
            let dt = (tick.saturating_sub(previous)) as f32 * DELTA;
            s.shots.push(camera.1.step(&mut s.state, &pose, velocity, dt));
            previous = tick;
        }
        let k = (i.max(first) - first).min(s.shots.len() - 1);
        let mut shot = s.shots[k];
        if let Some(next) = s.shots.get(k + 1) {
            let (a, b) = (stream.tick(first + k) as f64, stream.tick(first + k + 1) as f64);
            if b > a {
                shot = shot.lerp(*next, ((tick - a) / (b - a)).clamp(0., 1.) as f32);
            }
        }
        session.shots = Some(s);
        Some((shot, fresh))
    }

    /// The readable window for `kind`, simulation seconds.
    pub fn window(&self, kind: Kind) -> Option<(f64, f64)> {
        let frames = self.stream.frames();
        if frames.is_empty() {
            return None;
        }
        let first = match kind {
            Kind::Instant => self.stream.memory_start().min(frames.end - 1),
            Kind::Full => self.begins().and_then(|t| self.stream.at_or_before(t)).unwrap_or(frames.start),
        };
        Some((
            seconds(self.stream.tick(first)),
            seconds(self.stream.tick(frames.end - 1)),
        ))
    }

    /// A new session, or `None` with nothing recorded.
    pub fn start(&mut self, kind: Kind, origin: Origin, paused: bool, views: &crate::camera::Views) -> bool {
        let terminal_request = self.terminal_request.take();
        let terminal = terminal_request.is_some();
        let crash_slow = self.crash_slow_request.take();
        let Some((mut start, end)) = self.window(kind) else {
            return false;
        };
        let from = match (kind, terminal_request) {
            (Kind::Instant, Some(Some(wreck))) => {
                // After two minutes in the wreck menu only the spooled part still holds the crash.
                if crash_slow.is_some() {
                    start = seconds(self.stream.tick(self.stream.frames().start));
                }
                // The terminal window: rewind stops at its START.
                start = terminal_start(start, end, wreck);
                start
            }
            (Kind::Instant, _) => end - INSTANT_REWIND,
            (Kind::Full, _) => start,
        };
        let player = match (terminal_request, crash_slow) {
            (Some(Some(wreck)), Some(shown)) if start < wreck => player::Player::crash(start, end, wreck).until(shown),
            _ => player::Player { loops: !terminal, ..player::Player::new(start, end, from) },
        };
        let mut cameras = Vec::new();
        if self.director.is_some() {
            cameras.push(Choice::Director);
        }
        // The car's replay views, then its race views (AUTHORED order).
        cameras.extend(
            views
                .0
                .iter()
                .enumerate()
                .filter(|(_, v)| v.hidden && v.ident.starts_with("replay_"))
                .map(|(i, _)| Choice::View(i)),
        );
        cameras.extend(
            views
                .0
                .iter()
                .enumerate()
                .filter(|(_, v)| !v.hidden)
                .map(|(i, _)| Choice::View(i)),
        );
        self.session = Some(Session {
            kind,
            origin,
            terminal,
            player,
            resume_paused: paused,
            finish_fade: None,
            opening: None,
            rewinds: false,
            cameras,
            camera: 0,
            shown: None,
            deformation: Vec::new(),
            projected: None,
            activation: None,
            shots: None,
            history: Default::default(),
            view: None,
            last_time: None,
            hidden: Vec::new(),
            idle: 0.,
            laps: self.laps.iter().map(|&t| seconds(t)).collect(),
            heard: Vec::new(),
            touched: Vec::new(),
            advanced: 0,
            sounded: 0,
            held: true,
            marks: Default::default(),
            words: Vec::new(),
            audio_camera: None,
        });
        true
    }
}

/// The terminal window's START: [`INSTANT_REWIND`] seconds before the crash
/// at `wreck`, not before the `oldest` frame (0x91CC00) nor after `end`.
fn terminal_start(oldest: f64, end: f64, wreck: f64) -> f64 {
    (wreck - INSTANT_REWIND).max(oldest).min(end)
}

fn car(runtime: &Runtime, lost: impl Fn(usize) -> Option<Mat4>, parts: Vec<frame::Part>) -> Car {
    let v = runtime.velocity();
    let (wheels, road) = (runtime.wheels(), runtime.road_travel());
    let deformation = runtime
        .deformation_enabled
        .then(|| grid_tools::body_deformation::Field::read_current(&runtime.state.car.owner.vehicle).ok())
        .flatten()
        .map(|(nodes, active)| Deformation {
            active,
            wheel_fade: crate::ground_ao::fade::wheel_rows(&runtime.state.car.owner.vehicle),
            nodes,
        });
    Car {
        pose: Pose::from_mat4(Mat4::from_cols_array(&runtime.pose())),
        sway: frame::sway(runtime),
        velocity: Vec3::new(v[0], v[1], v[2]),
        wheels: std::array::from_fn(|k| Wheel {
            displacement: wheels[k].displacement,
            steering: runtime.drawn_steering(k),
            phase: wheels[k].phase,
            spin: crate::wheel_presentation::angular_speed(runtime, k),
            road: road[k],
        }),
        geometry: std::array::from_fn(|k| WheelGeometry {
            anchor: wheels[k].anchor,
            axis: wheels[k].axis,
            deformation_translation: wheels[k].deformation_translation,
            deformation_orientation: wheels[k].deformation_orientation,
            look: runtime.wheel_look(k),
        }),
        deformation,
        lost: std::array::from_fn(|k| lost(k).map(Pose::from_mat4)),
        parts,
        effects: effects(runtime),
        dirt: runtime.dirt(),
    }
}

/// The ground effects' source words of `runtime` (see [`frame::Effects`]).
pub fn effects(runtime: &Runtime) -> frame::Effects {
    let b = &runtime.state.car.owner.vehicle;
    let f = |o: usize| f32::from_bits(b[o / 4]);
    let byte = |o: usize| (b[o / 4] >> (o % 4 * 8)) & 255;
    let w = runtime.angular_velocity();
    // The engine sound's control as engine_sound builds it for a live car.
    let throttle = if runtime.wrecked() {
        0.
    } else {
        grid_tools::engine_audio::Control::applied_throttle(b)
    };
    let engine = grid_tools::engine_audio::Control::vehicle(b, throttle, true, 0);
    frame::Effects {
        angular_velocity: Vec3::new(w[0], w[1], w[2]),
        speed: f(0x1648),
        mass: f(0x15a0),
        rear_coefficient: f(0x1008),
        handbrake: byte(0x1640) != 0,
        open_wheel: b[0xeda8 / 4] != 0,
        staged_smoke: false,
        rpm: engine.normalized_rpm,
        throttle: engine.throttle,
        gear: u8::try_from(engine.gear.min(15)).unwrap_or(0),
        wheel_exclusions: (0..8).fold(0, |mask, i| {
            mask | (u8::from(byte(0x22e0 + i) != 0) << i)
        }),
        shift_time: f(0x1974),
        drive_throttle: f(0x185c),
        starter: byte(0x1860) != 0,
        turbo_damage: crate::engine_sound::turbo_damage(b),
        radiator_damage: (f(0xcdf8).clamp(0., 1.) * 63.).round() as u8,
        lamps: [f32::from(f(0xe20) > 0.), f32::from(runtime.reverse_gear())],
        touching: [0; 2],
        worn: [0; 4],
        damage: frame::DamageEffects {
            engine: f(0xcdfc),
            brake: f(0xe20),
            steering: f(0xe30),
            wheels: std::array::from_fn(|i| f(0xce08 + 4 * i)),
            suspension: std::array::from_fn(|i| f(0xce18 + 4 * i)),
            brakes: std::array::from_fn(|i| f(0xce28 + 4 * i)),
        },
        wheels: std::array::from_fn(|i| {
            let o = 0x1990 + i * 0x150;
            frame::WheelEffects {
                token: b[(o + 0xc0) / 4],
                contact_normal: std::array::from_fn(|lane| f(o + 0xd0 + lane * 4)),
                radius: f(o + 0xe0),
                width: f(o + 0xf8),
                load: f(o + 0x138),
                excess: f(o + 0xac),
                rear_term: f(o + 0x148),
                omega: f(o + 0x104),
                steer: [f(o + 0x28), f(o + 0x2c)],
                handbraked: byte(o + 0xfc) != 0,
            }
        }),
    }
}

/// The live props as recorded.
pub fn props(world: &grid_tools::dynamic_props::PropWorld, bodies: &[grid_world::contact_groups::Body]) -> Props {
    Props {
        broken: world.broken.clone(),
        pieces: world
            .poses(bodies)
            .into_iter()
            .map(|(b, s, m)| frame::Piece {
                breakable: b as u16,
                spec: s as u16,
                pose: Pose::from_mat4(crate::dynamic_props::pose(&m)),
            })
            .collect(),
    }
}

/// The live presentation's caliper transform from a replayed wheel.
fn caliper_motion(wheel: &Wheel, geometry: &WheelGeometry) -> Mat4 {
    crate::caliper_motion(wheel_pose(wheel, geometry))
}

/// The live presentation's wheel transform from a replayed wheel.
pub fn wheel_motion(wheel: &Wheel, geometry: &WheelGeometry) -> Mat4 {
    crate::wheel_motion(wheel_pose(wheel, geometry))
}

fn wheel_pose(wheel: &Wheel, geometry: &WheelGeometry) -> grid_tools::source_vehicle::WheelPose {
    let (displacement, shift, camber) = geometry.look.place(geometry.anchor[0], wheel.road);
    grid_tools::source_vehicle::WheelPose {
        anchor: geometry.anchor,
        axis: geometry.axis,
        displacement,
        steering: wheel.steering,
        phase: wheel.phase,
        shift,
        camber,
        wobble: geometry.look.tilt(wheel.spin),
        deformation_translation: geometry.deformation_translation,
        deformation_orientation: geometry.deformation_orientation,
    }
}

pub fn install(
    app: &mut App,
    root: &std::path::Path,
    route: &grid_tools::route::Route,
    other_route: Option<&grid_tools::route::Route>,
) {
    let load = |route: &grid_tools::route::Route| match director::Director::load(root, route) {
        Ok(d) => Some(d),
        Err(error) => {
            warn!("Replay director unavailable; car views only: {error}");
            None
        }
    };
    let director = load(route);
    let spool = crate::settings::data_dir().join("replay-cache").join("replay.spool");
    let stream = stream::Stream::new(stream::Limits::default(), Some(spool));
    log_line!(
        "drive_race_replay version=1 event=install sample_hz={SAMPLE_HZ} memory_bytes={} spool={} director_cameras={} zones={}",
        stream::MEMORY_BYTES,
        stream.spooling(),
        director.as_ref().map_or(0, |d| d.cameras.len()),
        director.as_ref().map_or(0, |d| d.zones.len()),
    );
    let mut replay = Replay::new(stream, director);
    replay.director_subroute = route.subroute();
    replay.other_director = other_route.and_then(load);
    save::install(app);
    app.insert_resource(replay)
        .init_resource::<PendingShots>()
        .init_resource::<PendingTouches>()
        .add_systems(
            FixedUpdate,
            record
                .after(crate::drive_tick)
                .after(crate::damage_parts::tick)
                .after(crate::collision_sound::tick)
                .after(crate::contact_sparks::tick),
        )
        // Before all of `Update`, so that a frame reads one replay time.
        .add_systems(
            RunFixedMainLoop,
            control
                .after(crate::shown_alpha)
                .in_set(RunFixedMainLoopSystems::AfterFixedMainLoop),
        )
        .add_systems(Update, leave_saved)
        .add_systems(Update, frame_camera.in_set(crate::engine_sound::PlaceView).after(crate::drive_present).after(control))
        .add_systems(
            PostUpdate,
            present.before(bevy::transform::TransformSystems::Propagate),
        );
}

/// Back to the list of saved races once the replay of one ended.
fn leave_saved(
    mut replay: ResMut<Replay>,
    from_menu: Option<Res<crate::event_menu::FromMenu>>,
    mut exit: MessageWriter<AppExit>,
) {
    if replay.left && replay.saved {
        replay.saved = false;
        crate::event_menu::leave(&mut exit, from_menu.is_some());
    }
}

fn crowd_flag_zone(driving: &crate::Driving) -> InZone {
    let Some(opponents) = &driving.opponents else {
        return InZone::default();
    };
    let Some(flags) = &opponents.flags else {
        return InZone::default();
    };
    let pose = driving.runtime.pose();
    let arc = opponents.ai.line.arc([pose[12], pose[13], pose[14]]);
    InZone::sample(flags, f64::from(arc))
}

/// Records after the fixed tick (and the damage parts' tick).
pub fn record(
    mut replay: ResMut<Replay>,
    driving: Res<crate::Driving>,
    damage: Option<Res<crate::damage_parts::DamageParts>>,
    (pending, touches): (Option<ResMut<PendingShots>>, Option<ResMut<PendingTouches>>),
    grid_presentation: Option<Res<crate::race_start::Presentation>>,
) {
    if replay.saved {
        return;
    }
    if grid_presentation.is_some_and(|p| !p.lights()) {
        if let Some(mut pending) = pending {
            pending.0.clear();
        }
        if let Some(mut touches) = touches {
            touches.0.clear();
        }
        return;
    }
    let mut none = PendingShots::default();
    let mut untouched = Vec::new();
    let PendingShots(shots, touching) = match pending {
        Some(p) => p.into_inner(),
        None => &mut none,
    };
    let runtimes: Vec<&Runtime> = std::iter::once(&driving.runtime)
        .chain(
            driving
                .opponents
                .iter()
                .flat_map(|o| o.multi.cars.iter().skip(1)),
        )
        .collect();
    let props = match &driving.opponents {
        Some(o) => o.multi.dynamic_props().map(|p| props(p, o.multi.bodies())),
        None => driving
            .runtime
            .dynamic_props()
            .map(|p| props(p, &driving.runtime.state.world.groups.bodies)),
    };
    replay.record(
        driving.segment,
        &runtimes,
        driving.opponents.as_ref().and_then(|o| o.pacing.smoking),
        props,
        |car, wheel| damage.as_ref().and_then(|d| d.lost_wheel(car, wheel)),
        |car| damage.as_ref().map_or_else(Vec::new, |d| d.shown_parts(car)),
        shots,
        touches.map_or(&mut untouched, |t| &mut t.into_inner().0),
        touching,
    );
    if replay.session.is_none() {
        replay.record_flag_cues(
            driving.segment,
            driving.runtime.ticks,
            crowd_flag_zone(&driving),
        );
    }
}

fn input(actions: &Actions) -> player::Input {
    player::Input {
        pause: actions.pressed(Action::ReplayPause),
        rewind: actions.value(Action::ReplayRewind),
        fast_forward: actions.value(Action::ReplayFastForward),
        next_lap: actions.pressed(Action::ReplayNextLap),
        previous_lap: actions.pressed(Action::ReplayPreviousLap),
        slow: actions.pressed(Action::ReplaySlowMotion),
        step_back: actions.pressed(Action::ReplayStepBack),
        step_forward: actions.pressed(Action::ReplayStepForward),
    }
}

/// A saved replay starts when a race would: once the scene behind the loading
/// cover can be drawn. Before that the player saw the replay's clock run over
/// an empty picture.
fn not_yet(
    request: Option<(Kind, Origin)>,
    fade: Option<&crate::transition::Fade>,
    warmup: Option<&crate::pipeline_warmup::Warmup>,
) -> bool {
    matches!(request, Some((_, Origin::Saved)))
        && (fade.is_some_and(|f| f.starting()) || warmup.is_some_and(|w| !w.ready()))
}

/// Starts requested replays, runs the playing one and ends it on Replay Exit.
#[allow(clippy::too_many_arguments)]
pub fn control(
    mut replay: ResMut<Replay>,
    mut driving: ResMut<crate::Driving>,
    actions: Res<Actions>,
    mut shifts: ResMut<crate::input::ShiftQueue>,
    menu: Option<Res<crate::pause_menu::PauseMenu>>,
    post: Option<Res<crate::post_race::PostRace>>,
    cameras: Option<Res<crate::camera::Cameras>>,
    time: Option<Res<Time<Real>>>,
    mut fade: Option<ResMut<crate::transition::Fade>>,
    warmup: Option<Res<crate::pipeline_warmup::Warmup>>,
) {
    use crate::transition::Speed;
    let replay = &mut *replay;
    replay.exited = false;
    if not_yet(replay.request, fade.as_deref(), warmup.as_deref()) {
        return;
    }
    let dt = time.map_or(0., |t| t.delta_secs()).min(0.1);
    // Diagnostics replay_capture: an Instant Replay once the script ended.
    if crate::settings::diagnostics().replay_capture.is_some()
        && replay.session.is_none()
        && replay.request.is_none()
        && !replay.exited
        && driving.scripted_ticks.is_some_and(|n| driving.runtime.ticks >= n)
        && !driving.paused
    {
        if crate::settings::diagnostics().replay_terminal {
            let wreck = post.as_ref().and_then(|p| p.wreck_tick).map(seconds);
            if crate::settings::diagnostics().replay_slow {
                replay.request_crash_slow(wreck, post.as_ref().and_then(|p| p.wreck_shown).map(seconds));
            } else {
                replay.request_terminal(wreck);
            }
        } else if crate::settings::diagnostics().replay_full {
            replay.request(Kind::Full, Origin::Results);
        } else {
            replay.request(Kind::Instant, Origin::Race);
        }
    }
    // The Instant Replay action in the race (flow `c_in_instant_replay`).
    if replay.session.is_none()
        && replay.request.is_none()
        && actions.pressed(Action::InstantReplay)
        && !driving.paused
        && driving.failure.is_none()
        && !menu.as_ref().is_some_and(|m| m.open)
        && !post.as_ref().is_some_and(|p| p.active())
    {
        replay.request(Kind::Instant, Origin::Race);
    }
    let exit = actions.pressed(Action::ReplayExit);
    if let Some(fade) = fade.as_deref_mut()
        && !replay.cover(&mut driving, fade, exit)
    {
        return;
    }
    if let Some((kind, origin)) = replay.request.take() {
        let covered = replay.covered.take();
        let fallback = crate::camera::Views::fallback();
        let views = cameras.as_ref().map_or(&fallback, |c| &c.views);
        if replay.start(kind, origin, covered.unwrap_or(driving.paused), views) {
            driving.paused = true;
            let s = replay.session.as_mut().unwrap();
            if covered.is_some() {
                s.open();
            }
            s.player.slow = crate::settings::diagnostics().replay_slow && s.player.crash_end.is_none();
            if kind == Kind::Full && matches!(origin, Origin::Results | Origin::Saved)
                && let Some(fade) = fade.as_mut()
                // By itself after the statistics, or chosen on a board, which has darkened.
                && (origin == Origin::Saved || fade.is_black() || post.as_ref().is_some_and(|p| p.stage == crate::post_race::Stage::FinishReplay))
            {
                fade.cover();
                s.finish_fade = Some(FinishFade::Prepare);
            }
            let s = &*s;
            log_line!(
                "drive_race_replay version=1 event=start kind={kind:?} origin={origin:?} segment={} tick={} from={:.3} start={:.3} end={:.3} slow={} terminal={} frames={} memory_bytes={} spooled_bytes={}",
                driving.segment,
                driving.runtime.ticks,
                s.player.time,
                s.player.start,
                s.player.end,
                s.player.slow,
                s.terminal,
                replay.stream.frames().len(),
                replay.stream.memory_bytes(),
                replay.stream.spooled_bytes()
            );
        } else {
            log_line!("drive_race_replay version=1 event=empty kind={kind:?}");
            replay.exited = true;
        }
        *shifts = crate::input::ShiftQueue::default();
        // An automatic replay can receive Exit on the frame it opens.
        // Handle it under the cover just installed, before showing any frame.
        if !exit || replay.session.as_ref().is_none_or(|s| s.finish_fade != Some(FinishFade::Prepare)) {
            return;
        }
    }
    let Some(session) = replay.session.as_mut() else {
        return;
    };
    session.heard.clear();
    session.touched.clear();
    (session.advanced, session.sounded) = (0, 0);
    session.held = true;
    *shifts = crate::input::ShiftQueue::default();
    if replay.frozen {
        return;
    }
    if let Some(fade) = fade.as_mut() {
        // Exit is an edge, not a held key. Keep it even during the first
        // reveal and the loop boundary. A loop is already fading to black:
        // redirect that fade instead of restarting it or showing frame one.
        if exit && let Some(phase) = &mut session.finish_fade {
            match phase {
                FinishFade::Play | FinishFade::Reveal => {
                    fade.fade_to_black(Speed::Normal, "post_race_replay_exit");
                }
                FinishFade::Prepare | FinishFade::Loop | FinishFade::Exit => {}
            }
            *phase = FinishFade::Exit;
        }
        match session.finish_fade {
            Some(FinishFade::Reveal) if !fade.done() => return,
            Some(FinishFade::Reveal) => {
                session.finish_fade = Some(FinishFade::Play);
                log_line!("drive_race_replay version=1 event=finish_replay_ready");
            }
            Some(FinishFade::Loop | FinishFade::Exit) if !fade.is_black() => return,
            Some(FinishFade::Loop) => {
                session.player.time = session.player.loop_from;
                session.last_time = None;
                session.history = Default::default();
                session.shots = None;
                session.finish_fade = Some(FinishFade::Prepare);
            }
            _ => {}
        }
    } else {
        session.finish_fade = None;
    }
    let preparing = session.finish_fade == Some(FinishFade::Prepare);
    if session.finish_fade == Some(FinishFade::Exit) || exit {
        let origin = session.origin;
        if origin == Origin::Saved {
            // The race behind it was never driven: stay black and leave.
            if !replay.left {
                log_line!("drive_race_replay version=1 event=exit origin={origin:?} time={:.3}", session.player.time);
            }
            replay.left = true;
            return;
        }
        driving.paused = session.resume_paused;
        log_line!(
            "drive_race_replay version=1 event=exit origin={origin:?} time={:.3}",
            session.player.time
        );
        if session.opening.is_some() && let Some(fade) = fade.as_mut() {
            fade.fade_to_clear(Speed::Normal, "instant_replay_exit");
        } else if session.leaving()
            && post.as_ref().is_some_and(|p| p.stage != crate::post_race::Stage::FinishReplay)
            && let Some(fade) = fade.as_mut()
        {
            // Back on the board it was chosen on.
            fade.fade_to_clear(Speed::Normal, "post_race_results");
        }
        // `present` restores the live view and HUD this frame.
        replay.finish();
        return;
    }
    let preparing = session.wind(dt, fade.as_deref_mut()) || preparing;
    let step = if preparing { player::Input::default() } else { input(&actions) };
    let n = session.cameras.len().max(1);
    if !preparing && actions.pressed(Action::ReplayNextCamera) {
        session.camera = (session.camera + 1) % n;
    }
    if !preparing && actions.pressed(Action::ReplayPrevCamera) {
        session.camera = (session.camera + n - 1) % n;
    }
    let busy = step != player::Input::default()
        || actions.pressed(Action::ReplayNextCamera)
        || actions.pressed(Action::ReplayPrevCamera);
    session.idle = if busy { 0. } else { session.idle + dt };
    let laps = std::mem::take(&mut session.laps);
    let before = session.player.time;
    session.held = preparing;
    let event = if preparing { None } else { session.player.step(step, f64::from(dt), &laps) };
    session.laps = laps;
    // Diagnostics: the capture shows one exact moment, for comparisons.
    if let Some(seconds) = crate::settings::diagnostics().replay_capture.filter(|_| crate::settings::diagnostics().replay_full) {
        let at = session.player.loop_from + seconds;
        if session.player.time >= at {
            session.player.time = at;
            session.player.mode = player::Mode::Pause;
        }
    }
    if busy && !preparing {
        let p = &session.player;
        trace!(
            "replay_input mode={:?} camera={:?} slow={} rate={:.3} before={before:.6} time={:.6} dt={dt:.6}",
            p.mode, session.cameras.get(session.camera), p.slow, p.rate(), p.time
        );
    }
    if event == Some(player::Event::Loop) {
        log_line!("drive_race_replay version=1 event=loop time={:.3}", session.player.time);
        if session.finish_fade == Some(FinishFade::Play) && let Some(fade) = fade.as_mut() {
            // Hold the final shot; only reset to the first replay sample under black.
            session.player.time = session.player.end;
            session.finish_fade = Some(FinishFade::Loop);
            fade.fade_to_black(Speed::Normal, "post_race_replay_loop");
        } else if session.rewinds && let Some(fade) = fade.as_mut() {
            session.close(fade);
        }
    }
    if event == Some(player::Event::End) {
        // No `loop` link (the terminal-damage replay): paused at END, so the
        // replay level falls to its paused floor (row 95).
        log_line!("drive_race_replay version=1 event=end time={:.3}", session.player.time);
    }
    let time = session.player.time;
    // Played forward: the crossed ticks run the tyre and whine models and
    // the crossed frames' collision one-shots play (a seek or a loop plays
    // none).
    let (from, to) = (tick_at(before), tick_at(time));
    let forward = event != Some(player::Event::Loop) && to > from;
    let advanced = if forward { (to - from).min(u64::from(MAX_ADVANCED)) as u32 } else { 0 };
    let heard = if forward && to - from <= SEEK_TICKS {
        replay.shots_between(from, to)
    } else {
        Vec::new()
    };
    let touched = match advanced {
        0 => Vec::new(),
        n => replay.touches_between(to - u64::from(n), to),
    };
    let shown = replay.state_at(time);
    let frame = replay
        .stream
        .at_or_before((time / f64::from(DELTA)).max(0.).floor() as u64);
    let deformation = frame.map(|f| replay.deformation_frames(f)).unwrap_or_default();
    let activation = shown.as_ref().and_then(|s| replay.activation_at(s.tick));
    let session = replay.session.as_mut().unwrap();
    session.shown = shown;
    if session.finish_fade == Some(FinishFade::Prepare) && let Some(fade) = fade.as_mut() {
        session.finish_fade = Some(FinishFade::Reveal);
        fade.fade_to_clear(Speed::Normal, "post_race_replay");
    }
    session.activation = activation;
    if !deformation.is_empty() {
        session.deformation = deformation;
    }
    session.advanced = advanced;
    session.sounded = if event == Some(player::Event::Loop) { 0 } else { to.abs_diff(from).min(u64::from(MAX_ADVANCED)) as u32 };
    session.heard = heard;
    session.touched = touched;
    if let Some(shown) = &session.shown {
        if session.words.is_empty() {
            let opponents = driving.opponents.iter().flat_map(|o| o.multi.cars.iter().skip(1));
            session.words = std::iter::once(&driving.runtime).chain(opponents).map(ReplayedWords::of).collect();
        }
        for (words, car) in session.words.iter_mut().zip(&shown.cars) {
            words.show(car);
        }
    }
}

/// The replay tick at `time` (simulation seconds).
pub(crate) fn tick_at(time: f64) -> u64 {
    (time / f64::from(DELTA)).max(0.).floor() as u64
}

/// The replay camera, after the live camera was framed.
pub fn frame_camera(
    mut replay: ResMut<Replay>,
    cameras: Option<Res<crate::camera::Cameras>>,
    mut camera: Single<(&mut Transform, Option<&mut Projection>), With<crate::ViewerCamera>>,
) {
    let replay = &mut *replay;
    replay.static_track_camera = None;
    // Director: its trackside camera at the replay time.
    let track = replay.session.as_ref().and_then(|s| {
        match (s.cameras.get(s.camera), &s.activation) {
            (Some(Choice::Director), Some((director::Activation::Track(c), from))) => {
                Some((*c, *from, s.player.time))
            }
            _ => None,
        }
    });
    // A Flashback transition's camera replaces the director's.
    let forced = replay.flash_camera;
    let shot = track
        .filter(|_| forced.is_none())
        .and_then(|(c, from, time)| replay.director_shot(c, from, time).map(|s| (c, s)));
    let director = replay.director.as_ref();
    let Some(session) = replay.session.as_mut() else {
        return;
    };
    let Some(shown) = &session.shown else {
        return;
    };
    let Some(car) = shown.cars.first() else {
        return;
    };
    let time = session.player.time;
    let dt = session.last_time.map_or(0., |t| (time - t).abs()) as f32;
    session.last_time = Some(time);
    let choice = session.cameras.get(session.camera).copied();
    let views = cameras.as_ref().map(|c| &c.views);
    let view = |ident: &str| views.and_then(|v| v.0.iter().position(|x| x.ident == ident));
    let activation = session.activation.as_ref().map(|(a, _)| a);
    let (eye, rotation, fov, near, static_track_camera) = match (shot, director) {
        (Some((c, (shot, fresh))), Some(d)) => {
            let camera = &d.cameras[c];
            if fresh {
                log_line!(
                    "drive_race_replay version=1 event=camera ident={} kind={:?} source_path={} target_path={} tick={} distance={:.2} fov={:.2}",
                    camera.ident,
                    camera.kind,
                    camera.path.as_ref().map_or("-".to_owned(), |p| format!("{:?}", p.mode)),
                    camera.target_path.as_ref().map_or("-".to_owned(), |p| format!("{:?}", p.mode)),
                    shown.tick,
                    shot.eye.distance(car.pose.translation()),
                    shot.fov.to_degrees()
                );
            }
            // [I] the original's director shots are trackside view objects (class 2).
            session.audio_camera = Some(grid_tools::audio_mix::Camera::DetachedMultiCar);
            let static_track_camera = (camera.kind == grid_formats::replay_cameras::Kind::Static).then_some(c);
            (shot.eye, shot.rotation, shot.fov, None, static_track_camera)
        }
        _ => {
            let current = cameras.as_ref().map(|c| c.current);
            let index = match forced {
                Some(FlashCamera::OnCar) => view("replay_driver2"),
                Some(FlashCamera::InGame) => current,
                None => None,
            }
            .or_else(|| match (choice, activation) {
                (Some(Choice::View(i)), _) => Some(i),
                (_, Some(director::Activation::Car(name))) => view(name),
                _ => None,
            })
            .or(current);
            let Some((index, views)) = index.zip(views) else {
                return;
            };
            session.audio_camera = Some(crate::camera::rig_audio_camera(&views.0[index].rig));
            let sample = crate::camera::Sample::moving(car.drawn_pose(), car.velocity, shown.tick, 0);
            // A cut to another view starts it anew.
            if session.view.replace(index) != Some(index) {
                session.history = Default::default();
            }
            let shot = crate::camera::replay_shot(&views.0[index].rig, &mut session.history, &sample, dt);
            let fov = cameras.as_ref().map_or(shot.fov, |c| c.fov.apply(views.fov_group(index), shot.fov));
            (shot.eye, shot.rotation, fov, shot.near, None)
        }
    };
    // Row 835's measurement: the car's place on the screen, in half heights.
    trace!("replay_shot time={time:.5} tick={} car={:?} eye={eye:?} view={:?} fov={fov:.5} place={:?}",
        shown.tick, car.drawn_pose().w_axis.truncate(), rotation * Vec3::NEG_Z, {
            let p = rotation.inverse() * (car.drawn_pose().w_axis.truncate() - eye);
            p.truncate() / (-p.z * (fov * 0.5).tan())
        });
    let (transform, projection) = &mut *camera;
    **transform = Transform::from_translation(eye).with_rotation(rotation);
    if let Some(Projection::Perspective(p)) = projection.as_deref_mut() {
        p.fov = fov;
        p.near = near.unwrap_or(PerspectiveProjection::default().near);
        replay.static_track_camera = static_track_camera;
    }
}

/// Where car `car` (0 the player) is drawn this frame: at the replayed pose
/// while a replay shows, else where the live race draws it
/// (`Driving::shown_pose`). Whatever is placed on a car by itself reads this
/// one: the race is paused under a replay, so its cars stand at another time.
/// Valid after [`control`], which picks the replayed time.
pub(crate) fn drawn_pose(replay: Option<&Replay>, driving: &crate::Driving, car: usize) -> Option<Mat4> {
    replay
        .and_then(|r| r.session.as_ref()?.shown.as_ref()?.cars.get(car))
        .map(|c| c.drawn_pose())
        .or_else(|| driving.shown_pose(car))
}

/// Where in the race a frame is drawn, in ticks: at the replay's time, or
/// between the last two ticks of the race.
pub(crate) fn drawn_tick(session: Option<&Session>, driving: &crate::Driving) -> f64 {
    match session {
        Some(session) => session.player.time / f64::from(DELTA),
        None => driving.shown.scene_tick(driving.segment, driving.runtime.ticks),
    }
}

/// The part of their latest tick that a frame shows of the effects that step
/// with the race. In a replay they stand at the end of the tick it is in
/// (`replay_effects`).
pub(crate) fn drawn_part(session: Option<&Session>, driving: &crate::Driving) -> f32 {
    match session {
        Some(session) => part_of_tick(session.player.time / f64::from(DELTA)),
        None => driving.shown.part(driving.segment, driving.runtime.ticks),
    }
}

pub(crate) fn part_of_tick(tick: f64) -> f32 {
    (tick + 1. - tick.ceil()) as f32
}

/// The replay's text panel.
#[derive(Component)]
pub struct Panel;

/// A root node that a replay does not hide: the scene's own picture when it is drawn smaller than the
/// window (render_scale.rs), and the touch buttons, which know themselves what a replay shows.
#[derive(Component, Default)]
pub struct StaysInReplay;

type PartQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static crate::MovingPart,
        &'static mut Transform,
        Entity,
        Option<&'static crate::Caliper>,
    ),
    (With<Mesh3d>, Without<crate::OpponentPart>, Without<crate::ViewerCamera>),
>;
type OpponentQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static crate::OpponentPart,
        &'static mut Transform,
        Option<&'static crate::OpponentDeforming>,
        &'static Mesh3d,
        &'static mut Aabb,
        Entity,
        Option<&'static crate::Caliper>,
    ),
    (Without<crate::MovingPart>, Without<crate::ViewerCamera>),
>;

/// Where a car part is drawn in the replay. A wheel follows the replayed
/// wheel (or its lost-wheel frame), a brake caliper its steering and travel
/// without the spin; other parts keep their place relative to
/// the live car (damage_parts draws them with the replayed swing angle) and
/// follow the replayed body, except the detached parts damage_parts placed
/// in the world (`world`), which stay where it put them.
#[allow(clippy::too_many_arguments)]
fn part_transform(
    replay_pose: Mat4,
    live_pose: Mat4,
    live: &Transform,
    rest: Mat4,
    (wheel, caliper): (Option<usize>, Option<&crate::Caliper>),
    lost_with_wheel: bool,
    car: &Car,
    world: bool,
) -> Option<Transform> {
    // The caliper turns with its wheel's replayed steering and travel; its
    // debris after a loss is not recorded, so it stays on the hub (row 185).
    if wheel.is_none() && let Some(&crate::Caliper(w)) = caliper {
        return Some(Transform::from_matrix(
            replay_pose * caliper_motion(&car.wheels[w], &car.geometry[w]) * rest,
        ));
    }
    if let Some(w) = wheel {
        if lost_with_wheel && let Some(lost) = car.lost[w] {
            return Some(Transform::from_matrix(lost.to_mat4() * rest));
        }
        return Some(Transform::from_matrix(
            replay_pose * wheel_motion(&car.wheels[w], &car.geometry[w]) * rest,
        ));
    }
    if world {
        return None;
    }
    let local = live_pose.inverse() * live.to_matrix();
    Some(Transform::from_matrix(replay_pose * local))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn present(
    mut commands: Commands,
    mut replay: ResMut<Replay>,
    driving: Res<crate::Driving>,
    (mut parts, mut deforming): (PartQuery, crate::PlayerDentMeshes),
    mut opponents: OpponentQuery,
    mut intact: Query<(&crate::dynamic_props::IntactProp, &mut Visibility), Without<crate::dynamic_props::PropPiece>>,
    mut pieces: Query<
        (&crate::dynamic_props::PropPiece, &mut Transform, &mut Visibility),
        (Without<crate::dynamic_props::IntactProp>, Without<crate::MovingPart>, Without<crate::OpponentPart>, Without<crate::ViewerCamera>),
    >,
    mut ui: Query<
        (Entity, &mut Visibility),
        (With<Node>, Without<ChildOf>, Without<Panel>, Without<StaysInReplay>, Without<crate::transition::Overlay>, Without<crate::dynamic_props::IntactProp>, Without<crate::dynamic_props::PropPiece>),
    >,
    mut panel: Query<(&mut Text, &mut Visibility, &mut Node), (With<Panel>, Without<crate::dynamic_props::IntactProp>, Without<crate::dynamic_props::PropPiece>)>,
    viewer: Query<Entity, With<crate::ViewerCamera>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut presentation: ResMut<crate::DeformationPresentation>,
    labels: Option<Res<crate::pause_menu::Labels>>,
    (damage, saver): (Option<Res<crate::damage_parts::DamageParts>>, Option<Res<save::Saver>>),
    touch: Option<Res<crate::touch_controls::Mobile>>,
) {
    let replay = &mut *replay;
    // A replay that ended: the live view and HUD come back.
    if let Some(hidden) = replay.ending.take() {
        for (entity, visibility) in hidden {
            if let Ok((_, mut v)) = ui.get_mut(entity) {
                *v = visibility;
            }
        }
        for (_, mut v, _) in &mut panel {
            *v = Visibility::Hidden;
        }
        // Live dents are projected again by drive_present.
        presentation.0 = None;
        presentation.1.clear();
        return;
    }
    let Some(session) = replay.session.as_mut() else {
        return;
    };
    // The HUD and menus are hidden (`osd_play_off`, `hide_pause_show_overlay`).
    for (entity, mut visibility) in &mut ui {
        if !session.hidden.iter().any(|(e, _)| *e == entity) {
            session.hidden.push((entity, *visibility));
        }
        visibility.set_if_neq(Visibility::Hidden);
    }
    if panel.is_empty()
        && let Some(camera) = viewer.iter().next()
    {
        commands.spawn((
            Panel,
            crate::text_layers::TextLayer::Results,
            Node {
                position_type: PositionType::Absolute,
                left: px(24.),
                bottom: px(24.),
                padding: UiRect::all(px(10.)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.025, 0.04, 0.065, 0.78)),
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(20.),
                ..default()
            },
            TextColor(Color::WHITE),
            UiTargetCamera(camera),
        ));
    }
    let title = labels.as_ref().map_or("INSTANT REPLAY", |l| match session.kind {
        Kind::Instant => l.get("pause_mainmenu_button_instant_replay"),
        Kind::Full => l.get("post_race_menu_replay_button_header"),
    });
    let p = &session.player;
    let state = p.status();
    let clock = |s: f64| crate::race_hud::lap_time(s.max(0.));
    let camera = match session.cameras.get(session.camera) {
        Some(Choice::Director) => "Replay Director".to_owned(),
        Some(Choice::View(i)) => format!("view {i}"),
        None => String::new(),
    };
    let mut text = format!(
        "{title}\n{} / {}   {state}   {camera}",
        clock(p.time - p.start),
        clock(p.end - p.start)
    );
    let touch = touch.filter(|t| t.shows());
    if session.idle < INTERFACE_TIMEOUT && touch.is_none() {
        text.push_str("\nF1 pause   F2/F3 seek   F4/F5 lap   F6 slow   ,/. step   F7/F8 camera   Esc exit");
        if let Some(saver) = saver.as_ref().filter(|_| session.can_mark()) {
            let fallback = crate::pause_menu::Labels::default();
            text.push_str(&saver.hint(session, driving.segment, labels.as_deref().unwrap_or(&fallback)));
        }
    }
    // Buttons have no names of keys, but what was marked and saved is told.
    if touch.is_some() && let Some(saver) = saver.filter(|_| session.can_mark()) {
        let fallback = crate::pause_menu::Labels::default();
        if let Some(status) = saver.status(session, driving.segment, labels.as_deref().unwrap_or(&fallback)) {
            text.push_str(&format!("\n{status}"));
        }
    }
    // The Flashback icon and count show while a jump-in is possible.
    if let Some(f) = replay.flashback
        && f.possible
        && session.kind == Kind::Instant
    {
        let label = labels
            .as_ref()
            .map_or("FLASHBACKS AVAILABLE:", |l| l.get("flashbacks_available"));
        let key = if touch.is_some() { "" } else { "F12 flashback   " };
        text.push_str(&format!("\n{key}{label} {}", f.remaining));
    }
    // Touch buttons have the lower corners: the text stands in the upper left
    // one then, and comes and goes with them.
    let place = touch.map(|t| t.replay_text());
    for (mut t, mut v, mut node) in &mut panel {
        if t.0 != text {
            t.0.clone_from(&text);
        }
        v.set_if_neq(if place == Some(None) { Visibility::Hidden } else { Visibility::Inherited });
        let (left, top, bottom) = match place.flatten() {
            Some((left, top)) => (percent(left), percent(top), Val::Auto),
            None if place.is_some() => (node.left, node.top, node.bottom),
            None => (px(24.), Val::Auto, px(24.)),
        };
        if (node.left, node.top, node.bottom) != (left, top, bottom) {
            (node.left, node.top, node.bottom) = (left, top, bottom);
        }
    }
    let Some(shown) = session.shown.clone() else {
        return;
    };
    // Cars: the replayed body and wheels; the live damage parts follow the
    // replayed body, from where the live car is drawn.
    let live_pose = |car: usize| driving.shown_pose(car);
    if let (Some(car), Some(live)) = (shown.cars.first(), live_pose(0)) {
        let pose = car.drawn_pose();
        for (part, mut transform, entity, caliper) in &mut parts {
            let world = damage.as_ref().is_some_and(|d| d.placed_in_world(entity));
            if let Some(t) = part_transform(pose, live, &transform, part.rest, (part.wheel, caliper), part.lost_with_wheel, car, world) {
                *transform = t;
            }
        }
    }
    for (part, mut transform, .., entity, caliper) in &mut opponents {
        let (Some(car), Some(live)) = (shown.cars.get(part.car), live_pose(part.car)) else {
            continue;
        };
        let world = damage.as_ref().is_some_and(|d| d.placed_in_world(entity));
        if let Some(t) = part_transform(car.drawn_pose(), live, &transform, part.rest, (part.wheel, caliper), part.lost_with_wheel, car, world) {
            *transform = t;
        }
    }
    // Body dents of the replayed time; drive_present keeps the live keys and
    // so does not project over them until the replay ends.
    if session.projected.as_ref() != Some(&session.deformation) {
        session.projected = Some(session.deformation.clone());
        let runtime = |car: usize| -> Option<&Runtime> {
            if car == 0 {
                return Some(&driving.runtime);
            }
            driving.opponents.as_ref()?.multi.cars.get(car)
        };
        let field = |car: usize| -> Option<grid_tools::body_deformation::Field> {
            let recorded = shown.cars.get(car)?.deformation.as_ref()?;
            let live = grid_tools::body_deformation::Field::read(&runtime(car)?.state.car.owner.vehicle).ok()?;
            live.with_current(&recorded.nodes, recorded.active).ok()
        };
        if let Some(f) = field(0) {
            for (source, handle, mut bounds, ..) in &mut deforming {
                if let Ok(mesh) = crate::body_damage::project(&source.source, source.raw_bind, &f)
                    && let Some(next) = mesh.compute_aabb()
                    && let Some(mut target) = meshes.get_mut(&handle.0)
                {
                    *target = mesh;
                    *bounds = next;
                }
            }
        }
        let fields: Vec<Option<grid_tools::body_deformation::Field>> = (0..shown.cars.len()).map(|c| if c == 0 { None } else { field(c) }).collect();
        for (part, _, deforming, handle, mut bounds, ..) in &mut opponents {
            if let (Some(crate::OpponentDeforming(source)), Some(Some(f))) = (deforming, fields.get(part.car))
                && let Ok(mesh) = crate::body_damage::project(&source.source, source.raw_bind, f)
                && let Some(next) = mesh.compute_aabb()
                && let Some(mut target) = meshes.get_mut(&handle.0)
            {
                *target = mesh;
                *bounds = next;
            }
        }
    }
    // Props: broken flags and live pieces of the replayed time.
    let catalog = match &driving.opponents {
        Some(o) => o.multi.dynamic_props(),
        None => driving.runtime.dynamic_props(),
    };
    if let (Some(props), Some(world)) = (&shown.props, catalog) {
        for (prop, mut visibility) in &mut intact {
            let broken = props.broken.get(prop.0).copied().unwrap_or(false);
            visibility.set_if_neq(if broken { Visibility::Hidden } else { Visibility::Inherited });
        }
        for (piece, mut transform, mut visibility) in &mut pieces {
            match props
                .pieces
                .iter()
                .find(|p| (usize::from(p.breakable), usize::from(p.spec)) == (piece.breakable, piece.spec))
            {
                Some(p) => {
                    let start = crate::dynamic_props::pose(
                        &world.catalog.breakables[piece.breakable].pieces[piece.spec].pose,
                    );
                    *transform = Transform::from_matrix(p.pose.to_mat4() * start.inverse() * piece.rest);
                    visibility.set_if_neq(Visibility::Inherited);
                }
                None => {
                    visibility.set_if_neq(Visibility::Hidden);
                }
            }
        }
    }
}
