//! Continuous purchased PCM presentation using the reconstructed pair scheduler.
//! Backend resampling/bus policy and supplied outer-frame inputs are experimental.
use crate::{
    engine_audio::{Control, RATE},
    engine_audio_control::{self, CONTROLLER_BYTES, CURVE_WORDS, VehicleEngine},
    engine_audio_publication::{Environment, VOICE_BYTES},
    engine_audio_restart::PlaybackService,
    engine_audio_schedule,
    engine_audio_load,
    engine_audio_shift::{self, Shift},
    engine_audio_whine,
    mech_audio::{self, Backfire, Exhaust, Turbo},
};
use grid_formats::{audio_car_setup, audio_dictionary, tuning, vehicle_properties};
use std::{io::Read, path::Path, sync::Arc};

pub const LAYERS: [&str; 6] = [
    "dn_en",
    "up_en",
    "up_en_load",
    "dn_ex",
    "up_ex",
    "up_ex_load",
];
pub const BLOCK: usize = 768; // Explicit presentation cadence: 16ms at48kHz.
#[derive(Clone)]
struct Layer {
    pcm: Vec<f32>,
    rate: u32,
}
pub struct Bank {
    layers: [Layer; 6],
    pub(crate) curves: [f32; CURVE_WORDS],
    pub(crate) maximum: f32,
    pub(crate) idle: f32,
    trims: [f32; 2],
    /// carsetup EngineBay and Exhaust emitter offsets in the car frame.
    pub emitters: [[f32; 3]; 2],
    /// carsetup GearBox and Cockpit emitter offsets.
    pub gearbox: [f32; 3],
    pub cockpit: [f32; 3],
    /// carsetup MechBank: the `mec_*` bank of the car's mechanical sounds
    /// (41E785 resolves it into the car record +0x14, which 4511E0 passes to
    /// 435940 in place of the variety's template bank).
    pub mechanics_bank: String,
    /// Its samples, when loaded for the player (`mech_audio::Bank::load`).
    pub mech: Option<Arc<mech_audio::Bank>>,
    /// The gear whine's parameters, when loaded for the player
    /// (`engine_audio_whine::Settings::load`).
    pub whine: Option<engine_audio_whine::Settings>,
    /// engine.ini [Physics] gear-shift settings.
    pub(crate) shift: engine_audio_shift::Settings,
}
fn bounded(path: &Path, limit: usize) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut bytes = Vec::new();
    grid_formats::game_fs::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err("continuous engine resource bound".into());
    }
    Ok(bytes)
}
/// The recording `layer` among a bank's `names`. A bank of six that misspells
/// one of them (`up_exh` for `up_ex`, the downloadable Volvo C30) gives the
/// recording left over.
fn recording_index(names: &[&str], layer: &str) -> Option<usize> {
    let left = |i: &usize| !LAYERS.contains(&names[*i]);
    names.iter().position(|n| *n == layer).or_else(|| {
        let missing = LAYERS.iter().filter(|l| !names.contains(l)).count();
        (missing == 1 && names.len() == LAYERS.len()).then(|| (0..names.len()).find(left))?
    })
}
fn f(b: &[u8], at: usize) -> f32 {
    f32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}
fn put(b: &mut [u8], at: usize, value: f32) {
    b[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
impl Bank {
    pub fn lacetti(root: &Path) -> Result<Arc<Self>, Box<dyn std::error::Error>> {
        Self::load(root, &crate::car::Car::default())
    }
    /// The bank of the car's `audio/carsetup.bin` row (a civilian car has
    /// none and takes the first row's), with the car's own engine speeds.
    pub fn load(
        root: &Path,
        car: &crate::car::Car,
    ) -> Result<Arc<Self>, Box<dyn std::error::Error>> {
        let setup_file = crate::extra_content::car_setup(root, car.stem())?;
        let setup_doc = setup_file.document();
        let setup = audio_car_setup::select(&setup_doc, car.stem())?;
        let (dic, wip) = crate::extra_content::sound_bank(root, setup.engine_bank)?;
        let dictionary = audio_dictionary::read(&dic)?;
        let source = dictionary
            .banks
            .iter()
            .find(|b| b.name == setup.engine_bank)
            .ok_or("missing continuous engine bank")?;
        if source.extension != "WIP" || source.samples.len() < LAYERS.len() {
            return Err("continuous bank layout".into());
        }
        let wip = bounded(&wip, 64 * 1024 * 1024)?;
        let ini = bounded(&root.join(setup.engine_ini), 1024 * 1024)?;
        let curves = engine_audio_control::read_curves(std::str::from_utf8(&ini)?)?;
        let shift = engine_audio_shift::Settings::read(std::str::from_utf8(&ini)?)?;
        let mut layers = Vec::with_capacity(6);
        for (slot, name) in LAYERS.iter().enumerate() {
            let index = recording_index(&source.samples.iter().map(|s| s.name).collect::<Vec<_>>(), name)
                .ok_or("missing continuous engine recording")?;
            let sample = &source.samples[index];
            let bytes = source.mono_pcm16(index, &wip)?;
            let frames = if slot % 3 == 0 {
                setup.idle_frames
            } else {
                setup.throttle_frames
            };
            // Nine banks' idle or throttle recordings are one frame shorter
            // than carsetup says (eng_sal throttle 454681 of 454682), and those
            // of three downloadable cars two frames longer. The controller's
            // length (0x2C0) is the PCM's own, below.
            let pcm_frames = bytes.len() / 2;
            if sample.rate != 32000 || pcm_frames.abs_diff(frames as usize) > 2 {
                return Err("continuous setup/PCM rate or extent mismatch".into());
            }
            let pcm = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.)
                .collect();
            layers.push(Layer {
                pcm,
                rate: u32::from(sample.rate),
            });
        }
        let csv_bytes = bounded(&root.join(car.file(".csv")), 4 * 1024 * 1024)?;
        let csv = tuning::read(&csv_bytes)?;
        if csv.rows.len() != 1 {
            return Err("continuous source tuning row".into());
        }
        let properties = vehicle_properties::read(&csv.rows[0], 0x2008)?;
        // Standard constructor copies these properties to17A4/17A8 respectively.
        let maximum = f(properties.bytes(), 0x1e8);
        let idle = f(properties.bytes(), 0x1e0);
        if !maximum.is_finite() || !idle.is_finite() || idle <= 0. || idle >= maximum {
            return Err("continuous source RPM bounds".into());
        }
        Ok(Arc::new(Self {
            layers: layers.try_into().map_err(|_| "continuous layer count")?,
            curves,
            maximum,
            idle,
            trims: [setup.trims[1], setup.trims[2]],
            emitters: [setup.offsets[0], setup.offsets[1]],
            gearbox: setup.offsets[2],
            cockpit: setup.offsets[3],
            mechanics_bank: setup.mechanics_bank.to_owned(),
            mech: None,
            whine: None,
            shift,
        }))
    }
}
impl Bank {
    /// Recording `layer` (0..6, [`LAYERS`]): its rate and samples.
    pub fn recording(&self, layer: usize) -> (u32, &[f32]) {
        (self.layers[layer].rate, &self.layers[layer].pcm)
    }
}
#[derive(Clone, Copy)]
struct Cursor {
    position: f64,
    step: f64,
    gain: f32,
    active: bool,
    /// The voice holds a pool channel this block (`Mixer::mask`).
    open: bool,
    /// 0..1, moves toward `open` by `Mixer::mask_fade` per sample.
    fade: f32,
}
const CURSOR: Cursor = Cursor { position: 0., step: 0., gain: 0., active: false, open: true, fade: 1. };
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Diagnostics {
    pub frames: u64,
    pub pair_restarts: u64,
    pub clipped_samples: u64,
    pub failed_blocks: u64,
}
pub struct Mixer {
    bank: Arc<Bank>,
    controller: [u8; CONTROLLER_BYTES],
    voices: [[u8; VOICE_BYTES]; 12],
    cursors: [Cursor; 12],
    remaining: usize,
    generation: Option<u32>,
    gain: f32,
    /// The engine loops' share of `gain`: fades to 0 with a stopped engine
    /// (RPM 0), whose stall and starter samples still sound.
    running: f32,
    /// Group levels in dB (engine, exhaust) added at the backend (A23B70):
    /// group mix plus distance; `-inf` silences. Default: Normal mode, Chase
    /// camera, PC platform (`audio_mix::Table::group_db`).
    pub bus_db: [f32; 2],
    pub diagnostics: Diagnostics,
    pub failure: Option<&'static str>,
    /// 451770's gear-shift state (`engine_audio_shift`).
    shift: Shift,
    /// The car's mechanical sounds (`mech_audio`), `None` without a mec bank.
    pub mech: Option<mech_audio::Voices>,
    /// The player's car (car +0x6C = 0): only it plays the clunk (414750
    /// sets +0x310 for it alone) and the turbo (+0xA4D8), and its backfire
    /// plays at x = 1 (+0x334 clear, the focused car); other cars' at x = 0.
    pub player: bool,
    /// Controller +0x30C, added to the pitch of every engine voice (415500): 0 for the
    /// player's car, [`ai_detune`] for the others.
    pub detune: f32,
    /// Their group levels and emitter distances.
    pub mech_levels: mech_audio::Levels,
    /// 451260 and 44D840 state of the player.
    backfire: Backfire,
    turbo: Turbo,
    /// The gear whine this block (`engine_audio_whine`, run per tick by the
    /// caller from the vehicle), and the last start it played.
    pub whine: Option<engine_audio_whine::Voice>,
    whine_start: Option<u8>,
    /// The handbrake button this block (vehicle +0xE38, 9961B0(8)), and
    /// 43C320's latch: +0xA5E8 pulled, +0xA5E9 released, +0xA5EA played.
    pub handbrake: bool,
    /// The starter turns the engine this block (vehicle +0x1860).
    pub starter: bool,
    /// Damage level of component 1 (vehicle +0xCDF4), 0..1: 44D840's misfires.
    pub damage: f32,
    /// 436640's latch +0xD8: the engine is below its idle speed. It starts
    /// set, so a car does not stall before its engine has run [I: the
    /// original's starts clear].
    stalled: bool,
    /// The C runtime's `rand` state of the misfires [I: its place in the
    /// original's sequence is not known].
    random: u32,
    handbrake_latch: [bool; 3],
    /// The twelve engine voices' Treble filter (42DE60 publishes car +0xA6A4 to each;
    /// `audio_mix::ai_engine_treble_db`); the mechanical voices are not filtered.
    /// One each for EngineBay and Exhaust.
    treble: [crate::audio_mix::Lowpass; 2],
    /// The voices that hold a channel of the shared voice pool (`voice_pool`,
    /// A32B70), one bit per slot; a clear bit is silent until the pool gives
    /// the voice a channel again.
    pub mask: u16,
    /// Gain change per sample of a voice that loses or regains its channel:
    /// [`MASK_FADE`] spreads the cut over 5 ms, 1.0 cuts at the block start.
    pub mask_fade: f32,
    /// Each voice's full level in dB (voice + group, clamped to -96.3..0), the
    /// pool's rank (+0x70), as of the last block.
    pub levels: [f32; 12],
    /// Off only to compare: the gains step at the block instead of gliding ([`GLIDE`]).
    pub glide: bool,
    /// Each voice's gain before this block's; 0 for a voice it started.
    before: [f32; 12],
}
/// Samples in which a voice reaches its new gain: the original's OpenAL library takes a gain in 16
/// equal steps over 512 samples at 44.1 kHz, a started voice from 0; a pitch acts at once
/// (docs/AUDIO_RESEARCH.md §61).
pub const GLIDE: usize = 557;
/// Every engine voice may sound (no pool, or the pool has room).
pub const ALL_VOICES: u16 = 0xFFF;
/// A stolen or restarted voice fades over 240 samples (5 ms at 48 kHz) instead
/// of jumping at the 16 ms block start. The pool cuts and restarts quiet
/// opponent layers many times a second in a full race (docs/AUDIO_RESEARCH.md
/// §48); a hard cut is a step in the waveform.
pub const MASK_FADE: f32 = 1. / 240.;
/// Normal/Chase/PC levels of the Engine and Exhaust groups.
pub const CHASE_BUS_DB: [f32; 2] = [-14., -7.];
/// The pitch offset of an AI car's engine, drawn once when the car loads: 4223D0 stores
/// `(rand() % 200) * 0.001 - 0.1` in the engine object's +0x30C (0 for the player's car), so
/// the same engine on several cars of the grid never runs in step. `car` is the car's index
/// in the field; its draw is the `car`-th of the C runtime's `rand` from seed 1 [I: the
/// original's position in the sequence is not known].
pub fn ai_detune(car: usize) -> f32 {
    let mut state = 1u32;
    for _ in 0..=car {
        state = state.wrapping_mul(214_013).wrapping_add(2_531_011);
    }
    ((state >> 16 & 0x7fff) % 200) as f32 * 0.001 - 0.1
}

/// 451770 after 422A40, once per frame: the gear-shift effects (414750,
/// 451580, 4150D0), the throttle, the limiter and the load. Shared by the
/// mixer and the exhaust flame (`exhaust_flame::Trigger`).
pub(crate) fn loads(
    c: &mut [u8; CONTROLLER_BYTES],
    shift: &mut Shift,
    control: Control,
    engine: VehicleEngine,
) -> engine_audio_shift::Effects {
    let dt = engine.delta as f32;
    let phase = f(c, 0x2c) + dt;
    put(c, 0x2c, phase);
    let effects = shift.frame(control.gear, dt);
    put(c, 0, effects.scale);
    put(c, 0x1a0, effects.load);
    put(c, 0x2f8, effects.pitch);
    // 4148A0 and 414970 with the applied throttle (`Control::throttle`).
    engine_audio_load::throttle(c, control.throttle, dt);
    engine_audio_load::limiter(c, control.gear, dt);
    // 451580's RPM blend, 422CA0 and 414C70 (docs/AUDIO_RESEARCH.md §54).
    // The pitch keeps the RPM before the blend (+0xC8).
    let rpm = shift.blend(f(c, 0x48));
    put(c, 0x48, rpm);
    let throttle = shift.blip(f(c, 0xb0));
    put(c, 0xb0, throttle);
    engine_audio_load::load(c, control.throttle, control.gear);
    engine_audio_load::displayed(c, engine.speed / engine.idle, dt);
    effects
}

/// 451260's inputs after [`loads`]; +0x20 is +0x48 after 414C70.
pub(crate) fn exhaust(c: &[u8; CONTROLLER_BYTES], shift: &Shift) -> Exhaust {
    let (up, since_shift) = shift.since();
    Exhaust { change: f(c, 0x304), rpm: f(c, 0x48), up, since_shift, limiter: c[0xd0] != 0 }
}

/// An engine voice as the backend plays it this block (`Mixer::voice`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Voice {
    pub active: bool,
    /// Its place in the recording, in samples.
    pub position: f64,
    /// Samples of the recording per output sample.
    pub step: f64,
    pub gain: f32,
}
impl Mixer {
    /// Voice `slot` (0..12, playing recording `slot % 6`) after the last sample.
    pub fn voice(&self, slot: usize) -> Voice {
        let c = &self.cursors[slot];
        Voice { active: c.active && c.fade > 0., position: c.position, step: c.step, gain: c.gain }
    }
    pub fn new(bank: Arc<Bank>) -> Self {
        let mut result = Self {
            bank,
            controller: [0; CONTROLLER_BYTES],
            voices: [[0; VOICE_BYTES]; 12],
            cursors: [CURSOR; 12],
            remaining: 0,
            generation: None,
            shift: Shift::new(engine_audio_shift::Settings::NONE, 1),
            gain: 0.,
            running: 0.,
            bus_db: CHASE_BUS_DB,
            diagnostics: Diagnostics::default(),
            failure: None,
            mech: None,
            player: true,
            detune: 0.,
            mech_levels: mech_audio::Levels::SILENT,
            backfire: Backfire::new(0x5eed),
            turbo: Turbo::new(Turbo::SPIDLE, Turbo::HISS),
            whine: None,
            whine_start: None,
            handbrake: false,
            starter: false,
            damage: 0.,
            stalled: true,
            random: 1,
            handbrake_latch: [false; 3],
            treble: Default::default(),
            mask: ALL_VOICES,
            mask_fade: MASK_FADE,
            levels: [crate::voice_pool::FLOOR_DB; 12],
            glide: true,
            before: [0.; 12],
        };
        result.reset();
        result
    }
    fn reset(&mut self) {
        self.controller = [0; CONTROLLER_BYTES];
        self.voices = [[0; VOICE_BYTES]; 12];
        self.cursors = [CURSOR; 12];
        self.remaining = 0;
        self.gain = 0.;
        self.failure = None;
        // The constructor's shift state [I: the seed of A682A0's sequence].
        self.shift = Shift::new(self.bank.shift, 0x5eed);
        self.backfire = Backfire::new(0x5eed);
        self.turbo = Turbo::new(Turbo::SPIDLE, Turbo::HISS);
        self.whine_start = None;
        self.stalled = true;
        self.random = 1;
        // 43B1F0: released set, so the first frame plays hbrakeoff.
        self.handbrake_latch = [false, true, false];
        if let Some(mech) = &mut self.mech {
            mech.clear();
        }
        for (at, value) in [
            (0, 1.),
            (0xb0, 1.),
            (0x2f8, 1.),
            (0x140, 1.),
            (0x144, 1.),
            (0x148, 1.),
        ] {
            put(&mut self.controller, at, value);
        }
        self.controller[0x14c..0x14f].fill(1);
        for slot in 0..12 {
            let layer = &self.bank.layers[slot % 6];
            put(&mut self.controller, 0x260 + slot * 4, 1.);
            self.controller[0x290 + slot * 4..0x294 + slot * 4]
                .copy_from_slice(&layer.rate.to_le_bytes());
            self.controller[0x2c0 + slot * 4..0x2c4 + slot * 4]
                .copy_from_slice(&(layer.pcm.len() as u32).to_le_bytes());
        }
        for slot in 0..6 {
            self.controller[0x154 + slot * 4..0x158 + slot * 4]
                .copy_from_slice(&(slot as u32).to_le_bytes());
        }
    }
    #[cfg(test)]
    pub(crate) fn exhaust(&self) -> Exhaust {
        exhaust(&self.controller, &self.shift)
    }
    fn frame(&mut self, control: Control) -> Result<(), &'static str> {
        let engine = VehicleEngine {
            speed: control.normalized_rpm * self.bank.maximum,
            maximum: self.bank.maximum,
            idle: self.bank.idle,
            delta: 0.016,
        };
        engine_audio_control::update(&mut self.controller, engine, &self.bank.curves)?;
        let dt = engine.delta as f32;
        let shift = loads(&mut self.controller, &mut self.shift, control, engine);
        // 436640: `stall` once when the engine falls below its idle speed;
        // `start` loops while the starter turns it. The original also mutes
        // `start` in a car rotating at 5 rad/s or more, and lifts +0x4C, which
        // no sound reads.
        let below = engine.speed < engine.idle;
        let stall = below && !self.stalled;
        self.stalled = below;
        let starter = below && self.starter;
        if let Some(mech) = &mut self.mech {
            if stall {
                mech.start(mech_audio::STALL, 1.);
            }
            if starter {
                mech.hold(mech_audio::START, 0., 1.);
            } else {
                mech.stop(mech_audio::START);
            }
            // 451580 → 4511E0: GearClucks at x = 1 (0 dB, pitch 1).
            if shift.clunk && self.player {
                mech.start("GearClucks", 1.);
            }
            let (up, since_shift) = self.shift.since();
            // 451260; x = 1: the focused car.
            let exhaust = exhaust(&self.controller, &self.shift);
            self.backfire.frame(exhaust, dt, if self.player { 1. } else { 0. }, mech);
            // 44D840 after 451770: the turbo on +0xC8 and +0xB0.
            if self.player {
                let state = if since_shift == 0. { if up { 1 } else { 2 } } else { 0 };
                // The starter (+0x1860) zeroes both.
                let (rpm, load) =
                    if starter { (0., 0.) } else { (f(&self.controller, 0xc8), f(&self.controller, 0xb0)) };
                let blow = self.turbo.frame(dt, rpm, load, state);
                self.random = self.random.wrapping_mul(214_013).wrapping_add(2_531_011);
                self.turbo.misfire(self.damage, self.random >> 16 & 0x7fff);
                self.turbo.play(blow, mech);
            }
            // 4518E0 between 451770 and 44D840: the whine.
            match self.whine {
                Some(w) => {
                    mech.whine(w.sample, self.whine_start != Some(w.start), w.db, w.pitch);
                    self.whine_start = Some(w.start);
                }
                None => {
                    mech.stop(mech_audio::WHINE);
                }
            }
            // 43C320, the player only: one sample per edge of the button.
            if self.player {
                let [pulled, released, played] = &mut self.handbrake_latch;
                if self.handbrake && *released {
                    (*pulled, *released, *played) = (true, false, false);
                } else if !self.handbrake && *pulled {
                    (*pulled, *released, *played) = (false, true, false);
                }
                if !*played && (*pulled || *released) {
                    mech.start(if *pulled { mech_audio::HANDBRAKE_ON } else { mech_audio::HANDBRAKE_OFF }, 1.);
                    *played = true;
                }
            }
            mech.frame(self.mech_levels);
        }
        let environment = Environment {
            motion_210: [0.; 4],
            motion_220: [0.; 4],
            ranges: [[10., 175.]; 2],
            trims: self.bank.trims,
            treble: 0.,
            player: true,
        };
        let service = PlaybackService {
            accepted_microseconds: [u32::MAX; 2],
            cooldown: f32::from_bits(0x3e21cac0),
            resource: 1,
            groups: [1, 0],
        };
        let commands = engine_audio_schedule::publish(
            &mut self.controller,
            &mut self.voices,
            environment,
            &self.bank.curves,
            engine.delta,
            [service; 3],
        )?;
        self.before = self.cursors.map(|c| c.gain);
        for (slot, cursor) in self.cursors.iter_mut().enumerate() {
            let layer = &self.bank.layers[slot % 6];
            cursor.step = f64::from((layer.rate as f32 * f(&self.voices[slot], 0x18) + 0.5) as u32)
                / f64::from(RATE);
            let db = f(&self.voices[slot], 0x14);
            let bus = self.bus_db[slot / 3 % 2];
            self.levels[slot] = if engine.speed > 0. {
                crate::voice_pool::full_level_db(db + bus)
            } else {
                crate::voice_pool::FLOOR_DB
            };
            // Backend level (A23B70): voice + group, silent at or below the floor;
            // without a pool channel the voice fades out (`sample`).
            cursor.gain = crate::audio_mix::backend_gain(db, bus, Some(0.));
            cursor.open = self.mask & 1 << slot != 0;
        }
        self.diagnostics.pair_restarts += commands.len() as u64 / 2;
        for command in commands {
            let slot = command.slot as usize;
            let cursor = &mut self.cursors[slot];
            cursor.position = f64::from(command.accepted_microseconds)
                * f64::from(self.bank.layers[slot % 6].rate)
                / 1_000_000.;
            cursor.active = true;
            self.before[slot] = 0.;
        }
        self.diagnostics.frames += 1;
        Ok(())
    }
    /// The next sample starts a 16 ms block, which reads its control
    /// (`audio_pacing`).
    pub fn block_due(&self) -> bool {
        self.remaining == 0
    }
    /// The engine voices' Treble as a GAINHF ([`crate::audio_mix::Lowpass::set`]).
    pub fn set_treble(&mut self, gain_hf: f32, rate: f32) {
        self.treble.iter_mut().for_each(|t| t.set(gain_hf, rate));
    }
    /// One output sample of the whole car.
    pub fn sample(&mut self, control: Control) -> f32 {
        self.places(control).iter().sum()
    }
    /// One output sample per emitter, by `mech_audio`'s indices (GearBox, Exhaust, EngineBay,
    /// Cockpit): the original gives OpenAL each voice at its own.
    pub fn places(&mut self, control: Control) -> [f32; 4] {
        let control = Control::unpack(control.pack());
        if self.generation != Some(control.generation) {
            self.reset();
            self.generation = Some(control.generation);
            put(&mut self.controller, 0x30c, self.detune);
            self.running = if control.normalized_rpm > 0. { 1. } else { 0. };
        }
        let target = if control.audible && self.failure.is_none() {
            1.
        } else {
            0.
        };
        self.gain += (target - self.gain).clamp(-1. / 480., 1. / 480.);
        if self.gain == 0. {
            return [0.; 4];
        }
        let running = if control.normalized_rpm > 0. { 1. } else { 0. };
        self.running += (running - self.running).clamp(-1. / 480., 1. / 480.);
        if self.remaining == 0 {
            if let Err(error) = self.frame(control) {
                self.failure = Some(error);
                self.diagnostics.failed_blocks += 1;
                self.gain = 0.;
                return [0.; 4];
            }
            self.remaining = BLOCK;
        }
        self.remaining -= 1;
        // Slots 0-2 and 6-8 are the engine's, the others the exhaust's (`bus_db`).
        let mut voices = [0.; 2];
        let along = if self.glide { ((BLOCK - self.remaining) as f32 / GLIDE as f32).min(1.) } else { 1. };
        for (slot, cursor) in self.cursors.iter_mut().enumerate() {
            if !cursor.active {
                continue;
            }
            // Snap within half a step: 240 additions of 1/240 do not sum to exactly 1 in f32.
            if cursor.open {
                let f = cursor.fade + self.mask_fade;
                cursor.fade = if f >= 1. - 0.5 * self.mask_fade { 1. } else { f };
            } else {
                let f = cursor.fade - self.mask_fade;
                cursor.fade = if f <= 0.5 * self.mask_fade { 0. } else { f };
            }
            let pcm = &self.bank.layers[slot % 6].pcm;
            if cursor.fade > 0. && cursor.position >= 0. && cursor.position < (pcm.len() - 1) as f64 {
                let index = cursor.position as usize;
                let fraction = (cursor.position - index as f64) as f32;
                voices[slot / 3 % 2] += (pcm[index] + (pcm[index + 1] - pcm[index]) * fraction) * ((self.before[slot] + (cursor.gain - self.before[slot]) * along) * cursor.fade);
            }
            cursor.position += cursor.step;
        }
        let mut out = self.mech.as_mut().map_or([0.; 4], |mech| mech.sample(self.glide));
        for (k, place) in [mech_audio::BAY_EMITTER, mech_audio::EXHAUST_EMITTER].into_iter().enumerate() {
            out[place] += self.treble[k].process(voices[k]) * self.running;
        }
        let mut gain = self.gain;
        let sum = (out.iter().sum::<f32>() * gain).abs();
        if sum > 0.98 {
            self.diagnostics.clipped_samples += 1;
            gain *= 0.98 / sum;
        }
        out.map(|v| v * gain)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn bank() -> Arc<Bank> {
        Arc::new(Bank {
            layers: std::array::from_fn(|i| Layer {
                pcm: (0..32000)
                    .map(|n| (n as f32 * (0.015 + i as f32 * 0.001)).sin() * 0.2)
                    .collect(),
                rate: 32000,
            }),
            curves: [0.5; CURVE_WORDS],
            maximum: 800.,
            idle: 240.,
            trims: [0.; 2],
            emitters: [[0., 0., 4.], [0., 0., -4.]],
            gearbox: [0., 0., 4.],
            cockpit: [0.; 3],
            mechanics_bank: String::new(),
            mech: None,
            whine: None,
            shift: engine_audio_shift::Settings::NONE,
        })
    }
    #[test]
    fn one_misspelt_recording_is_the_one_left_over() {
        let names = ["dn_en", "dn_ex", "up_en", "up_en_load", "up_ex_load", "up_exh"];
        assert_eq!(LAYERS.map(|l| recording_index(&names, l)), [0, 2, 3, 1, 5, 4].map(Some));
        assert_eq!(recording_index(&["dn_en", "dn_ex", "up_en", "up_en_load", "a", "b"], "up_ex"), None);
        assert_eq!(recording_index(&names[..5], "up_ex"), None);
        // The Bugatti's bank also holds mixed recordings, which stay unused.
        let more = ["dn_en", "dn_ex", "dn_mx", "up_en", "up_en_load", "up_ex", "up_ex_load", "up_mx"];
        assert_eq!(LAYERS.map(|l| recording_index(&more, l)), [0, 3, 4, 1, 5, 6].map(Some));
    }
    #[test]
    fn continuous_state_survives_boundaries_and_reset_repeats_pcm() {
        let mut a = Mixer::new(bank());
        let mut b = Mixer::new(bank());
        let c = Control {
            normalized_rpm: 0.5,
            throttle: 0.5,
            audible: true,
            generation: 1,
            gear: 0,
        };
        let wave: Vec<_> = (0..96000).map(|_| a.sample(c)).collect();
        assert_eq!(wave, (0..96000).map(|_| b.sample(c)).collect::<Vec<_>>());
        assert!(wave.iter().any(|v| v.abs() > 0.01));
        assert_eq!(a.diagnostics.failed_blocks, 0);
        assert!(a.diagnostics.pair_restarts > 3);
        let silent = Control {
            audible: false,
            ..c
        };
        for _ in 0..600 {
            a.sample(silent);
        }
        let positions = a.cursors.map(|c| c.position);
        assert!((0..1000).all(|_| a.sample(silent) == 0.));
        assert_eq!(a.cursors.map(|c| c.position), positions);
        assert_eq!(
            wave,
            (0..96000)
                .map(|_| a.sample(Control { generation: 2, ..c }))
                .collect::<Vec<_>>()
        );
        assert!(a.failure.is_none());
    }

    /// The first layers (engine) sound at the bay, the last ones (exhaust) at the exhaust, and
    /// each alone has the level it has in the whole.
    #[test]
    fn engine_and_exhaust_sound_at_their_own_places() {
        let c = Control { normalized_rpm: 0.5, throttle: 0.5, audible: true, generation: 1, gear: 0 };
        let run = |bus_db: [f32; 2]| {
            let mut m = Mixer::new(bank());
            m.bus_db = bus_db;
            let mut power = [0f64; 4];
            for _ in 0..48_000 {
                for (p, v) in power.iter_mut().zip(m.places(c)) {
                    *p += f64::from(v * v);
                }
            }
            assert!(m.failure.is_none());
            power
        };
        let both = run([-9., -9.]);
        let (engine, exhaust) = (run([-9., f32::NEG_INFINITY]), run([f32::NEG_INFINITY, -9.]));
        assert_eq!((both[mech_audio::GEARBOX_EMITTER], both[mech_audio::COCKPIT_EMITTER]), (0., 0.));
        assert!(engine[mech_audio::BAY_EMITTER] > 1. && engine[mech_audio::EXHAUST_EMITTER] == 0., "{engine:?}");
        assert!(exhaust[mech_audio::EXHAUST_EMITTER] > 1. && exhaust[mech_audio::BAY_EMITTER] == 0., "{exhaust:?}");
        assert!((both[mech_audio::BAY_EMITTER] / engine[mech_audio::BAY_EMITTER] - 1.).abs() < 1e-6);
    }

    /// 4223D0: each AI car's engine has its own pitch offset; it survives a restart, and the
    /// player's car has none.
    #[test]
    fn ai_engines_get_their_own_pitch_offset() {
        let offsets: Vec<f32> = (1..24).map(ai_detune).collect();
        assert!(offsets.iter().all(|d| (-0.1..0.1).contains(d)), "{offsets:?}");
        let mut distinct = offsets.clone();
        distinct.sort_by(f32::total_cmp);
        distinct.dedup();
        assert!(distinct.len() > 18, "{offsets:?}");
        let c = Control { normalized_rpm: 0.5, throttle: 0.5, audible: true, generation: 1, gear: 0 };
        let mut player = Mixer::new(bank());
        let mut other = Mixer::new(bank());
        other.detune = 0.05;
        for generation in 1..3 {
            // Two seconds: the engine speed settles and no pitch sits at the 0.5 limit.
            for _ in 0..96_000 {
                player.sample(Control { generation, ..c });
                other.sample(Control { generation, ..c });
            }
            // 415500 writes the pitch of every voice to +0x1A4, by slot.
            let apart: Vec<f32> = (0x1a4..0x1d4)
                .step_by(4)
                .map(|at| f(&other.controller, at) - f(&player.controller, at))
                .filter(|d| *d != 0.)
                .collect();
            assert!(apart.len() == 12 && apart.iter().all(|d| (d - 0.05).abs() < 1e-6), "{apart:?}");
        }
        assert!(player.failure.is_none() && other.failure.is_none());
    }

    /// Row 216: eleven cars with one engine idling on the grid. In step they add up to
    /// 10 log10(11) = 10.4 dB over their energy sum; with 4223D0's offsets they do not.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn a_grid_of_one_engine_idles_out_of_step() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let bank = Bank::lacetti(std::path::Path::new(&root)).unwrap();
        let idle = bank.idle / bank.maximum;
        let excess = |detuned: bool| {
            let mut field: Vec<Mixer> = (1..12)
                .map(|car| {
                    let mut m = Mixer::new(bank.clone());
                    m.player = false;
                    m.detune = if detuned { ai_detune(car) } else { 0. };
                    m
                })
                .collect();
            let c = Control { normalized_rpm: idle, throttle: 0., audible: true, generation: 1, gear: 1 };
            let (mut sum, mut each) = (0f64, 0f64);
            for n in 0..48_000 * 5 {
                let mut total = 0f64;
                for m in &mut field {
                    let v = f64::from(m.sample(c));
                    assert!(m.failure.is_none(), "{:?}", m.failure);
                    total += v;
                    each += if n >= 4800 { v * v } else { 0. };
                }
                sum += if n >= 4800 { total * total } else { 0. };
            }
            10. * (sum / each).log10()
        };
        let (before, after) = (excess(false), excess(true));
        println!("engine_grid lacetti cars=11 idle={idle:.3} in_step_db={before:.2} offset_db={after:.2}");
        assert!(before > 10. && after < 1.5, "{before} {after}");
    }

    /// §61: a new gain is reached over `GLIDE` samples and a pitch at once, as in the original's
    /// OpenAL library. Without it every block of a crossfade starts with a step in the wave.
    #[test]
    fn gains_glide_and_do_not_step_at_the_blocks() {
        let bank = bank();
        let control = |k: usize| Control {
            normalized_rpm: 0.5,
            throttle: if (k / 25).is_multiple_of(2) { 1. } else { 0. },
            audible: true,
            generation: 1,
            gear: 0,
        };
        // The largest second difference at a block's first sample over the typical one inside blocks.
        let seam = |glide: bool| {
            let mut m = Mixer::new(bank.clone());
            m.glide = glide;
            let wave: Vec<f32> = (0..200 * BLOCK).map(|i| m.sample(control(i / BLOCK))).collect();
            assert!(m.failure.is_none(), "{:?}", m.failure);
            let bend = |i: usize| (wave[i + 1] - 2. * wave[i] + wave[i - 1]).abs();
            let mean = |at: &dyn Fn(usize) -> usize| (10..199).map(|k| bend(at(k)).max(bend(at(k) - 1))).sum::<f32>() / 189.;
            mean(&|k| k * BLOCK) / mean(&|k| k * BLOCK + BLOCK / 2)
        };
        let (step, glide) = (seam(false), seam(true));
        // A straight glide still bends the wave a little where it starts; the step is gone.
        assert!(step > 100. * glide, "stepping {step}, gliding {glide}");
    }

    /// A voice that loses its pool channel fades out over 240 samples and
    /// fades back in when it regains one, instead of stepping at the block
    /// start; with every voice playing the fade changes nothing.
    #[test]
    fn a_stolen_voice_fades_instead_of_stepping() {
        let c = Control { normalized_rpm: 0.5, throttle: 0.5, audible: true, generation: 1, gear: 0 };
        let mut probe = Mixer::new(bank());
        for _ in 0..BLOCK * 20 {
            probe.sample(c);
        }
        let slot = (0..12).max_by(|&a, &b| probe.cursors[a].gain.total_cmp(&probe.cursors[b].gain)).unwrap();
        assert!(probe.cursors[slot].gain > 0.01);
        let (cut, back) = (BLOCK * 20, BLOCK * 30);
        let render = |fade: f32, masked: bool| {
            let mut m = Mixer::new(bank());
            m.mask_fade = fade;
            let mut fades = Vec::new();
            let wave: Vec<f32> = (0..BLOCK * 40)
                .map(|n| {
                    if masked && n == cut {
                        m.mask = ALL_VOICES & !(1 << slot);
                    }
                    if masked && n == back {
                        m.mask = ALL_VOICES;
                    }
                    let v = m.sample(c);
                    fades.push(m.cursors[slot].fade);
                    v
                })
                .collect();
            (wave, fades)
        };
        let (full, _) = render(MASK_FADE, false);
        assert_eq!(full, render(1., false).0);
        let (hard, hard_fades) = render(1., true);
        let (soft, soft_fades) = render(MASK_FADE, true);
        assert_eq!((hard_fades[cut], hard_fades[back]), (0., 1.));
        assert!((soft_fades[cut] - (1. - MASK_FADE)).abs() < 1e-6);
        assert_eq!((soft_fades[cut + 239], soft_fades[cut + 240]), (0., 0.));
        assert!(soft_fades[back + 238] < 1. && soft_fades[back + 240] == 1.);
        // The removed voice (full − masked) at the cut and the restart.
        let removed = |w: &[f32]| full.iter().zip(w).map(|(a, b)| a - b).collect::<Vec<f32>>();
        let (hard, soft) = (removed(&hard), removed(&soft));
        let step = |d: &[f32], at: usize| (at - 4..at + 300).map(|i| (d[i] - d[i - 1]).abs()).fold(0f32, f32::max);
        let amplitude = hard[cut..back].iter().fold(0f32, |m, v| m.max(v.abs()));
        for at in [cut, back] {
            println!("mask_fade at={at} amplitude={amplitude:.4} hard_step={:.4} soft_step={:.4}", step(&hard, at), step(&soft, at));
            assert!(step(&soft, at) < 0.25 * amplitude);
        }
    }
    /// Idle on the grid for a second, then the throttle up through 3 s:
    /// no raceable car's decoder fails. A pair restart stores the raw
    /// pitch, 0.4955 for the BMW 320si at idle; the controller's input check
    /// rejected it below 0.5 and every BMW engine went silent (F516).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_loadable_engine_runs_through_the_start() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        // Every raceable car's bank loads (until F519 eleven failed: curves
        // above 1, recordings one frame short).
        // The civilian car has no carsetup row and takes the first one.
        for stem in crate::series::RACEABLE.iter().chain(&["stk", "tra"]) {
            let bank = Bank::load(std::path::Path::new(&root), &crate::car::Car::new(stem).unwrap())
                .unwrap_or_else(|e| panic!("{stem}: {e}"));
            let mut m = Mixer::new(bank);
            let mut peak = 0f32;
            for n in 0..48000 * 4 {
                let (rpm, throttle) =
                    if n < 48000 { (0.297, 0.) } else { (0.297 + (n - 48000) as f32 / (48000. * 3.) * 0.6, 1.) };
                peak = peak.max(m.sample(Control { normalized_rpm: rpm, throttle, audible: true, generation: 1, gear: 0 }).abs());
                assert!(m.failure.is_none(), "{stem} at sample {n}: {:?}", m.failure);
            }
            assert!(peak > 0.01, "{stem} silent");
        }
    }

    /// An upshift from second to third at full throttle on the Lacetti: the
    /// same samples as a held gear up to the shift, then the 451770 shift
    /// effects (RPM dip, off-load crossfade for 0.13 s, the wobble from
    /// 0.18 s) change the sound. `GRID_ENGINE_SHIFT_WAV=dir` writes both
    /// renders as 48 kHz mono 16-bit WAVs.
    /// 43C320: hbrakeoff on the first frame (43B1F0 starts released), then
    /// one sample per edge of the button; opponents play none.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_handbrake_plays_once_per_edge_for_the_player() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let bank = Bank::lacetti(&root).unwrap();
        let mech = mech_audio::Bank::load(&root, "mec_lac").unwrap();
        let control = Control { normalized_rpm: 0.3, throttle: 0., audible: true, generation: 1, gear: 1 };
        let block = |m: &mut Mixer, pulled: bool| {
            m.handbrake = pulled;
            for _ in 0..BLOCK {
                m.sample(control);
            }
            let v = m.mech.as_ref().unwrap();
            (v.playing(mech_audio::HANDBRAKE_ON), v.playing(mech_audio::HANDBRAKE_OFF))
        };
        let mut m = Mixer::new(bank.clone());
        m.mech = Some(mech_audio::Voices::new(mech.clone(), RATE));
        assert_eq!(block(&mut m, false), (false, true));
        let mut blocks = 0;
        while block(&mut m, false).1 {
            blocks += 1;
            assert!(blocks < 400, "hbrakeoff never ends");
        }
        assert_eq!(block(&mut m, true), (true, false));
        for _ in 0..400 {
            block(&mut m, true);
        }
        assert_eq!(block(&mut m, true), (false, false), "held: no retrigger");
        assert_eq!(block(&mut m, false), (false, true));
        let mut opponent = Mixer::new(bank);
        opponent.player = false;
        opponent.mech = Some(mech_audio::Voices::new(mech, RATE));
        assert_eq!(block(&mut opponent, false), (false, false));
        assert_eq!(block(&mut opponent, true), (false, false));
    }

    /// 436640: one stall when the engine falls below idle, though it stands
    /// at 0 the next frame; the starter loops until the engine runs again.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn a_stalled_engine_sounds_once_and_the_starter_until_it_runs() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let bank = Bank::lacetti(&root).unwrap();
        let idle = bank.idle / bank.maximum;
        let mech = mech_audio::Bank::load(&root, "mec_lac").unwrap();
        let mut m = Mixer::new(bank);
        m.mech = Some(mech_audio::Voices::new(mech, RATE));
        m.mech_levels = mech_audio::Levels { group_db: [0.; 5], distance: [0.; 4] };
        let block = |m: &mut Mixer, rpm: f32, starter: bool| {
            m.starter = starter;
            let control = Control { normalized_rpm: rpm, throttle: 0., audible: true, generation: 1, gear: 1 };
            let peak = (0..BLOCK).map(|_| m.sample(control).abs()).fold(0f32, f32::max);
            let v = m.mech.as_ref().unwrap();
            (v.playing(mech_audio::STALL), v.playing(mech_audio::START), peak)
        };
        // A car placed with its engine at rest has not stalled.
        let (stall, start, _) = block(&mut m, 0., false);
        assert!(!stall && !start);
        for _ in 0..40 {
            let (stall, start, _) = block(&mut m, idle * 1.01, false);
            assert!(!stall && !start, "idling is no stall");
        }
        assert!(block(&mut m, idle * 0.9, false).0);
        // The stopped engine's loops are silent after 10 ms; the stall is not.
        let mut blocks = 0;
        let mut peak = 0f32;
        loop {
            let (stall, _, p) = block(&mut m, 0., false);
            blocks += 1;
            if !stall {
                break;
            }
            peak = peak.max(p);
            assert!(blocks < 600, "stall never ends");
        }
        assert!(blocks > 30 && peak > 0.01, "blocks {blocks} peak {peak}");
        for _ in 0..600 {
            assert!(!block(&mut m, 0., false).0, "held below idle: no retrigger");
        }
        for _ in 0..200 {
            assert!(block(&mut m, idle * 0.5, true).1, "the starter keeps turning");
        }
        let (stall, start, _) = block(&mut m, idle * 1.01, true);
        assert!(!stall && !start, "the engine runs");
        assert!(block(&mut m, idle * 0.9, false).0, "the next stall sounds again");
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn an_upshift_changes_the_lacetti_only_from_the_shift() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let bank = Bank::lacetti(std::path::Path::new(&root)).unwrap();
        let render = |shift: bool| {
            let mut m = Mixer::new(bank.clone());
            (0..48000 * 2)
                .map(|n| {
                    let after = n >= 48000;
                    let gear = if after && shift { 3 } else { 2 };
                    let rpm = if after && shift { 0.55 } else { 0.7 };
                    let v = m.sample(Control { normalized_rpm: rpm, throttle: 1., audible: true, generation: 1, gear });
                    assert!(m.failure.is_none(), "{:?}", m.failure);
                    v
                })
                .collect::<Vec<f32>>()
        };
        let (held, shifted) = (render(false), render(true));
        assert_eq!(held[..48000], shifted[..48000]);
        let rms = |x: &[f32]| (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
        for k in 0..20 {
            let w = 48000 + k * 2400..48000 + (k + 1) * 2400;
            println!(
                "engine_shift lacetti ms={}..{} held_rms={:.4} shifted_rms={:.4}",
                k * 50,
                (k + 1) * 50,
                rms(&held[w.clone()]),
                rms(&shifted[w])
            );
        }
        assert_ne!(held[48000..48000 + 4800], shifted[48000..48000 + 4800]);
        if let Some(dir) = std::env::var_os("GRID_ENGINE_SHIFT_WAV") {
            for (name, pcm) in [("held", &held), ("upshift", &shifted)] {
                let mut bytes = Vec::new();
                let data = (pcm.len() * 2) as u32;
                bytes.extend_from_slice(b"RIFF");
                bytes.extend_from_slice(&(data + 36).to_le_bytes());
                bytes.extend_from_slice(b"WAVEfmt ");
                for v in [16u32, 1 | (1 << 16), 48000, 96000, 2 | (16 << 16)] {
                    bytes.extend_from_slice(&v.to_le_bytes());
                }
                bytes.extend_from_slice(b"data");
                bytes.extend_from_slice(&data.to_le_bytes());
                for v in pcm.iter() {
                    bytes.extend_from_slice(&((v.clamp(-1., 1.) * 32767.).round() as i16).to_le_bytes());
                }
                std::fs::write(std::path::Path::new(&dir).join(format!("lacetti-{name}.wav")), bytes).unwrap();
            }
        }
    }
}
