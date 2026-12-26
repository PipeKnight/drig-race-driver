//! Original group mix and software distance law (docs/AUDIO_RESEARCH.md).
//!
//! `audio/GroupModeVolumes.bin` holds the mixer table read by 41FAE0: a PC
//! master, a platform modifier, ten modes and six audio cameras, each a dB
//! value for 21 groups. 427ED0 publishes, per frame and group,
//! `mode + platform + camera + master + trim`. The OpenAL backend runs with
//! `alDistanceModel(AL_NONE)` and Doppler factor 0 (A2DE87); A23B70 adds a
//! software distance term to `voice + group` and silences anything at or below
//! the noise floor.
use grid_formats::binxml;
use std::path::Path;

pub const GROUPS: usize = 21;
/// Group indices: name order of the 41F570 table (Wheels 6, Skids 7, AI 17
/// match the tyre and engine constructors 413E50/4223D0).
pub const EXHAUST: usize = 0;
pub const ENGINE: usize = 1;
pub const TURBO: usize = 2;
pub const GEARBOX: usize = 3;
pub const WHEELS: usize = 6;
pub const SKIDS: usize = 7;
pub const OTHER_MECH: usize = 9;
pub const AI: usize = 17;
pub const GROUP_NAMES: [&str; GROUPS] = [
    "Exhaust",
    "Engine",
    "Turbo",
    "Gearbox",
    "Panel Coll",
    "World Coll",
    "Wheels",
    "Skids",
    "Displacement",
    "Other Mech",
    "Race Music",
    "Crowd",
    "Ambience",
    "Global Ambience",
    "Codriver",
    "3DSpeech",
    "HUD",
    "AI",
    "Music",
    "Speech Level",
    "Sense Of Speed",
];
/// Mode indices of the 41F570 table; 9 is the platform modifier row.
pub const MODE_NAMES: [&str; 10] = [
    "Normal",
    "Talking",
    "Crashed",
    "Paused",
    "StartLine",
    "Intro",
    "EndOfRace",
    "PausedReplay",
    "Transition",
    "PlatformModifier",
];
pub const NORMAL: usize = 0;
pub const TALKING: usize = 1;
pub const CRASHED: usize = 2;
pub const PAUSED: usize = 3;
pub const START_LINE: usize = 4;
pub const INTRO: usize = 5;
pub const END_OF_RACE: usize = 6;
pub const PAUSED_REPLAY: usize = 7;
pub const TRANSITION: usize = 8;
const PLATFORM: usize = 9;

/// Audio cameras of the 41F570 table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Camera {
    Internal = 0,
    Bonnet = 1,
    Chase = 2,
    Detached = 3,
    DetachedMultiCar = 4,
    FrontEnd = 5,
}
pub const CAMERA_NAMES: [&str; 6] = [
    "Internal",
    "Bonnet",
    "Chase",
    "Detached",
    "DetachedMultiCar",
    "FrontEndCamera",
];
impl Camera {
    /// 4139F0: the view's class type (+6C, from the 817D60 base constructor:
    /// Chase 0, Mounted 1, trackside 2, Head 3) picks the audio camera.
    pub fn of_view(kind: grid_formats::vehicle_views::Kind) -> Self {
        use grid_formats::vehicle_views::Kind;
        match kind {
            Kind::Chase => Self::Chase,
            Kind::Mounted => Self::Bonnet,
            Kind::Head => Self::Internal,
        }
    }
    /// 4139F0 per frame (from 0x421AA0, while the in-race flag +0x34D5F is set): mix mode
    /// EndOfRace (+0xBF0 == 6) hears every view as DetachedMultiCar; otherwise the view's class
    /// does. A trackside view (class 2, the replay director's shots [I]) is DetachedMultiCar
    /// too. The view's +0xFC flag (Internal) is not traced.
    pub fn in_mode(self, mode: usize) -> Self {
        if mode == END_OF_RACE { Self::DetachedMultiCar } else { self }
    }
}

/// Backend noise floor and roll-off: the 43EC80 defaults (-48 dB, 0.5) that
/// A22480 copies to E9C128 and to E9C12C = 1/roll-off.
pub const NOISE_FLOOR: f32 = -48.;
const EXPONENT: f32 = 1. / 0.5;
/// A23B70 replaces a silenced voice level with -96.3 dB.
pub const SILENT: f32 = -96.3;

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub master: f32,
    /// [mode][group]; rows absent from the file stay at the loader default -48.
    pub modes: [[f32; GROUPS]; 10],
    pub attack: [f32; 10],
    /// [camera][group]; absent entries stay 0.
    pub cameras: [[f32; GROUPS]; 6],
}

fn attr<'a>(e: &binxml::Element<'a>, name: &str) -> Option<&'a str> {
    e.attributes
        .iter()
        .find(|(k, _)| *k == name)
        .map(|(_, v)| *v)
}
fn number(e: &binxml::Element, name: &str) -> Result<f32, String> {
    attr(e, name)
        .and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("GroupModeVolumes: bad `{name}` on {}", e.name))
}

impl Table {
    pub fn load(root: &Path) -> Result<Self, String> {
        let path = root.join("audio/GroupModeVolumes.bin");
        let bytes = grid_formats::game_fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&bytes)
    }
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let doc = binxml::read(bytes).map_err(|e| format!("GroupModeVolumes: {e:?}"))?;
        let e = &doc.elements;
        let children = |i: usize| {
            e[e[i].children.clone()].iter().enumerate().map({
                let start = e[i].children.start;
                move |(k, c)| (start + k, c)
            })
        };
        let named = |i: usize, name: &str| children(i).find(|(_, c)| c.name == name);
        let groups = |i: usize, row: &mut [f32; GROUPS]| -> Result<(), String> {
            for (_, g) in children(i).filter(|(_, c)| c.name == "Group") {
                let name = attr(g, "name").unwrap_or_default();
                // 41FAE0 resolves group names exactly; unknown names are ignored.
                if let Some(k) = GROUP_NAMES.iter().position(|n| *n == name) {
                    row[k] = number(g, "value")?;
                }
            }
            Ok(())
        };
        let root = e
            .iter()
            .position(|x| x.parent.is_none() && x.name == "GroupModeVolumes")
            .ok_or("GroupModeVolumes: root absent")?;
        let mut table = Table {
            master: 0.,
            modes: [[NOISE_FLOOR; GROUPS]; 10],
            attack: [0.; 10],
            cameras: [[0.; GROUPS]; 6],
        };
        let (platforms, _) = named(root, "Platforms").ok_or("Platforms absent")?;
        let (pc, _) = named(platforms, "PC").ok_or("PC platform absent")?;
        table.master = number(named(pc, "Master").ok_or("Master absent")?.1, "volume")?;
        let (modifier, _) = named(pc, "Mode").ok_or("platform Mode absent")?;
        groups(modifier, &mut table.modes[PLATFORM])?;
        let (modes, _) = named(root, "Modes").ok_or("Modes absent")?;
        for (i, m) in children(modes).filter(|(_, c)| c.name == "Mode") {
            let name = attr(m, "name").unwrap_or_default();
            let Some(k) = MODE_NAMES[..PLATFORM].iter().position(|n| *n == name) else {
                continue;
            };
            table.attack[k] = number(m, "attackTime")?;
            groups(i, &mut table.modes[k])?;
        }
        let (cameras, _) = named(root, "Cameras").ok_or("Cameras absent")?;
        for (i, c) in children(cameras).filter(|(_, c)| c.name == "Camera") {
            let name = attr(c, "name").unwrap_or_default();
            if let Some(k) = CAMERA_NAMES.iter().position(|n| *n == name) {
                groups(i, &mut table.cameras[k])?;
            }
        }
        Ok(table)
    }
    /// 427ED0 steady state: mode + platform modifier + camera + master + trim.
    pub fn group_db(&self, mode: usize, camera: Camera, group: usize, trim: f32) -> f32 {
        self.modes[mode][group]
            + self.modes[PLATFORM][group]
            + self.cameras[camera as usize][group]
            + self.master
            + trim
    }
}

/// The mix mode of 411C10 and its per-frame fade 427ED0
/// (docs/AUDIO_RESEARCH.md §13). The race flow (`system/flow.bin`
/// `StateAudioSetState`, 5791A0/579210) sets persistent modes: StartLine
/// before the pan to the car and through the start sequence, Normal with
/// `start_race` at the green light, StartLine again on a restart.
///
/// 427ED0, per frame and group: the target is
/// `mode + platform + camera + master + trim`. While the mode it left (+BF4)
/// differs from the current one (+BF0), a group not yet at its target is set
/// to `lerp(target of the old mode, target, e / (attack[new] + extra))`, e the
/// time since the change (+BF8 timer). The fade ends (+BF4 = +BF0, extra 0)
/// once at least 20 of the 21 groups equal their target. After that a group
/// still off target moves from its current level: `lerp(current, target,
/// e / 1.5)` each frame. StartLine differs from Normal only in AI (-3 dB),
/// so the fade ends on its first frame and AI follows that second law, both
/// into StartLine and back to Normal.
///
/// The state holds each group's mode term only (published level minus
/// platform, camera, master and trim), which evolves the same while those
/// stay constant [I]. The original steps once per game frame; here the step
/// is a fixed 60 Hz so the fade does not depend on the frame rate [I].
///
/// A mode set with a duration (Crashed, 0.2 s from 4535A0) is transient: the
/// mode it interrupts is remembered (+C24) and 427ED0 sets it again once the
/// timer passes the hold (+C18), the duration minus that mode's attack.
#[derive(Clone, Debug, PartialEq)]
pub struct ModeMix {
    mode: usize,
    from: usize,
    extra: f32,
    elapsed: f32,
    pending: f32,
    levels: Option<[f32; GROUPS]>,
    /// +C21: the current mode was set without a duration.
    persistent: bool,
    /// +C24: the mode a transient one returns to [I: Normal at start].
    back: usize,
    /// +C18: how long a transient mode holds.
    hold: f32,
    /// +C28: the mode is tied to a playing voice (0x411D40) instead of a duration.
    tied: bool,
}
impl Default for ModeMix {
    fn default() -> Self {
        Self {
            mode: NORMAL,
            from: NORMAL,
            extra: 0.,
            elapsed: 0.,
            pending: 0.,
            levels: None,
            persistent: true,
            back: NORMAL,
            hold: 0.,
            tied: false,
        }
    }
}
/// 4535A0's Crashed duration (CB0830).
pub const CRASH_SECONDS: f32 = 0.2;
/// 427ED0's step once the mode fade has ended (CB0BC4).
const SETTLE: f32 = 1.5;
/// Fixed step of the fade [I: the original runs it per frame].
pub const MODE_STEP: f32 = 1. / 60.;
impl ModeMix {
    pub fn mode(&self) -> usize {
        self.mode
    }
    /// 411C10 with a zero duration (a persistent mode).
    pub fn set(&mut self, mode: usize) {
        self.change(mode, 0., 0.);
    }
    /// 411C10 with `seconds` > 0 (a transient mode, Crashed from 4535A0).
    /// Refused while paused, in a pause replay or a transition, or when the
    /// mode is already current; returns whether it was set.
    pub fn set_for(&mut self, table: &Table, mode: usize, seconds: f32) -> bool {
        if matches!(self.mode, PAUSED | PAUSED_REPLAY | TRANSITION) {
            return false;
        }
        let attack = table.attack.get(self.back).copied().unwrap_or(0.);
        self.change(mode, seconds, attack)
    }
    /// 0x411D40: a transient `mode` that lasts while a voice plays (Talking for a speech line).
    /// Refused while paused, in a pause replay or a transition, or when the mode is already
    /// current. The mode it interrupts is remembered as for a timed one; [`ModeMix::release`]
    /// returns to it when the voice stops.
    pub fn set_tied(&mut self, mode: usize) -> bool {
        if matches!(self.mode, PAUSED | PAUSED_REPLAY | TRANSITION) || mode == self.mode || mode >= PLATFORM {
            return false;
        }
        // +C18 = 0 and +C21 = 0 (a voice pointer was given).
        self.change(mode, 0., 0.);
        self.persistent = false;
        self.tied = true;
        true
    }
    /// 427ED0's voice check: once the tied voice has stopped, the remembered mode is set
    /// again. Returns whether it was.
    pub fn release(&mut self) -> bool {
        if self.persistent || !self.tied {
            return false;
        }
        self.set(self.back);
        true
    }
    /// The common part of 411C10. The extra fade time of CB092C (2.5 s,
    /// Transition to Paused) and CB0BC4 (1.5 s, EndOfRace to StartLine)
    /// depends on the mode the previous fade left.
    fn change(&mut self, mode: usize, seconds: f32, attack: f32) -> bool {
        if mode == self.mode || mode >= PLATFORM {
            return false;
        }
        if self.from == TRANSITION && mode == PAUSED {
            self.extra = 2.5;
        } else if self.from == END_OF_RACE && mode == START_LINE {
            self.extra = SETTLE;
        }
        self.hold = if seconds > attack { seconds - attack } else { seconds };
        if self.persistent && !matches!(self.mode, PAUSED | END_OF_RACE | PAUSED_REPLAY | TRANSITION) {
            self.back = self.mode;
        }
        self.persistent = seconds == 0.;
        // A mode set with a duration or none drops the voice tie (+C28 = the new caller's
        // argument) [I: 411C10 writes +C28 = 0].
        self.tied = false;
        self.from = self.mode;
        self.mode = mode;
        self.elapsed = 0.;
        true
    }
    /// Advance the fade by `seconds`.
    pub fn advance(&mut self, table: &Table, seconds: f32) {
        if !seconds.is_finite() || seconds <= 0. {
            return;
        }
        self.pending = (self.pending + seconds).min(1.);
        while self.pending >= MODE_STEP {
            self.pending -= MODE_STEP;
            self.elapsed += MODE_STEP;
            self.frame(table);
        }
    }
    /// One 427ED0 frame on the mode terms.
    fn frame(&mut self, table: &Table) {
        // A transient mode past its hold sets the remembered mode again; the
        // groups keep their levels this frame.
        if !self.persistent && !self.tied && self.elapsed > self.hold {
            self.set(self.back);
            return;
        }
        let mut levels = self.levels.unwrap_or(table.modes[self.from]);
        let mut settled = 0;
        for (g, level) in levels.iter_mut().enumerate() {
            let target = table.modes[self.mode][g];
            if *level == target {
                settled += 1;
                continue;
            }
            let (from, time) = if self.from != self.mode {
                (table.modes[self.from][g], table.attack[self.mode] + self.extra)
            } else {
                (*level, SETTLE)
            };
            let t = self.elapsed / time;
            *level = if t >= 1. || t.is_nan() {
                target
            } else if t <= 0. {
                from
            } else {
                from + (target - from) * t
            };
        }
        if settled >= GROUPS - 1 {
            self.from = self.mode;
            self.extra = 0.;
        }
        self.levels = Some(levels);
    }
    /// The group level of 427ED0 with the current mode term.
    pub fn group_db(&self, table: &Table, camera: Camera, group: usize, trim: f32) -> f32 {
        let mode = self.levels.map_or(table.modes[self.from][group], |l| l[group]);
        table.group_db(NORMAL, camera, group, trim) - table.modes[NORMAL][group] + mode
    }
}

/// 4124A0: a volume slider in [0, 1] as a group trim in dB.
pub fn slider_db(v: f32) -> f32 {
    if v <= 0. {
        NOISE_FLOOR
    } else if v >= 1. {
        0.
    } else if v < 0.1 {
        NOISE_FLOOR
    } else {
        -((1. - v) * 24.)
    }
}

/// Which slider (411DE0 kind) trims a group: 0 Effects, 2 Speech, 3 Music.
pub fn slider_of(group: usize) -> u32 {
    match group {
        14 | 15 | 19 => 2,
        10 | 18 => 3,
        _ => 0,
    }
}

/// A23B70 distance term in dB for an emitter with the variety preset's
/// min/max distance; `None` beyond the maximum (silenced).
pub fn distance_db(distance: f32, min: f32, max: f32) -> Option<f32> {
    if distance >= max {
        return None;
    }
    if distance <= min {
        return Some(0.);
    }
    Some(NOISE_FLOOR / (max - min).powf(EXPONENT) * (distance - min).powf(EXPONENT))
}

/// A23B70 final level: voice + group + distance, silenced at or below the
/// floor. Returns the linear gain OpenAL receives (10^(dB/20), A2C990).
pub fn backend_gain(voice_db: f32, group_db: f32, distance_db: Option<f32>) -> f32 {
    let Some(distance) = distance_db else {
        return 0.;
    };
    let db = voice_db + group_db + distance;
    if db <= NOISE_FLOOR || !db.is_finite() {
        0.
    } else {
        10f32.powf(db / 20.)
    }
}

/// Stereo gains of a 3D voice from its position in listener space (x right,
/// y up, z forward): the game hands OpenAL listener-space positions (A23DC0)
/// and leaves the panning to the device. "Generic Software"'s pan law is
/// implementation-defined, so this is an equal-power law on the horizontal
/// azimuth, p = sin(azimuth), front and back alike [I]. Scaled by √2 so a
/// centred voice keeps unit gain in both channels, as the mono sources had.
pub fn pan_gains(listener: [f32; 3]) -> [f32; 2] {
    let horizontal = listener[0].hypot(listener[2]);
    let p = if horizontal > 1e-3 && horizontal.is_finite() {
        (listener[0] / horizontal).clamp(-1., 1.)
    } else {
        0.
    };
    [(1. - p).sqrt(), (1. + p).sqrt()]
}

/// Speed of sound of the Doppler term (stored by A22480 beside the floor and rolloff).
pub const SPEED_OF_SOUND: f32 = 343.;
/// The camera listener's velocity is its displacement over the frame, kept only below this
/// (0x43F570); a larger jump (a camera cut) counts as standing still [I: 0].
pub const LISTENER_JUMP: f32 = 8.;

/// The game's own Doppler factor (CMStream_Update a2cc1d–a2cd14; OpenAL's factor is 0):
/// `position` is the voice relative to its listener and `velocity` the voice's velocity minus
/// the listener's, times the voice's Doppler property (0xA233D0). v > 0 recedes:
/// v = position·velocity / (|position| + 0.01), f = c / (c + v), and 0 at or below −c.
pub fn doppler(position: [f32; 3], velocity: [f32; 3]) -> f32 {
    let distance = (position[0] * position[0] + position[1] * position[1] + position[2] * position[2]).sqrt();
    let v = (position[0] * velocity[0] + position[1] * velocity[1] + position[2] * velocity[2]) / (distance + 0.01);
    if v > -SPEED_OF_SOUND { SPEED_OF_SOUND / (SPEED_OF_SOUND + v) } else { 0. }
}
/// AL_PITCH of a 3D voice: its rate ratio times the Doppler factor, clamped to [0.5, 2].
pub fn doppler_pitch(pitch: f32, doppler: f32) -> f32 {
    (pitch * doppler).clamp(0.5, 2.)
}

/// 41DE10 distance scale of the engine Treble: the high frequencies are gone at 50 m.
pub const TREBLE_PER_METRE: f32 = 0.02;

/// 41DE10 Treble (car +0xA6A4, dB) that 42DE60 publishes to all twelve engine voices of an
/// AI car, `distance` the car (+0xA420) to the listener: lin2db((1 - min(0.02 d, 1))^8) - 3.
/// The Detached camera gives 0. In DetachedMultiCar 41DE10 measures from car +0xA460
/// instead of the listener, a point not established, so this gives 0 there [I]. The human
/// player's car gets 0 in every driving view (41DE10 returns before the distance term).
pub fn ai_engine_treble_db(camera: Camera, distance: f32) -> f32 {
    if matches!(camera, Camera::Detached | Camera::DetachedMultiCar) || !distance.is_finite() {
        return 0.;
    }
    let near = 1. - (distance * TREBLE_PER_METRE).clamp(0., 1.);
    crate::tyre_audio::lin2db(near.powi(8)) - 3.
}

/// AL_LOWPASS_GAINHF of a voice's Treble: A25D90 limits Treble to 0 dB, A27780 sets
/// 10^(Treble·0.5·0.05), then √ with the sqrt switch on (both paths give 10^(Treble/40)).
/// A per-voice filter preset offset (0xEBEE28, by the voice's filter bit) is not added: the
/// engine voices' filter bits are not established.
pub fn treble_gain_hf(treble_db: f32) -> f32 {
    10f32.powf(treble_db.min(0.) / 40.)
}

/// The EFX low-pass reference frequency: AL_LOWPASS_GAINHF is the gain at 5 kHz.
pub const LOWPASS_REFERENCE_HZ: f32 = 5000.;

/// Below this magnitude (−200 dBFS, far under the 24-bit floor) a sample or a filter state is
/// silence. Recursive filters clear their state under it, so a decaying tail ends at exact 0
/// instead of settling in subnormal floats: a one-pole with a pole above 0.5 keeps the smallest
/// subnormal forever, and every operation on a subnormal costs an x86 core about a hundred
/// cycles. Owner listen test 3 (row 177): once a pack had passed, the filtered tails of every
/// voice held all 24 headphone speakers busy and the device callback ran late (stutter, hiss).
pub const SILENCE: f32 = 1e-10;
/// `v`, or 0 when it is silence ([`SILENCE`]) or NaN.
#[inline]
pub fn flush(v: f32) -> f32 {
    if v.abs() > SILENCE { v } else { 0. }
}

/// The EFX low-pass (AL_FILTER_LOWPASS, gain 1) at a given AL_LOWPASS_GAINHF: the one-pole
/// low-pass y = (1 − a)·x + a·y₋₁ whose gain at 5 kHz is GAINHF. Measured on the original's
/// "Generic Software" device (docs/AUDIO_RESEARCH.md §44): this form with no free parameter
/// fits its response from 100 Hz to 16 kHz within 0.11 dB RMS (0.5 dB at most), at 13
/// GAINHF values from 1 to 0.05 [O response, I form]. Like the original it cuts below 5 kHz
/// as well (−12 dB at 1 kHz for GAINHF 0.05). GAINHF 1 is an exact pass-through.
#[derive(Clone, Copy, Debug)]
pub struct Lowpass {
    gain_hf: f32,
    a: f32,
    y: f32,
}
impl Default for Lowpass {
    fn default() -> Self {
        Self { gain_hf: 1., a: 0., y: 0. }
    }
}
impl Lowpass {
    /// Sets AL_LOWPASS_GAINHF (clamped to [0.001, 1]) at sample rate `rate`; the history
    /// carries over, as a filter update on a playing source does.
    pub fn set(&mut self, gain_hf: f32, rate: f32) {
        let gain_hf = if gain_hf.is_finite() { gain_hf.clamp(0.001, 1.) } else { 1. };
        if gain_hf == self.gain_hf {
            return;
        }
        self.gain_hf = gain_hf;
        self.a = lowpass_pole(gain_hf, rate);
    }
    pub fn gain_hf(&self) -> f32 {
        self.gain_hf
    }
    /// One sample. At GAINHF 1 the pole is 0, so the output is the input exactly. The kept
    /// state ends at exact 0 once it falls under [`SILENCE`].
    pub fn process(&mut self, x: f32) -> f32 {
        let y = (1. - self.a) * x + self.a * self.y;
        self.y = flush(y);
        y
    }
}

/// The pole a of the one-pole low-pass whose magnitude at [`LOWPASS_REFERENCE_HZ`] is
/// `gain_hf`: solving |(1 − a)/(1 − a·e^(−jω))|² = g² for the root in [0, 1) gives
/// a = ((1 − g²c) − √((1 − g²c)² − (1 − g²)²)) / (1 − g²) with c = cos ω; 0 at g = 1.
pub fn lowpass_pole(gain_hf: f32, rate: f32) -> f32 {
    let g2 = (gain_hf as f64).clamp(0., 1.).powi(2);
    if g2 >= 1. {
        return 0.;
    }
    let c = (std::f64::consts::TAU * (LOWPASS_REFERENCE_HZ as f64 / rate as f64).min(0.49)).cos();
    let p = 1. - g2 * c;
    ((p - (p * p - (1. - g2).powi(2)).max(0.).sqrt()) / (1. - g2)) as f32
}

/// The two filter groups of 0x4283C0 (docs/AUDIO_RESEARCH.md §39, §49): MainFilter carries
/// Exhaust, Engine, Turbo, Gearbox, Crowd, Ambience and AI; InCarFilter the panel and world
/// collisions, wheels, skids, displacement and other mechanical sounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterGroup {
    Main = 0,
    InCar = 1,
}
impl FilterGroup {
    /// The filter group of a mix group: Panel Coll, World Coll, Wheels, Skids,
    /// Displacement and Other Mech are InCar's, the rest Main's.
    pub fn of(group: usize) -> Self {
        if matches!(group, 4..=9) { Self::InCar } else { Self::Main }
    }
}

/// 0x410600: the cockpit muffling's factor per smashed window, in `loose_parts::WINDOWS`
/// order (rear, rear left, rear right, front, front left, front right) [O]. The factors of
/// all smashed windows multiply (car +0x5B88), so a broken window lets more treble in.
pub const WINDOW_TREBLE_FACTORS: [f32; 6] = [0.6, 0.7, 0.7, 0.5, 0.7, 0.7];

/// The player's car's window factor (+0x5B88) for its smashed windows.
pub fn window_factor(smashed: [bool; 6]) -> f32 {
    smashed.iter().zip(WINDOW_TREBLE_FACTORS).filter(|(s, _)| **s).map(|(_, f)| f).product()
}

/// 0x43E200's camera filter, run once per frame: the Treble (dB) of the two filter groups.
/// - Internal (cockpit) camera: MainFilter gets the InCar preset's Treble (−13 dB) times the
///   window factor, InCarFilter half of that: the engine is muffled by the cabin, the car's
///   own wheels and knocks less [O].
/// - Any other camera: both get a quarter of the zone preset's Treble (0 in most zones, −3.6
///   dB in a Tunnel); without a zone preset the last values stay [O]. (A manager mode +0x8C
///   == 2 that zeroes both is not identified and not ported.)
/// - Each frame the applied values move half way to these targets (+0xA8, +0xAC) [O].
///
/// [`Self::gain_hf`] gives each group's AL_LOWPASS_GAINHF through [`treble_gain_hf`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CameraFilter {
    target: [f32; 2],
    applied: [f32; 2],
}
impl CameraFilter {
    pub fn update(&mut self, internal: bool, in_car_treble_db: f32, window: f32, zone_treble_db: Option<f32>) {
        if internal {
            let main = in_car_treble_db * window;
            self.target = [main, main * 0.5];
        } else if let Some(zone) = zone_treble_db {
            self.target = [zone * 0.25; 2];
        }
        for (applied, target) in self.applied.iter_mut().zip(self.target) {
            *applied += (target - *applied) * 0.5;
        }
    }
    pub fn treble_db(&self, group: FilterGroup) -> f32 {
        self.applied[group as usize]
    }
    pub fn gain_hf(&self, group: FilterGroup) -> f32 {
        treble_gain_hf(self.treble_db(group))
    }
}

/// Corner of [`DcBlock`]: below the lowest engine firing rate the port plays (an idling
/// four-cylinder fires at about 25 Hz), so it costs 0.6 dB there and nothing above 60 Hz.
pub const DC_BLOCK_HZ: f32 = 10.;

/// One-pole DC blocker y = x − x₋₁ + R·y₋₁, R = 1 − 2π·fc/rate. The original's output has
/// no DC (50 ms means under 0.05 at unity, docs/AUDIO_RESEARCH.md §49) [O]; the port's
/// engine layers can carry a one-sided swell lasting about a second while the throttle
/// moves, which a listener hears as a low rumble and which eats the headroom (§49). The
/// blocker removes it without touching the audible band [I]. A fresh blocker fed silence
/// stays at exactly 0.
#[derive(Clone, Copy, Debug, Default)]
pub struct DcBlock {
    x: f32,
    y: f32,
}
impl DcBlock {
    /// R for a corner `hz` at sample rate `rate`.
    pub fn pole(hz: f32, rate: f32) -> f32 {
        (1. - std::f32::consts::TAU * hz / rate.max(1.)).clamp(0., 1.)
    }
    pub fn process(&mut self, x: f32, r: f32) -> f32 {
        let y = x - self.x + r * self.y;
        self.x = x;
        self.y = if y.is_finite() && y.abs() > 1e-7 { y } else { 0. };
        self.y
    }
}

/// Ceiling of [`Limiter`], dB true peak: the usual delivery limit (-1 dBTP, docs/AUDIO_RESEARCH.md
/// §49); 0.891 linear.
pub const LIMIT_CEILING_DBTP: f32 = -1.;
/// Look-ahead of [`Limiter`], seconds: the gain is down before a peak arrives.
pub const LIMIT_LOOKAHEAD_S: f32 = 0.0015;
/// Release time constant of [`Limiter`], seconds.
pub const LIMIT_RELEASE_S: f32 = 0.1;
/// Channels [`Limiter`] takes (7.1).
pub const LIMIT_CHANNELS: usize = 8;

/// The output stage's linked look-ahead true-peak limiter, the last stage of every layout
/// (stereo, multichannel and the headphone mode). The original plays a full race without a
/// sample over full scale (§49) [O]; the port sums its voices without a master gain, so this
/// keeps loud moments under the ceiling instead of clipping [I]. It does nothing while the
/// peaks stay under the ceiling.
///
/// Each frame's need is `ceiling / peak`, the peak taken over the channels and the
/// Catmull-Rom interpolation at 1/4, 1/2 and 3/4 between samples (a 4x true-peak estimate [I]).
/// The gain is the moving average, over the look-ahead L, of the need's minimum over the
/// last L frames (released at [`LIMIT_RELEASE_S`]); the frames leave L frames late, so every
/// value of that average is at most the need of the frame it scales: no sample passes the
/// ceiling, and the gain moves smoothly (no step, no click).
#[derive(Clone, Debug)]
pub struct Limiter {
    channels: usize,
    ceiling: f32,
    len: usize,
    /// The last three input frames (oldest first), for the interpolation.
    past: [[f32; LIMIT_CHANNELS]; 3],
    /// The delay ring of frames, with their needs and held needs, `len` long.
    delay: Vec<[f32; LIMIT_CHANNELS]>,
    need: Vec<f32>,
    hold: Vec<f32>,
    sum: f64,
    at: usize,
    held: f32,
    release: f32,
    least: f32,
}
impl Limiter {
    pub fn new(rate: f32, channels: usize) -> Self {
        let rate = rate.max(1.);
        let len = ((LIMIT_LOOKAHEAD_S * rate).round() as usize).max(2);
        Self {
            channels: channels.clamp(1, LIMIT_CHANNELS),
            ceiling: 10f32.powf(LIMIT_CEILING_DBTP / 20.),
            len,
            past: [[0.; LIMIT_CHANNELS]; 3],
            delay: vec![[0.; LIMIT_CHANNELS]; len],
            need: vec![1.; len],
            hold: vec![1.; len],
            sum: len as f64,
            at: 0,
            held: 1.,
            release: (-1. / (LIMIT_RELEASE_S * rate)).exp(),
            least: 1.,
        }
    }
    /// Frames between a frame going in and coming out.
    pub fn latency(&self) -> usize {
        self.len + 1
    }
    /// The linear ceiling.
    pub fn ceiling(&self) -> f32 {
        self.ceiling
    }
    /// The smallest gain applied since the last call (1: no reduction).
    pub fn take_least_gain(&mut self) -> f32 {
        std::mem::replace(&mut self.least, 1.)
    }
    /// Limits one frame in place (its first `channels` values); it comes back
    /// [`Limiter::latency`] frames later.
    pub fn process(&mut self, frame: &mut [f32]) {
        let n = self.channels.min(frame.len());
        let [p0, p1, p2] = self.past;
        let mut x = [0.; LIMIT_CHANNELS];
        for (c, v) in frame.iter().take(n).enumerate() {
            x[c] = if v.is_finite() { *v } else { 0. };
        }
        // The segment p1..p2 (with p0 and x around it) belongs to frame p2.
        let mut peak = 0f32;
        for (((&a, &b), &d), &e) in p0.iter().zip(&p1).zip(&p2).zip(&x).take(n) {
            peak = peak.max(b.abs()).max(d.abs());
            for t in [0.25, 0.5, 0.75] {
                peak = peak.max(catmull_rom([a, b, d, e], t).abs());
            }
        }
        self.past = [p1, p2, x];
        let need = if peak > self.ceiling { self.ceiling / peak } else { 1. };
        // The frame p2 enters the delay ring; the oldest leaves.
        let out = std::mem::replace(&mut self.delay[self.at], p2);
        // The average of the last `len` holds: each of them covers `out`'s need.
        let gain = ((self.sum / self.len as f64) as f32).min(1.);
        self.need[self.at] = need;
        let least = self.need.iter().copied().fold(1f32, f32::min);
        self.held = if least < self.held { least } else { least - (least - self.held) * self.release };
        self.sum += f64::from(self.held) - f64::from(self.hold[self.at]);
        self.hold[self.at] = self.held;
        self.at = (self.at + 1) % self.len;
        if self.at == 0 {
            self.sum = self.hold.iter().map(|&h| f64::from(h)).sum();
        }
        self.least = self.least.min(gain);
        for (c, v) in frame.iter_mut().take(n).enumerate() {
            *v = (out[c] * gain).clamp(-self.ceiling, self.ceiling);
        }
    }
}

/// The Catmull-Rom spline through `p` at `t` between `p[1]` and `p[2]`.
pub fn catmull_rom(p: [f32; 4], t: f32) -> f32 {
    let [a, b, d, e] = p;
    0.5 * (2. * b + (-a + d) * t + (2. * a - 5. * b + 4. * d - e) * t * t + (-a + 3. * b - 3. * d + e) * t * t * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_engine_treble_follows_41de10_and_a27780() {
        // At the car: lin2db(1) - 3 = -3 dB; GAINHF 10^(-3/40).
        assert_eq!(ai_engine_treble_db(Camera::Chase, 0.), -3.);
        assert!((treble_gain_hf(-3.) - 0.841_395).abs() < 1e-5);
        // 25 m: (1/2)^8 = 1/256 -> -48.16, floored at -48 by lin2db, then -3.
        assert_eq!(ai_engine_treble_db(Camera::Internal, 25.), -51.);
        assert_eq!(ai_engine_treble_db(Camera::Bonnet, 80.), -51.);
        // 10 m: 0.8^8.
        let t = ai_engine_treble_db(Camera::Chase, 10.);
        assert!((t - (20. * 0.8f32.powi(8).log10() - 3.)).abs() < 1e-4, "{t}");
        // Detached cameras publish no Treble here; positive Treble is limited to 0 dB.
        assert_eq!(ai_engine_treble_db(Camera::Detached, 10.), 0.);
        assert_eq!(ai_engine_treble_db(Camera::DetachedMultiCar, 10.), 0.);
        // 4139F0: EndOfRace hears every view as DetachedMultiCar; other modes keep the view's.
        assert_eq!(Camera::Internal.in_mode(END_OF_RACE), Camera::DetachedMultiCar);
        assert_eq!(Camera::Chase.in_mode(NORMAL), Camera::Chase);
        assert_eq!(Camera::Bonnet.in_mode(PAUSED_REPLAY), Camera::Bonnet);
        assert_eq!(treble_gain_hf(3.), 1.);
    }

    #[test]
    fn lowpass_matches_the_measured_generic_software_filter() {
        let rate = 48_000.;
        // Steady-state gain (dB) of a sine through the filter.
        let gain = |gain_hf: f32, hz: f32| {
            let mut f = Lowpass::default();
            f.set(gain_hf, rate);
            let (mut peak, n) = (0f32, 48_000);
            for i in 0..n {
                let y = f.process((std::f32::consts::TAU * hz * i as f32 / rate).sin());
                if i > n / 2 {
                    peak = peak.max(y.abs());
                }
            }
            20. * peak.log10()
        };
        // The original at 44.1 kHz (docs/AUDIO_RESEARCH.md §44), dB at 1, 5, 10 and 15 kHz;
        // the 48 kHz port stays within 0.5 dB (the higher rate is up to 0.3 dB lower at the
        // top).
        for (gain_hf, measured) in [
            (0.841, [-0.11, -1.52, -3.89, -5.54]),
            (0.345, [-1.22, -9.27, -14.30, -16.76]),
            (0.1, [-7.15, -20.01, -25.40, -27.92]),
            (0.053, [-12.01, -25.54, -30.90, -33.45]),
        ] {
            for (hz, want) in [1000., 5000., 10_000., 15_000.].into_iter().zip(measured) {
                let got = gain(gain_hf, hz);
                assert!((got - want).abs() < 0.5, "GAINHF {gain_hf} at {hz} Hz: {got} vs {want}");
            }
        }
        assert!(gain(0.1, 50.).abs() < 0.05);
        // GAINHF 1 changes no sample, before and after a filtered stretch.
        let mut f = Lowpass::default();
        let xs: Vec<f32> = (0..200).map(|i| (i as f32 * 0.37).sin()).collect();
        assert!(xs.iter().all(|&x| f.process(x) == x));
        f.set(0.2, rate);
        xs.iter().for_each(|&x| {
            f.process(x);
        });
        f.set(1., rate);
        let tail: Vec<f32> = xs.iter().map(|&x| f.process(x)).collect();
        assert!(tail.iter().zip(&xs).all(|(y, x)| y == x));
    }

    #[test]
    fn a_filtered_tail_ends_at_exact_silence() {
        // Owner listen test 3 (row 177): a pole above 0.5 used to keep the smallest subnormal.
        for gain_hf in [0.05, 0.22, 0.6] {
            let mut f = Lowpass::default();
            f.set(gain_hf, 48_000.);
            f.process(1.);
            let tail = (0..48_000).map(|_| f.process(0.)).last().unwrap();
            assert_eq!(tail, 0., "GAINHF {gain_hf}");
        }
        assert_eq!(flush(SILENCE / 2.), 0.);
        assert_eq!(flush(f32::NAN), 0.);
        assert_eq!(flush(-1e-3), -1e-3);
    }

    #[test]
    fn doppler_follows_cmstream_update() {
        // At rest, and moving across the line of sight: no shift.
        assert_eq!(doppler([0., 0., 50.], [0.; 3]), 1.);
        assert_eq!(doppler([0., 0., 50.], [30., 0., 0.]), 1.);
        // Approaching at 34.3 m/s: v = −34.3·50/50.01, f ≈ 343/308.7.
        let f = doppler([0., 0., 50.], [0., 0., -34.3]);
        assert!((f - 343. / (343. - 34.3 * 50. / 50.01)).abs() < 1e-5, "{f}");
        // Receding lowers the pitch.
        assert!(doppler([0., 0., 50.], [0., 0., 34.3]) < 1.);
        // At or beyond the speed of sound towards the listener: 0, so the pitch clamps to 0.5.
        assert_eq!(doppler([0., 0., 50.], [0., 0., -400.]), 0.);
        assert_eq!(doppler_pitch(1., 0.), 0.5);
        assert_eq!(doppler_pitch(1.5, 1.5), 2.);
    }

    #[test]
    fn pan_is_equal_power_on_the_azimuth() {
        assert_eq!(pan_gains([0., 0., 5.]), [1., 1.]);
        assert_eq!(pan_gains([0., 0., -5.]), [1., 1.]);
        assert_eq!(pan_gains([0., 3., 0.]), [1., 1.]);
        let right = pan_gains([4., 0., 0.]);
        assert_eq!(right, [0., 2f32.sqrt()]);
        assert_eq!(pan_gains([-4., 1., 0.]), [2f32.sqrt(), 0.]);
        let half = pan_gains([1., 0., 3f32.sqrt()]);
        // 30 degrees right: p = 0.5; the power sums to 2 like the centre.
        assert!((half[0] * half[0] + half[1] * half[1] - 2.).abs() < 1e-6);
        assert!((half[1] * half[1] - 1.5).abs() < 1e-6);
    }

    #[test]
    fn slider_distance_and_floor() {
        assert_eq!(slider_db(1.), 0.);
        assert_eq!(slider_db(0.5), -12.);
        assert_eq!(slider_db(0.05), NOISE_FLOOR);
        assert_eq!(slider_db(0.), NOISE_FLOOR);
        assert_eq!(distance_db(5., 10., 175.), Some(0.));
        assert_eq!(distance_db(175., 10., 175.), None);
        let half = distance_db(92.5, 10., 175.).unwrap();
        assert!((half + 12.).abs() < 1e-4, "{half}");
        assert_eq!(backend_gain(-40., -9., Some(0.)), 0.);
        assert!((backend_gain(-6., 0., Some(0.)) - 0.501_187).abs() < 1e-5);
        assert_eq!(backend_gain(0., 0., None), 0.);
        assert_eq!((slider_of(18), slider_of(19), slider_of(6)), (3, 2, 0));
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn purchased_table_reproduces_the_chase_engine_offsets() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let t = Table::load(Path::new(&root)).unwrap();
        assert_eq!(t.master, -3.);
        assert_eq!(t.attack[NORMAL], 0.15);
        // F275 observed Chase bus offsets -14 engine / -7 exhaust.
        assert_eq!(t.group_db(NORMAL, Camera::Chase, ENGINE, 0.), -14.);
        assert_eq!(t.group_db(NORMAL, Camera::Chase, EXHAUST, 0.), -7.);
        assert_eq!(t.group_db(NORMAL, Camera::Chase, WHEELS, 0.), -9.);
        assert_eq!(t.group_db(NORMAL, Camera::Chase, SKIDS, 0.), -8.);
        assert_eq!(t.group_db(NORMAL, Camera::Chase, AI, 0.), -9.);
        assert_eq!(t.group_db(NORMAL, Camera::Bonnet, ENGINE, 0.), -8.);
        assert_eq!(t.group_db(NORMAL, Camera::Internal, EXHAUST, 0.), -10.);
        assert_eq!(t.modes[3][ENGINE], -48.);
        assert_eq!(t.modes[4][AI], -3.);
        // StartLine differs from Normal in AI only; its attack is 1.5 s.
        let differ: Vec<usize> = (0..GROUPS).filter(|&g| t.modes[START_LINE][g] != t.modes[NORMAL][g]).collect();
        assert_eq!(differ, [AI]);
        assert_eq!(t.attack[START_LINE], 1.5);
    }

    #[test]
    fn start_line_lowers_ai_with_the_427ed0_fade() {
        let mut t = Table {
            master: -3.,
            modes: [[0.; GROUPS]; 10],
            attack: [0.15, 0., 0.2, 0., 1.5, 0., 0., 0., 0., 0.],
            cameras: [[0.; GROUPS]; 6],
        };
        t.modes[START_LINE][AI] = -3.;
        let mut mix = ModeMix::default();
        let ai = |m: &ModeMix| m.group_db(&t, Camera::Chase, AI, 0.);
        assert_eq!(ai(&mix), -3.);
        mix.set(START_LINE);
        // Before the first frame the old level holds.
        assert_eq!(ai(&mix), -3.);
        mix.advance(&t, MODE_STEP);
        // First frame: lerp from Normal over attack 1.5 s; 20 groups are
        // already at target, so the fade ends and the settle law takes over.
        let first = ai(&mix);
        assert!((first - (-3. - 3. * MODE_STEP / 1.5)).abs() < 1e-5, "{first}");
        assert_eq!(mix.from, START_LINE);
        // The settle law converges well before 1.5 s, and reaches it by then.
        mix.advance(&t, 0.5);
        let half = ai(&mix);
        assert!(half < -5.9 && half > -6., "{half}");
        mix.advance(&t, 1.);
        assert_eq!(ai(&mix), -6.);
        // Engine untouched.
        assert_eq!(mix.group_db(&t, Camera::Chase, ENGINE, 0.), -3.);
        // Back to Normal at the start: the same law from -6 to -3.
        mix.set(NORMAL);
        mix.advance(&t, 2.);
        assert_eq!(ai(&mix), -3.);
        // Setting the current mode again does not restart anything.
        let before = mix.clone();
        mix.set(NORMAL);
        assert_eq!(mix, before);
    }

    #[test]
    fn talking_lasts_while_the_voice_plays() {
        let t = Table {
            master: 0.,
            modes: [[0.; GROUPS]; 10],
            attack: [0.15, 0.2, 0.01, 0.5, 1.5, 0.5, 1., 1., 1., 0.],
            cameras: [[0.; GROUPS]; 6],
        };
        let mut mix = ModeMix::default();
        mix.set(START_LINE);
        assert!(mix.set_tied(TALKING));
        // No duration: it holds however long the line plays.
        mix.advance(&t, 10.);
        assert_eq!(mix.mode(), TALKING);
        assert!(!mix.set_tied(TALKING));
        assert!(mix.release());
        assert_eq!(mix.mode(), START_LINE);
        assert!(!mix.release());
        // Refused while paused.
        mix.set(PAUSED);
        assert!(!mix.set_tied(TALKING));
        // A timed mode replaces the tie.
        mix.set(NORMAL);
        assert!(mix.set_tied(TALKING));
        assert!(mix.set_for(&t, CRASHED, CRASH_SECONDS));
        assert!(!mix.release());
        mix.advance(&t, 1.);
        assert_eq!(mix.mode(), NORMAL);
    }

    #[test]
    fn crashed_ducks_the_engine_and_returns() {
        let mut t = Table {
            master: 0.,
            modes: [[0.; GROUPS]; 10],
            attack: [0.15, 0.2, 0.01, 0.5, 1.5, 0.5, 1., 1., 1., 0.],
            cameras: [[0.; GROUPS]; 6],
        };
        for g in [EXHAUST, ENGINE, 2, GEARBOX, WHEELS, 12, 20] {
            t.modes[CRASHED][g] = -24.;
        }
        t.modes[CRASHED][AI] = -6.;
        t.modes[START_LINE][AI] = -3.;
        t.modes[END_OF_RACE] = [-4.; GROUPS];
        let engine = |m: &ModeMix| m.group_db(&t, Camera::Chase, ENGINE, 0.);
        let mut mix = ModeMix::default();
        assert!(mix.set_for(&t, CRASHED, CRASH_SECONDS));
        // Already crashed: refused.
        assert!(!mix.set_for(&t, CRASHED, CRASH_SECONDS));
        // Attack 0.01 s: at -24 dB on the first frame.
        mix.advance(&t, MODE_STEP);
        assert_eq!(engine(&mix), -24.);
        // Hold 0.2 - attack(Normal) 0.15 = 0.05 s, then Normal again.
        mix.advance(&t, MODE_STEP);
        assert_eq!(mix.mode(), CRASHED);
        mix.advance(&t, 3. * MODE_STEP);
        assert_eq!(mix.mode(), NORMAL);
        // Back over Normal's 0.15 s attack, linearly from the Crashed level.
        let back = engine(&mix);
        assert!(back > -24. && back < 0., "{back}");
        mix.advance(&t, 0.2);
        assert_eq!(engine(&mix), 0.);
        // From StartLine: the hold uses the attack of the mode remembered
        // before (+C24 is read before it is updated: Normal, 0.05 s again);
        // the return takes StartLine's 1.5 s, linearly.
        mix.set(START_LINE);
        mix.advance(&t, 2.);
        assert!(mix.set_for(&t, CRASHED, CRASH_SECONDS));
        mix.advance(&t, 5. * MODE_STEP);
        assert_eq!(mix.mode(), START_LINE);
        mix.advance(&t, 0.75);
        let half = engine(&mix);
        assert!(half > -14. && half < -10., "{half}");
        mix.advance(&t, 1.);
        assert_eq!(engine(&mix), 0.);
        assert_eq!(mix.group_db(&t, Camera::Chase, AI, 0.), -3.);
        // Results (EndOfRace, attack 1) then a restart: StartLine fades over
        // its attack plus CB0BC4's extra 1.5 s, linearly, as many groups differ.
        mix.set(END_OF_RACE);
        mix.advance(&t, 0.75);
        mix.advance(&t, 0.75);
        assert_eq!(engine(&mix), -4.);
        mix.set(START_LINE);
        mix.advance(&t, 0.75);
        mix.advance(&t, 0.75);
        let midway = engine(&mix);
        assert!((midway + 2.).abs() < 0.1, "{midway}");
        mix.advance(&t, 0.8);
        mix.advance(&t, 0.8);
        assert_eq!(engine(&mix), 0.);
        // Paused refuses a crash.
        mix.set(PAUSED);
        assert!(!mix.set_for(&t, CRASHED, CRASH_SECONDS));
    }

    #[test]
    fn the_dc_blocker_removes_a_swell_and_keeps_the_engine_band() {
        let rate = 44_100.;
        let r = DcBlock::pole(DC_BLOCK_HZ, rate);
        // Silence stays exactly silent.
        let mut b = DcBlock::default();
        assert!((0..1000).all(|_| b.process(0., r) == 0.));
        // A held offset decays to nothing within half a second.
        let mut b = DcBlock::default();
        let tail = (0..22_050).map(|_| b.process(0.25, r)).last().unwrap();
        assert!(tail.abs() < 1e-3, "{tail}");
        // Gain at f, from the steady-state RMS of a sine.
        let gain = |f: f32| {
            let mut b = DcBlock::default();
            let (mut i, mut o) = (0f64, 0f64);
            for n in 0..88_200 {
                let x = (std::f32::consts::TAU * f * n as f32 / rate).sin();
                let y = b.process(x, r);
                if n >= 44_100 {
                    i += (x * x) as f64;
                    o += (y * y) as f64;
                }
            }
            10. * (o / i).log10()
        };
        assert!(gain(1.) < -18., "{}", gain(1.));
        assert!(gain(26.) > -0.8, "{}", gain(26.));
        assert!(gain(100.) > -0.1, "{}", gain(100.));
    }

    #[test]
    fn the_camera_filter_follows_0x43e200() {
        let mut f = CameraFilter::default();
        // Cockpit, intact windows: −13 dB on Main, −6.5 on InCar, eased half way per frame.
        f.update(true, -13., 1., Some(0.));
        assert_eq!((f.treble_db(FilterGroup::Main), f.treble_db(FilterGroup::InCar)), (-6.5, -3.25));
        for _ in 0..30 {
            f.update(true, -13., 1., Some(0.));
        }
        assert!((f.treble_db(FilterGroup::Main) + 13.).abs() < 1e-4);
        assert!((f.gain_hf(FilterGroup::Main) - 10f32.powf(-13. / 40.)).abs() < 1e-4);
        // A smashed windscreen and front-left window: 0.5 · 0.7.
        assert!((window_factor([false, false, false, true, true, false]) - 0.35).abs() < 1e-6);
        assert_eq!(window_factor([false; 6]), 1.);
        // Outside: a quarter of the zone's Treble on both; no zone keeps the last target.
        for _ in 0..30 {
            f.update(false, -13., 1., Some(-14.5));
        }
        assert!((f.treble_db(FilterGroup::InCar) + 3.625).abs() < 1e-4);
        f.update(false, -13., 1., None);
        assert!((f.treble_db(FilterGroup::Main) + 3.625).abs() < 1e-4);
    }

    #[test]
    fn the_limiter_holds_the_true_peak_ceiling_and_lets_quiet_frames_through() {
        let rate = 48_000.;
        let mut l = Limiter::new(rate, 2);
        let lat = l.latency();
        assert_eq!(lat, 73);
        let ceiling = l.ceiling();
        assert!((ceiling - 0.891_25).abs() < 1e-4);
        // Quiet frames come back unchanged, `latency` frames late.
        let input: Vec<[f32; 2]> = (0..400).map(|i| [0.5 * (i as f32 * 0.05).sin(), -0.3]).collect();
        let mut got = Vec::new();
        for f in &input {
            let mut f = *f;
            l.process(&mut f);
            got.push(f);
        }
        for (i, (g, f)) in got.iter().skip(lat).zip(&input).enumerate() {
            assert_eq!(g, f, "{i}");
        }
        assert_eq!(l.take_least_gain(), 1.);
        // A burst at 3x full scale (a 997 Hz sine, linked across the pair): no sample and no
        // interpolated point over the ceiling.
        let wave = |i: usize| (i as f32 * std::f32::consts::TAU * 997. / rate).sin();
        let mut out = Vec::new();
        for i in 0..72_000 {
            let v = if (4_800..14_400).contains(&i) { 3. } else { 0.2 } * wave(i);
            let mut f = [v, v * 0.5];
            l.process(&mut f);
            out.push(f);
        }
        let worst = out.iter().map(|f| f[0].abs()).fold(0f32, f32::max);
        assert!(worst <= ceiling + 1e-6, "{worst}");
        for w in out.windows(4) {
            for t in [0.25, 0.5, 0.75] {
                let v = catmull_rom([w[0][0], w[1][0], w[2][0], w[3][0]], t);
                assert!(v.abs() <= ceiling * 1.001, "{v}");
            }
        }
        // Linked: the quieter side keeps its ratio.
        let i = 9_000 + lat;
        assert!((out[i][1] * 2. - out[i][0]).abs() < 1e-5);
        assert!(l.take_least_gain() < 0.31);
        // Released by the end: 0.2 passes again.
        let last = 71_999;
        assert!((out[last][0] - 0.2 * wave(last - lat)).abs() < 1e-3, "{:?}", out[last]);
        // A single click over full scale after silence: limited without the clamp.
        let mut l = Limiter::new(rate, 1);
        let mut peak = 0f32;
        for i in 0..200 {
            let mut f = [if i == 10 { 4. } else { 0. }];
            l.process(&mut f);
            peak = peak.max(f[0].abs());
        }
        assert!(peak <= ceiling + 1e-6 && peak > 0.5, "{peak}");
    }
}
