//! Audio thread receives coherent, read-only presentation telemetry.
use bevy::{
    audio::AddAudioSource,
    prelude::*,
};
use grid_tools::{
    audio_mix::{self, Camera, Table},
    audio_pacing::Paced,
    engine_audio::{Control, RATE},
    engine_audio_continuous::{ALL_VOICES, Bank as EngineBank, CHASE_BUS_DB, Mixer},
    engine_audio_whine::{self, Whine},
    mech_audio,
};
use super::stereo::{Pan, Rate, Spread};
use super::voice_pool::{self, Kind, VoicePool};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicI32, AtomicU16, AtomicU32, AtomicU64, Ordering},
    },
    time::Duration,
};

#[derive(Resource)]
pub(crate) struct EngineSound {
    /// Packed controls and the whine, one per vehicle tick (`audio_pacing`).
    mailbox: Mailbox,
    /// The last player control pushed (with the opponents' audibility,
    /// `pushed_key`), and the tick last published.
    pushed: Option<u64>,
    ticked: Option<(u64, u64)>,
    /// Engine/exhaust group levels in dB for the audio thread (`pack_bus`).
    bus: Arc<AtomicU64>,
    /// The player's mechanical-sound levels (clunk, backfire, turbo, whine).
    mech: MechBus,
    /// Each car's gear whine (4518E0), run once per vehicle tick; index 0 is
    /// the player, then the opponents by car index.
    whines: Vec<CarWhine>,
    /// The original group mix (`audio/GroupModeVolumes.bin`).
    pub(crate) table: Option<Arc<Table>>,
    failure: Arc<AtomicU32>,
    bank: Option<Arc<EngineBank>>,
    /// One bank per field car model (`Field::models`); the player's is 0.
    /// `None` where the model's bank failed to load: that car is silent.
    banks: Vec<Option<Arc<EngineBank>>>,
    pub(crate) muted: bool,
    /// The replay level in dB (0x4430C0's +0x38C), added to the car groups
    /// while a replay is shown.
    replay_db: f32,
    /// Each car's gear whine while a replay is shown, run once per crossed
    /// replay tick on its replayed words (`replay::ReplayedWords`).
    replay_whines: Vec<CarWhine>,
    /// The channel gains of the player's emitters ([`Places`]), heard by the Car listener.
    pans: Places,
    /// The player's engine voices in the shared voice pool.
    pool: Arc<PoolLink>,
}
impl EngineSound {
    pub(crate) fn new(bank: Arc<EngineBank>) -> Self {
        Self::with_models(vec![Some(bank)])
    }
    pub(crate) fn with_models(banks: Vec<Option<Arc<EngineBank>>>) -> Self {
        Self {
            mailbox: mailbox(),
            pushed: None,
            ticked: None,
            bus: Arc::new(AtomicU64::new(pack_bus(CHASE_BUS_DB))),
            mech: mech_bus(),
            whines: Vec::new(),
            table: None,
            failure: Arc::new(AtomicU32::new(0)),
            bank: banks.first().cloned().flatten(),
            banks,
            muted: false,
            replay_db: 0.,
            replay_whines: Vec::new(),
            pans: centred(),
            pool: PoolLink::new(),
        }
    }
    /// The replay level in dB (0 without a replay); the tyre and collision
    /// sounds add it to their groups too (0x4430C0 sets groups 0..7).
    pub(crate) fn replay_db(&self) -> f32 {
        self.replay_db
    }
    pub(crate) fn control(&self, driving: &super::Driving) -> Control {
        vehicle_control(
            &driving.runtime,
            !self.muted && !driving.paused && driving.failure.is_none(),
            driving.segment as u32,
        )
    }
}
/// The player's mechanical-sound levels for the audio thread
/// (`mech_audio::Levels::to_bits`).
type MechBus = Arc<[AtomicU32; 9]>;
fn mech_bus() -> MechBus {
    Arc::new(mech_audio::Levels::SILENT.to_bits().map(AtomicU32::new))
}
/// One car's whine model, its segment, and its last voice
/// (`engine_audio_whine::Voice::pack`, 0 for none).
#[derive(Default)]
struct CarWhine {
    model: Option<(u64, Whine)>,
    word: u64,
}
impl CarWhine {
    /// 4518E0 for one tick of the car's `words`; a new segment starts over.
    fn tick(&mut self, settings: Option<&engine_audio_whine::Settings>, segment: u64, seed: u32, words: &[u32]) {
        let Some(settings) = settings else {
            self.word = 0;
            return;
        };
        if self.model.as_ref().is_none_or(|(s, _)| *s != segment) {
            self.model = Some((segment, Whine::new(settings.clone(), seed)));
        }
        if let Some((_, whine)) = &mut self.model {
            self.word = engine_audio_whine::Voice::pack(whine.frame(0.016, engine_audio_whine::Input::vehicle(words)));
        }
    }
}
/// Tick-paced packed controls shared with one engine decoder, each with
/// the whine's voice (`engine_audio_whine::Voice::pack`, 0 for none).
type Mailbox = Arc<Mutex<Paced<[u64; 2]>>>;
fn mailbox() -> Mailbox {
    Arc::new(Mutex::new(Paced::new([0; 2])))
}
fn push(mailbox: &Mailbox, control: Control) {
    send(mailbox, control, 0);
}
/// The mechanical word: the whine's voice (bits 0..56), the damage level of
/// component 1 in 63rds (56..62, vehicle +0xCDF4, 44D840's input), the
/// starter (62, +0x1860, 436640's) and the handbrake button (63, +0xE38,
/// 43C320's).
const HANDBRAKE_BIT: u64 = 1 << 63;
const STARTER_BIT: u64 = 1 << 62;
const DAMAGE_SHIFT: u32 = 56;
/// The damage level of component 1 in 63rds.
pub(crate) fn turbo_damage(words: &[u32]) -> u8 {
    let damage = words.get(0xcdf4 / 4).map_or(0., |w| f32::from_bits(*w));
    (damage.clamp(0., 1.) * 63.).round() as u8
}
fn mech_bits(words: &[u32]) -> u64 {
    let byte = |at: usize, bit: u64| if words.get(at / 4).is_some_and(|w| w & 255 != 0) { bit } else { 0 };
    byte(0xe38, HANDBRAKE_BIT) | byte(0x1860, STARTER_BIT) | u64::from(turbo_damage(words)) << DAMAGE_SHIFT
}
fn send(mailbox: &Mailbox, control: Control, whine: u64) {
    if let Ok(mut m) = mailbox.lock() {
        m.push([control.pack(), whine]);
    }
}
/// One opponent's engine voice set (car index in the shared world).
#[derive(Component)]
pub(crate) struct OpponentEngine {
    car: usize,
    mailbox: Mailbox,
    bus: Arc<AtomicU64>,
    /// Its mechanical-sound levels: the AI group at its own emitters.
    mech: MechBus,
    model: usize,
    /// Heard from the camera (the AI group's listener, 433AA0).
    pans: Places,
    /// Its Doppler factor from the camera (Doppler property 1 for AI cars, 0x42EEDB).
    doppler: Rate,
    /// This car's own decoder failure: its mixer stays silent until the
    /// next reset, the other engines play on.
    failure: Arc<AtomicU32>,
    /// Its engine voices' Treble filter (41DE10: AI cars only).
    treble: Arc<AtomicU32>,
    /// Its engine voices in the shared voice pool.
    pool: Arc<PoolLink>,
}
/// audioVarieties presets `Engine`/`Exhaust`: min/max distance in metres.
const ENGINE_DISTANCE: (f32, f32) = (10., 175.);

pub(crate) fn pack_bus(db: [f32; 2]) -> u64 {
    u64::from(db[0].to_bits()) | (u64::from(db[1].to_bits()) << 32)
}
fn unpack_bus(word: u64) -> [f32; 2] {
    [
        f32::from_bits(word as u32),
        f32::from_bits((word >> 32) as u32),
    ]
}
/// Engine and exhaust group levels of one car: the group mix of its groups
/// (Engine/Exhaust for the player, AI for opponents, 4223D0) plus each
/// emitter's distance term (A23B70); `-inf` beyond the maximum distance.
pub(crate) fn bus_levels(
    table: Option<&Table>,
    modes: &audio_mix::ModeMix,
    camera: Camera,
    groups: [usize; 2],
    trim: f32,
    distances: [f32; 2],
) -> [f32; 2] {
    std::array::from_fn(|k| {
        let mix = table.map_or(CHASE_BUS_DB[k], |t| {
            modes.group_db(t, camera, groups[k], 0.)
        }) + trim;
        audio_mix::distance_db(distances[k], ENGINE_DISTANCE.0, ENGINE_DISTANCE.1)
            .map_or(f32::NEG_INFINITY, |d| mix + d)
    })
}

/// The pans of a car's GearBox, Exhaust, EngineBay and Cockpit (`mech_audio`'s emitter indices).
type Places = [Pan; 4];
fn centred() -> Places {
    std::array::from_fn(|_| Pan::centre())
}
/// Sets a car's pans from its emitters' gains. The original gives OpenAL every voice at its own
/// emitter. In stereo they all keep the mix of engine and exhaust by level (`mixed`), the sound the
/// owner accepted; elsewhere each has its own place.
fn place(pans: &Places, gains: [super::voice_out::Gains; 4], mixed: impl FnOnce() -> super::voice_out::Gains) {
    let mixed = (super::voice_out::layout() == grid_tools::speaker_pan::Layout::Stereo).then(mixed);
    for (pan, gains) in pans.iter().zip(gains) {
        pan.set(mixed.unwrap_or(gains));
    }
}

#[derive(Asset, TypePath)]
pub(crate) struct EngineSource {
    bank: Arc<EngineBank>,
    mailbox: Mailbox,
    bus: Arc<AtomicU64>,
    failure: Arc<AtomicU32>,
    pans: Places,
    /// The car's Doppler factor; `None` for the player's car, whose engine voices have
    /// Doppler 0 outside the detached cameras (0x42EEDB), which the port does not have.
    doppler: Option<Rate>,
    /// The car's mechanical-sound levels (`mech_audio::Levels::to_bits`);
    /// `None` when its model has no mec bank.
    mech: Option<MechBus>,
    /// The player's car (`Mixer::player`): clunk, turbo, focused backfire.
    player: bool,
    /// Its engine's pitch offset (`Mixer::detune`).
    detune: f32,
    /// Its engine voices' AL_LOWPASS_GAINHF (f32 bits; `audio_mix::treble_gain_hf`).
    treble: Arc<AtomicU32>,
    /// Its twelve voices in the shared voice pool.
    pool: Arc<PoolLink>,
}
/// GAINHF 1: no Treble filtering (the player's car in every driving view, 41DE10).
fn unfiltered() -> Arc<AtomicU32> {
    Arc::new(AtomicU32::new(1f32.to_bits()))
}
/// One car's twelve engine voices in the shared voice pool (`voice_pool`,
/// docs/AUDIO_RESEARCH.md §45): the decoder publishes each voice's full level
/// in millibels (the pool's rank, +0x70), and the pool's verdicts come back as
/// the mixer's mask. The engine keeps all twelve voices while the car exists
/// and restarts a lost one every tick (436F90), so each is held every frame.
pub(crate) struct PoolLink {
    levels: [AtomicI32; 12],
    mask: AtomicU16,
}
impl PoolLink {
    fn new() -> Arc<Self> {
        let silent = grid_tools::voice_pool::rank(f32::NEG_INFINITY);
        Arc::new(Self { levels: std::array::from_fn(|_| AtomicI32::new(silent)), mask: AtomicU16::new(ALL_VOICES) })
    }
    /// Holds car `car`'s voices at `priority` in its engine and exhaust groups
    /// and passes the pool's last verdicts to its decoder.
    fn hold(&self, pool: &mut VoicePool, car: usize, priority: u8, groups: [usize; 2]) {
        let mut mask = 0;
        for (slot, level) in self.levels.iter().enumerate() {
            let key = voice_pool::key(Kind::Engine, car, slot as u64);
            let level_db = level.load(Ordering::Relaxed) as f32 / 1000.;
            pool.hold(key, priority, groups[slot / 3 % 2] as u8, level_db);
            if pool.allowed(key) {
                mask |= 1 << slot;
            }
        }
        self.mask.store(mask, Ordering::Relaxed);
    }
}
pub(crate) struct Decoder {
    mixer: Mixer,
    mailbox: Mailbox,
    bus: Arc<AtomicU64>,
    mech: Option<MechBus>,
    control: Control,
    count: usize,
    failure: Arc<AtomicU32>,
    reported_failure: bool,
    treble: Arc<AtomicU32>,
    pool: Arc<PoolLink>,
    /// The mixer's clipped samples at the last GRID_AUDIO_TRACE report.
    reported_clips: u64,
}
impl Iterator for Decoder {
    /// Each emitter's sample ([`Places`]).
    type Item = [f32; 4];
    fn next(&mut self) -> Option<[f32; 4]> {
        // RPM and throttle advance one vehicle tick per 16 ms block, so a
        // slow frame's ticks are not collapsed into one step; audibility and
        // the reset generation follow the newest control within 64 samples.
        let block = self.mixer.block_due();
        if (block || self.count.is_multiple_of(64))
            && let Ok(mut mailbox) = self.mailbox.try_lock()
        {
            let generation = self.control.generation;
            let latest = Control::unpack(mailbox.latest()[0]);
            if block || latest.generation != generation {
                let [next, whine] = mailbox.take();
                let next = Control::unpack(next);
                self.mixer.whine = engine_audio_whine::Voice::unpack(whine);
                self.mixer.handbrake = whine & HANDBRAKE_BIT != 0;
                self.mixer.starter = whine & STARTER_BIT != 0;
                self.mixer.damage = (whine >> DAMAGE_SHIFT & 63) as f32 / 63.;
                self.control.normalized_rpm = next.normalized_rpm;
                self.control.throttle = next.throttle;
                self.control.gear = next.gear;
            }
            self.control.audible = latest.audible;
            self.control.generation = latest.generation;
            if generation != self.control.generation {
                self.reported_failure = false;
            }
        }
        if self.count.is_multiple_of(64) {
            self.mixer.bus_db = unpack_bus(self.bus.load(Ordering::Relaxed));
            if let Some(mech) = &self.mech {
                self.mixer.mech_levels = mech_audio::Levels::from_bits(mech.each_ref().map(|a| a.load(Ordering::Relaxed)));
            }
            // Its own Treble plus the Main filter group's (0x43E200): GAINHF values multiply.
            let group = super::voice_out::group_gain_hf(super::voice_out::FilterGroup::Main);
            self.mixer.set_treble(f32::from_bits(self.treble.load(Ordering::Relaxed)) * group, RATE as f32);
            if ListenerTrace::enabled() && self.count.is_multiple_of(5 * RATE as usize) {
                let clipped = self.mixer.diagnostics.clipped_samples;
                if clipped > self.reported_clips {
                    println!("audio_engine_clip version=1 player={} clipped={}", self.mixer.player, clipped - self.reported_clips);
                }
                self.reported_clips = clipped;
            }
            self.mixer.mask = self.pool.mask.load(Ordering::Relaxed);
            for (rank, level) in self.pool.levels.iter().zip(self.mixer.levels) {
                rank.store(grid_tools::voice_pool::rank(level), Ordering::Relaxed);
            }
        }
        self.count = self.count.wrapping_add(1);
        let value = self.mixer.places(self.control);
        if let Some(error) = self.mixer.failure
            && !self.reported_failure
        {
            // The reason, once per failure (the audio thread; the main
            // thread's decoder_failed line follows).
            eprintln!(
                "engine_audio version=2 event=decoder_error error=\"{error}\" normalized_rpm={} throttle={} generation={}",
                self.control.normalized_rpm, self.control.throttle, self.control.generation
            );
            self.failure.store(1, Ordering::Relaxed);
            self.reported_failure = true;
        }
        Some(value)
    }
}
#[cfg(test)]
impl Decoder {
    /// The mixer's failure (the race-start mix test, main.rs).
    pub(crate) fn failure(&self) -> Option<&'static str> {
        self.mixer.failure
    }
}
/// An extra engine voice outside the ECS (the race-start mix test, main.rs):
/// its decoder, a control push per vehicle tick, and its group levels.
#[cfg(test)]
pub(crate) struct TestVoice {
    pub(crate) decoder: Spread<Decoder, 4>,
    mailbox: Mailbox,
    bus: Arc<AtomicU64>,
}
#[cfg(test)]
impl TestVoice {
    pub(crate) fn new(bank: Arc<EngineBank>, pan: Pan) -> Self {
        let source = EngineSource {
            bank,
            mailbox: mailbox(),
            bus: Arc::new(AtomicU64::new(pack_bus([f32::NEG_INFINITY; 2]))),
            failure: Arc::new(AtomicU32::new(0)),
            pans: std::array::from_fn(|_| pan.clone()),
            doppler: None,
            mech: None,
            player: false,
            detune: 0.,
            treble: unfiltered(),
            pool: PoolLink::new(),
        };
        Self { decoder: source.decoder(), mailbox: source.mailbox, bus: source.bus }
    }
    pub(crate) fn push(&self, control: Control) {
        push(&self.mailbox, control);
    }
    pub(crate) fn set_bus(&self, db: [f32; 2]) {
        self.bus.store(pack_bus(db), Ordering::Relaxed);
    }
}
#[cfg(test)]
impl EngineSound {
    /// The player's published engine and exhaust group levels in dB.
    pub(crate) fn bus_db(&self) -> [f32; 2] {
        unpack_bus(self.bus.load(Ordering::Relaxed))
    }
}
impl Decodable for EngineSource {
    type Decoder = Spread<Decoder, 4>;
    fn decoder(&self) -> Spread<Decoder, 4> {
        let decoder = Decoder {
                mixer: {
                    let mut mixer = Mixer::new(self.bank.clone());
                    mixer.player = self.player;
                    mixer.detune = self.detune;
                    mixer.mask_fade = voice_pool::mask_fade();
                    if self.mech.is_some() {
                        mixer.mech = self.bank.mech.clone().map(|m| mech_audio::Voices::new(m, RATE));
                    }
                    mixer
                },
                mailbox: self.mailbox.clone(),
                bus: self.bus.clone(),
                mech: self.mech.clone(),
                control: Control::default(),
                count: 0,
                failure: self.failure.clone(),
                reported_failure: false,
                treble: self.treble.clone(),
                pool: self.pool.clone(),
                reported_clips: 0,
            };
        match &self.doppler {
            Some(doppler) => Spread::with_doppler(decoder, self.pans.clone(), RATE, doppler.clone()),
            None => Spread::new(decoder, self.pans.clone(), RATE),
        }
    }
}
/// A car's engine control after its tick: a wrecked car has no throttle.
pub(crate) fn vehicle_control(car: &grid_tools::source_vehicle::Runtime, audible: bool, generation: u32) -> Control {
    let vehicle = &car.state.car.owner.vehicle;
    let throttle = if car.wrecked() { 0. } else { Control::applied_throttle(vehicle) };
    Control::vehicle(vehicle, throttle, audible, generation)
}

/// One bank per field car model, the player's first. A model whose bank
/// fails to load is `None` and logged: that car is silent, the others play.
pub(crate) fn load_banks(root: &std::path::Path, models: &[grid_tools::car::Car]) -> Vec<Option<Arc<EngineBank>>> {
    models
        .iter()
        .map(|m| match EngineBank::load(root, m) {
            Ok(mut bank) => {
                // Each car's mechanical sounds come from its carsetup MechBank
                // (the clunk and turbo of the player only, `Mixer::player`).
                match engine_audio_whine::Settings::load(root, m) {
                    Ok(whine) => Arc::get_mut(&mut bank).unwrap().whine = Some(whine),
                    Err(error) => {
                        warn!("Gear whine of {} unavailable: {error}", m.stem());
                        eprintln!("engine_audio version=2 event=whine_failed car={} error=\"{error}\"", m.stem());
                    }
                }
                match mech_audio::Bank::load(root, &bank.mechanics_bank) {
                    Ok(mech) => Arc::get_mut(&mut bank).unwrap().mech = Some(mech),
                    Err(error) => {
                        warn!("Mechanical sounds of {} unavailable: {error}", m.stem());
                        eprintln!("engine_audio version=2 event=mech_bank_failed car={} error=\"{error}\"", m.stem());
                    }
                }
                Some(bank)
            }
            Err(error) => {
                warn!("Engine audio of {} unavailable; that car is silent: {error}", m.stem());
                eprintln!("engine_audio version=2 event=bank_failed car={} error=\"{error}\"", m.stem());
                None
            }
        })
        .collect()
}
/// `banks` holds one bank per field car model, the player's first; a model
/// whose bank failed to load (`None`) is silent, the others play.
pub(crate) fn install(app: &mut App, banks: Vec<Option<Arc<EngineBank>>>, table: Option<Arc<Table>>) {
    app.add_audio_source::<EngineSource>();
    install_systems(app, banks, table);
}
/// `install` without the device playback: the race-start mix test
/// (main.rs) registers the asset and pulls the decoders itself.
pub(crate) fn install_systems(app: &mut App, banks: Vec<Option<Arc<EngineBank>>>, table: Option<Arc<Table>>) {
    let mut sound = EngineSound::with_models(banks);
    sound.table = table;
    voice_pool::install(app);
    app.insert_resource(sound)
        .init_resource::<AudioMode>()
        .init_resource::<ListenerMotion>()
        .add_systems(Startup, start)
        .add_systems(FixedUpdate, publish.after(super::drive_tick))
        .add_systems(
            Update,
            (listener_motion, mix_mode, update).chain().in_set(Hear).after(super::drive_present).after(super::replay::control),
        );
    order_hearing(app);
}
/// The Update systems that place the viewer camera for this frame: the live shot
/// (`drive_present`) and a replay's shot over it (`replay::frame_camera`).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct PlaceView;
/// The Update systems that hear from the viewer camera (`Listening`): after [`PlaceView`]. One
/// that ran between the live shot and a replay's shot heard the replay from the live camera,
/// where the live car stopped, so the replayed player engine fell past its cut distance and
/// went silent at each replay loop (F1378).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Hear;
/// Orders [`Hear`] after [`PlaceView`]; every plugin with a [`Hear`] system calls it.
pub(crate) fn order_hearing(app: &mut App) {
    app.configure_sets(Update, Hear.after(PlaceView));
}
/// The camera listener's motion (0x43F570): the camera's displacement over the frame divided
/// by the frame time, kept only below `audio_mix::LISTENER_JUMP` (8 m).
#[derive(Resource, Default)]
pub(crate) struct ListenerMotion {
    last: Option<Vec3>,
    pub(crate) velocity: Vec3,
}
fn listener_motion(
    time: Res<Time>,
    mut motion: ResMut<ListenerMotion>,
    listener: Query<&Transform, With<super::ViewerCamera>>,
) {
    let Ok(at) = listener.single().map(|t| camera_pose(t).1) else { return };
    let dt = time.delta_secs();
    let moved = motion.last.map_or(Vec3::ZERO, |last| at - last);
    motion.velocity = if dt > 0. && moved.length() < audio_mix::LISTENER_JUMP { moved / dt } else { Vec3::ZERO };
    motion.last = Some(at);
}

/// The camera as drawn this frame: the [`PlaceView`] systems write the root ViewerCamera's
/// `Transform` before the [`Hear`] systems run, while its `GlobalTransform` is propagated only
/// in PostUpdate and still holds the previous frame (row 154).
fn camera_pose(transform: &Transform) -> (Quat, Vec3) {
    (transform.rotation, transform.translation)
}

/// The frame time, the listener trace and the one-time output log for `update`.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct TraceFrame<'w, 's> {
    time: Res<'w, Time>,
    trace: Local<'s, ListenerTrace>,
    started: Local<'s, bool>,
}

/// GRID_AUDIO_TRACE=1 (developer switch): every 300 frames one `audio_listener` line with
/// the frame time, the camera listener's speed and how much it and the nearest opponent's
/// Doppler factor change from one frame to the next (row 154).
#[derive(Default)]
pub(crate) struct ListenerTrace {
    dt: Vec<f32>,
    speed: Vec<f32>,
    speed_step: Vec<f32>,
    doppler_step: Vec<f32>,
    last: Option<(f32, Option<(usize, f32)>)>,
}
impl ListenerTrace {
    pub(crate) fn enabled() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| crate::dev::var("GRID_AUDIO_TRACE").is_ok_and(|v| v == "1"))
    }
    /// One frame: its time, the listener's speed and the nearest opponent (car, factor).
    pub(crate) fn frame(&mut self, dt: f32, speed: f32, nearest: Option<(usize, f32)>) {
        if let Some((last_speed, last_near)) = self.last {
            self.speed_step.push((speed - last_speed).abs());
            if let (Some((a, f)), Some((b, g))) = (last_near, nearest)
                && a == b
            {
                self.doppler_step.push((g - f).abs());
            }
        }
        self.last = Some((speed, nearest));
        self.dt.push(dt * 1e3);
        self.speed.push(speed);
        if self.dt.len() >= 300 {
            let q = |v: &mut Vec<f32>, p: f32| {
                v.sort_by(f32::total_cmp);
                v.get(((v.len() as f32 - 1.) * p).round() as usize).copied().unwrap_or(0.)
            };
            let mean = self.speed.iter().sum::<f32>() / self.speed.len() as f32;
            log_line!(
                "audio_listener version=1 frames={} dt_ms_p50={:.2} dt_ms_max={:.2} speed_mean={:.2} speed_step_p95={:.3} speed_step_max={:.3} doppler_steps={} doppler_step_p95={:.4} doppler_step_max={:.4}",
                self.dt.len(),
                q(&mut self.dt, 0.5),
                q(&mut self.dt, 1.),
                mean,
                q(&mut self.speed_step, 0.95),
                q(&mut self.speed_step, 1.),
                self.doppler_step.len(),
                q(&mut self.doppler_step, 0.95),
                q(&mut self.doppler_step, 1.),
            );
            let last = self.last;
            *self = Self { last, ..Self::default() };
        }
    }
}
/// The mix mode (411C10/427ED0, `audio_mix::ModeMix`) shared by the car,
/// collision and HUD sounds; behind a lock so the collision tick can switch
/// to Crashed while it reads the levels.
#[derive(Resource, Default)]
pub(crate) struct AudioMode(pub(crate) Mutex<audio_mix::ModeMix>);
/// The race flow's `StateAudioSetState` (docs/AUDIO_RESEARCH.md §13):
/// StartLine through the start sequence (also after a restart), Normal from
/// the green light (`set_audio_normal_start_race`), EndOfRace on the results
/// screen (`c_post_set_audio_endofrace`, the parent of
/// `results_show_screen`). Free practice has no start sequence and stays
/// Normal. Like the flow's states, a mode is set when the flow changes, so a
/// Crashed in between (collision_sound) returns by itself. Pause keeps its
/// existing silence.
/// The state flow's `StateAudioSetState` modes (docs/AUDIO_RESEARCH.md §13, §33;
/// `flow.bin`): the pause menu is Paused (`c_pause_set_audio_paused`), a replay from it plays in
/// Normal (ReplayStateChange 0x431470 → 0x429640: playing, also fast or backwards, sets Normal;
/// paused, scrubbed or in slow motion it is PausedReplay), and leaving the pause
/// sets Normal (`c_pause_set_audio_normal`), even during the start
/// lights; a restart returns to StartLine. The post-race stats are Intro
/// (`c_post_set_audio_intro`), the results EndOfRace, a replay from the results Normal
/// (`c_post_set_audio_normal`). The in-race terminal-damage replay changes nothing. A race's
/// grid intro is Intro and a scripted intro Normal (`race_start::intro_audio_mode`), and the
/// screen darkens in Transition when a results board or the replay after the race is left (row 215).
#[allow(clippy::too_many_arguments)]
pub(crate) fn mix_mode(
    mode: Res<AudioMode>,
    sound: Res<EngineSound>,
    trial: Option<Res<super::time_trial::Trial>>,
    post: Option<Res<super::post_race::PostRace>>,
    pause: Option<Res<super::pause_menu::PauseMenu>>,
    replay: Option<Res<super::replay::Replay>>,
    driving: Option<Res<super::Driving>>,
    (presentation, fade): (Option<Res<super::race_start::Presentation>>, Option<Res<super::transition::Fade>>),
    time: Res<Time<Real>>,
    mut flow: Local<Option<usize>>,
    mut resumed: Local<Option<u64>>,
) {
    use super::post_race::{Return, Stage};
    use super::replay::Origin;
    let start_line = trial
        .as_ref()
        .is_some_and(|t| matches!(t.state.phase(), grid_tools::time_trial::Phase::Countdown(_)));
    let stage = post.as_ref().map(|p| p.stage);
    let results = matches!(stage, Some(Stage::Results | Stage::Confirm(_, Return::Results)));
    let session = replay.as_ref().and_then(|r| r.session.as_ref());
    let origin = session.map(|s| s.origin);
    let paused = pause.as_ref().is_some_and(|p| p.open) || origin == Some(Origin::PauseMenu);
    let segment = driving.as_ref().map_or(0, |d| d.segment);
    // A pause left during the start lights keeps Normal until the lights end or a restart
    // (a new segment) runs the pre-race again.
    if paused && start_line {
        *resumed = Some(segment);
    } else if !start_line || *resumed != Some(segment) {
        *resumed = None;
    }
    let next = if matches!(origin, Some(Origin::PauseMenu | Origin::Results | Origin::Saved)) {
        audio_mix::NORMAL
    } else if paused {
        audio_mix::PAUSED
    } else if stage == Some(Stage::Tree) {
        // `c_small_ko_tree_audio_fade`.
        audio_mix::PAUSED_REPLAY
    } else if matches!(stage, Some(Stage::Stats | Stage::DriftScene)) {
        audio_mix::INTRO
    } else if results {
        audio_mix::END_OF_RACE
    } else if let Some(intro) = presentation.as_ref().and_then(|p| p.intro_audio_mode()) {
        intro
    } else if start_line && resumed.is_none() {
        audio_mix::START_LINE
    } else {
        audio_mix::NORMAL
    };
    let wound = session.is_some_and(|s| !s.terminal && s.wound());
    let next = if wound { audio_mix::PAUSED_REPLAY } else { next };
    let next = match (&fade, &post, session) {
        (Some(fade), _, Some(session)) if fade.darkens() && session.leaving() => audio_mix::TRANSITION,
        // After a head-to-head the replay leads out of the event.
        (Some(fade), Some(post), None) if fade.leaving() && post.stage == Stage::FinishReplay => audio_mix::TRANSITION,
        (Some(fade), Some(post), None) if fade.darkens() => post.darken_mode().unwrap_or(next),
        _ => next,
    };
    let Ok(mut mix) = mode.0.lock() else { return };
    if *flow != Some(next) {
        *flow = Some(next);
        if next != mix.mode() {
            mix.set(next);
            log_line!("audio_mode version=1 event=set mode={}", audio_mix::MODE_NAMES[next]);
        }
    }
    if let Some(table) = sound.table.as_deref() {
        mix.advance(table, time.delta_secs());
    }
}
fn start(
    mut commands: Commands,
    sound: Res<EngineSound>,
    mut assets: ResMut<Assets<EngineSource>>,
    driving: Option<Res<super::Driving>>,
    field: Option<Res<super::Field>>,
) {
    // The player's engine and exhaust (EngineBay (0,0,4), Exhaust (0,0,-4)
    // in the car) are heard by the Car listener 43F7A0 (`update` sets the pan).
    if let Some(bank) = sound.bank.clone() {
        let handle = assets.add(EngineSource {
            bank,
            mailbox: sound.mailbox.clone(),
            bus: sound.bus.clone(),
            failure: sound.failure.clone(),
            pans: sound.pans.clone(),
            doppler: None,
            mech: Some(sound.mech.clone()),
            player: true,
            detune: 0.,
            treble: unfiltered(),
            pool: sound.pool.clone(),
        });
        commands.spawn(AudioPlayer(handle));
    }
    let cars = driving
        .as_ref()
        .and_then(|d| d.opponents.as_ref())
        .map_or(0, |o| o.multi.cars.len());
    for car in 1..cars {
        let mailbox = mailbox();
        let bus = Arc::new(AtomicU64::new(pack_bus([f32::NEG_INFINITY; 2])));
        // Each opponent sounds like its own car model.
        let model = field
            .as_ref()
            .and_then(|f| f.car_model.get(car).copied())
            .filter(|&m| m < sound.banks.len())
            .unwrap_or(0);
        let Some(bank) = sound.banks[model].clone() else {
            continue;
        };
        let pans = centred();
        let doppler = Rate::unit();
        let failure = Arc::new(AtomicU32::new(0));
        let treble = unfiltered();
        // Its backfire and gear whine (451260, 4518E0) from its own mec bank.
        let mech = mech_bus();
        let pool = PoolLink::new();
        let handle = assets.add(EngineSource {
            mech: bank.mech.is_some().then(|| mech.clone()),
            bank,
            mailbox: mailbox.clone(),
            bus: bus.clone(),
            failure: failure.clone(),
            pans: pans.clone(),
            doppler: Some(doppler.clone()),
            player: false,
            detune: grid_tools::engine_audio_continuous::ai_detune(car),
            treble: treble.clone(),
            pool: pool.clone(),
        });
        // Played once, as the player's engine: the decoder never ends. LOOP
        // wraps it in rodio's `repeat_infinite`, which keeps every sample
        // played since the start to replay it (F482 memory growth).
        commands.spawn((
            AudioPlayer(handle),
            PlaybackSettings::ONCE,
            OpponentEngine {
                car,
                mailbox,
                bus,
                mech,
                model,
                pans,
                doppler,
                failure,
                treble,
                pool,
            },
        ));
    }
    if cars > 1 {
        println!(
            "engine_audio version=3 event=opponents count={} group=AI distance_m={}..{} law=floor*((d-min)/(max-min))^2",
            cars - 1,
            ENGINE_DISTANCE.0,
            ENGINE_DISTANCE.1
        );
    }
    println!(
        "engine_audio version=2 event=queued rate={RATE} layers=dn_en,up_en,up_en_load,dn_ex,up_ex,up_ex_load voices=12 mixer=continuous_pair_scheduler fidelity=experimental mute_key=M"
    );
}
/// What the audio mix reads from the presentation: the event, the pause
/// menu (Effects Volume), the shown view and the listener.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Listening<'w, 's> {
    pub(crate) trial: Option<Res<'w, super::time_trial::Trial>>,
    menu: Option<Res<'w, super::pause_menu::PauseMenu>>,
    cameras: Option<Res<'w, super::camera::Cameras>>,
    mode: Option<Res<'w, AudioMode>>,
    motion: Option<Res<'w, ListenerMotion>>,
    listener: Query<'w, 's, &'static Transform, With<super::ViewerCamera>>,
    replay: Option<Res<'w, super::replay::Replay>>,
    hold: Option<Res<'w, super::pipeline_warmup::StartHold>>,
}
impl Listening<'_, '_> {
    /// Effects Volume as a group trim in dB (4124A0), not a linear gain.
    pub(crate) fn trim(&self) -> f32 {
        audio_mix::slider_db(self.menu.as_ref().map_or(1., |m| m.values.gain()))
    }
    /// `[sound] extra_damage` (`grid_tools::extra_damage_audio`).
    pub(crate) fn extra_damage(&self) -> bool {
        self.menu.as_ref().is_none_or(|m| m.values.extra_damage)
    }
    /// The race is frozen (`drive_tick::race_frozen`): the player finished a
    /// single-car event, or every car finished or is out, a wreck (once its screen opens) or Retire
    /// from Race included. Until row 95 a field race only counted with the
    /// player's finish, so after a wreck the frozen engine, tyre and scrape
    /// loops held their last level. After the player's finish in a field race the
    /// opponents race on and the player car follows the after-finish pilot
    /// (main.rs), so their engines and tyres stay audible; the original has no
    /// mute there (docs/RUNTIME_LIMITS_AUDIT.md R21).
    /// The other tick stops count too (backlog row 273): the driving script's
    /// end (`drive_tick::script_ended`) and the start hold behind the warm-up
    /// cover (`StartHold::holding`), where the original's flow plays the Paused mix.
    pub(crate) fn stopped(&self, driving: &super::Driving) -> bool {
        super::race_frozen(self.trial.as_deref(), driving)
            || super::script_ended(driving)
            || self.hold.as_ref().is_some_and(|h| h.holding())
    }
    /// The race itself is over and its cars stand (no script end, start hold,
    /// pause or failure). The original has no freeze there: only the groups' mix
    /// mode changes, so what does not come from a car plays on (AUDIO_RESEARCH §57).
    pub(crate) fn race_over(&self, driving: &super::Driving) -> bool {
        super::race_frozen(self.trial.as_deref(), driving)
            && !super::script_ended(driving)
            && !self.hold.as_ref().is_some_and(|h| h.holding())
            && driving.failure.is_none()
            // A replay pauses the race it shows; only a pause from before it counts.
            && self.replay_session().map_or(!driving.paused, |s| !s.resume_paused)
    }
    /// Speech Volume as the Codriver/3DSpeech group trim in dB (4124A0, slider kind 2).
    pub(crate) fn speech_trim(&self) -> f32 {
        audio_mix::slider_db(self.menu.as_ref().map_or(1., |m| f32::from(m.values.speech) / 100.))
    }
    /// The mix mode's current group terms.
    pub(crate) fn modes(&self) -> audio_mix::ModeMix {
        self.mode.as_ref().and_then(|m| m.0.lock().ok().map(|m| m.clone())).unwrap_or_default()
    }
    /// 4535A0's request for the Crashed mix (0.2 s); whether it was set.
    pub(crate) fn crash(&self, table: &Table) -> bool {
        let Some(Ok(mut mix)) = self.mode.as_ref().map(|m| m.0.lock()) else { return false };
        let set = mix.set_for(table, audio_mix::CRASHED, audio_mix::CRASH_SECONDS);
        if set {
            log_line!("audio_mode version=1 event=set mode=Crashed seconds={}", audio_mix::CRASH_SECONDS);
        }
        set
    }
    /// The replay session shown, if any.
    pub(crate) fn replay_session(&self) -> Option<&super::replay::Session> {
        self.replay.as_ref()?.session.as_ref()
    }
    /// A replay is asked for or shown.
    pub(crate) fn replay_asked(&self) -> bool {
        self.replay.as_ref().is_some_and(|r| r.owns_input())
    }
    /// The replay shown this frame: its cars' recorded state and its level
    /// target (`replay_level_target`). A held frame (`Session::held`) is
    /// not played, so its level falls as a paused replay's does (row 95).
    pub(crate) fn replayed(&self) -> Option<(&[super::replay::frame::Car], f32)> {
        let session = self.replay.as_ref()?.session.as_ref()?;
        let p = &session.player;
        Some((
            session.shown.as_ref().map_or(&[][..], |s| &s.cars[..]),
            if session.held { REPLAY_FLOOR_DB } else { replay_level_target(p.mode) },
        ))
    }
    /// The audio camera (4139F0): a replay's shot class while one is shown (row 211), else
    /// the live view's; EndOfRace hears every view as DetachedMultiCar.
    pub(crate) fn camera(&self) -> Camera {
        self.replay_session()
            .and_then(|s| s.audio_camera)
            .unwrap_or_else(|| self.cameras.as_ref().map_or(Camera::Chase, |c| c.audio_camera()))
            .in_mode(self.modes().mode())
    }
    /// The listener is the rendered camera; `player` (its pose) without one.
    pub(crate) fn ear(&self, player: &[f32; 16]) -> Vec3 {
        self.listener
            .single()
            .map_or(Vec3::new(player[12], player[13], player[14]), |t| camera_pose(t).1)
    }
    /// The camera listener's velocity (0x43F570), for the Doppler term.
    pub(crate) fn camera_velocity(&self) -> Vec3 {
        self.motion.as_ref().map_or(Vec3::ZERO, |m| m.velocity)
    }
    /// The camera listener 43F570: the rendered camera; without one, `player`'s pose.
    pub(crate) fn camera_ear(&self, player: Mat4) -> super::car_listener::Ear {
        self.listener.single().map_or_else(
            |_| super::car_listener::Ear::of_car(player),
            |t| {
                let (rotation, position) = camera_pose(t);
                super::car_listener::Ear { rotation, position }
            },
        )
    }
    /// The Car listener 43F7A0 for the player car drawn at `car`: where the player's own
    /// groups (car_listener::CAR_GROUPS) are heard from.
    pub(crate) fn car_ear(&self, car: Mat4) -> super::car_listener::Ear {
        let end_of_race = self.modes().mode() == audio_mix::END_OF_RACE;
        super::car_listener::car_listener(self.camera(), end_of_race, self.camera_ear(car), car)
    }
    /// Channel gains of `emitter` heard at `listener` facing the camera's way (A23DC0's
    /// listener space): the camera listener's voices. The player's own groups use `car_ear`.
    pub(crate) fn heard(&self, listener: Vec3, emitter: Vec3) -> super::voice_out::Gains {
        let rotation = self.listener.single().map_or(Quat::IDENTITY, |t| camera_pose(t).0);
        super::stereo::pan_from(rotation, listener, emitter)
    }
    /// A GRID_AUDIO_RECORD geometry row (`voice_out::record`, AUDIO_RESEARCH §41): `emitter`
    /// in the listener space `heard` pans it in (metres right and ahead) and `value`.
    pub(crate) fn note(&self, kind: &str, listener: Vec3, emitter: Vec3, value: f32) {
        if super::voice_out::record::active() {
            let rotation = self.listener.single().map_or(Quat::IDENTITY, |t| camera_pose(t).0);
            super::car_listener::Ear { rotation, position: listener }.note(kind, emitter, value);
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn update(
    mut sound: ResMut<EngineSound>,
    driving: Res<super::Driving>,
    input: Res<ButtonInput<KeyCode>>,
    sinks: Query<(), (With<AudioSink>, With<AudioPlayer<EngineSource>>)>,
    listening: Listening,
    opponent_engines: Query<&OpponentEngine>,
    mut trace: TraceFrame,
    mut voices: ResMut<VoicePool>,
) {
    let mut nearest: Option<(usize, f32, f32)> = None;
    let (trim, camera, modes) = (listening.trim(), listening.camera(), listening.modes());
    let table = sound.table.clone();
    let table = table.as_deref();
    // A replay sounds from its recorded cars, at 0x4430C0's level
    // (docs/REPLAY.md 2.7).
    let replayed = listening.replayed();
    sound.replay_db = match replayed {
        Some((_, target)) => step_replay_level(sound.replay_db, target),
        None => 0.,
    };
    let trim = trim + sound.replay_db;
    let replayed = replayed.map(|(cars, _)| cars);
    // Live cars are heard where they are drawn this frame (the interpolated pose the camera
    // follows), not at their last tick (row 154).
    let shown_pose = |car: usize, live: [f32; 16]| match replayed {
        Some(cars) => cars.get(car).map_or(live, |c| c.drawn_pose().to_cols_array()),
        None => driving.shown_pose(car).map_or(live, |m| m.to_cols_array()),
    };
    let ear = listening.ear(&shown_pose(0, driving.runtime.pose()));
    let player = Mat4::from_cols_array(&shown_pose(0, driving.runtime.pose()));
    // The player's own voices are heard by the Car listener 43F7A0 (car_listener.rs).
    let car_ear = listening.car_ear(player);
    // EngineBay (0, 0, 4) and Exhaust (0, 0, -4) for a silent model.
    let emitters: Vec<_> = sound
        .banks
        .iter()
        .map(|b| b.as_ref().map_or([[0., 0., 4.], [0., 0., -4.]], |b| b.emitters))
        .collect();
    let distances = |pose: Mat4, model: usize, from: Vec3| {
        emitters[model].map(|e| pose.transform_point3(Vec3::from_array(e)).distance(from))
    };
    let player_db = bus_levels(
        table,
        &modes,
        camera,
        [audio_mix::ENGINE, audio_mix::EXHAUST],
        trim,
        distances(player, 0, car_ear.position),
    );
    sound.bus.store(pack_bus(player_db), Ordering::Relaxed);
    // The player's engine voices are Important, the opponents' Unimportant
    // (436F90 overwrites the default 2 with 1 / 0).
    if sound.bank.is_some() {
        sound.pool.hold(&mut voices, 0, grid_tools::voice_pool::IMPORTANT, [audio_mix::ENGINE, audio_mix::EXHAUST]);
    }
    let (gearbox, cockpit) = sound.bank.as_ref().map_or(([0., 0., 4.], [0.; 3]), |b| (b.gearbox, b.cockpit));
    let gains = [gearbox, emitters[0][1], emitters[0][0], cockpit].map(|e| car_ear.gains(player.transform_point3(Vec3::from_array(e))));
    place(&sound.pans, gains, || {
        grid_tools::speaker_pan::power_mix(&[gains[2], gains[1]], &player_db).unwrap_or_else(super::voice_out::centre)
    });
    sound.pans[0].locate(0, 0., ENGINE_DISTANCE.1);
    // The player's clunk (Gearbox), backfire (Exhaust), turbo loops (Turbo),
    // turbo dump and pip (Engine) and handbrake (Other Mech) at the GearBox,
    // Exhaust, EngineBay and Cockpit emitters.
    let group = |g: usize| table.map_or(f32::NEG_INFINITY, |t| modes.group_db(t, camera, g, trim));
    let levels = mech_audio::Levels {
        group_db: [audio_mix::GEARBOX, audio_mix::EXHAUST, audio_mix::TURBO, audio_mix::ENGINE, audio_mix::OTHER_MECH]
            .map(group),
        distance: [
            player.transform_point3(Vec3::from_array(gearbox)).distance(car_ear.position),
            player.transform_point3(Vec3::from_array(emitters[0][1])).distance(car_ear.position),
            player.transform_point3(Vec3::from_array(emitters[0][0])).distance(car_ear.position),
            player.transform_point3(Vec3::from_array(cockpit)).distance(car_ear.position),
        ],
    };
    for (a, bits) in sound.mech.iter().zip(levels.to_bits()) {
        a.store(bits, Ordering::Relaxed);
    }
    if sound.failure.swap(0, Ordering::Relaxed) != 0 && !sound.muted {
        sound.muted = true;
        eprintln!("engine_audio version=2 event=decoder_failed muted=true reset_key=R");
    }
    if input.just_pressed(KeyCode::KeyM) {
        sound.muted = !sound.muted;
        log_line!("engine_audio version=2 event=mute muted={}", sound.muted);
    }
    if !*trace.started && !sinks.is_empty() {
        *trace.started = true;
        log_line!("engine_audio version=2 event=output_started");
    }
    // Ticks publish their controls (`publish`); a change without a tick
    // (pause, mute, finish, failure) is published here.
    let finished = listening.stopped(&driving);
    if let Some(cars) = replayed {
        let (words, advanced) = listening.replay_session().map_or((&[][..], 0), |s| (&s.words[..], s.sounded));
        tick_replayed_whines(&mut sound, &driving, words, advanced, &opponent_engines);
        push_replayed(&mut sound, &driving, cars, &opponent_engines);
    } else {
        sound.replay_whines.clear();
        if Some(pushed_key(&sound, &driving, finished)) != sound.pushed {
            push_controls(&mut sound, &driving, finished, &opponent_engines);
        }
    }
    if let Some(opponents) = &driving.opponents {
        for engine in &opponent_engines {
            if engine.failure.swap(0, Ordering::Relaxed) != 0 {
                eprintln!("engine_audio version=2 event=decoder_failed car={} muted=car_only", engine.car);
            }
            let car = &opponents.multi.cars[engine.car];
            let pose = shown_pose(engine.car, car.pose());
            let at = Vec3::new(pose[12], pose[13], pose[14]);
            listening.note("opponent", ear, at, at.distance(ear));
            // Its engine voices carry the car's rigid-body velocity (0x42EF1B); the camera
            // listener moves with the camera (0x43F570).
            let v = match replayed.and_then(|cars| cars.get(engine.car)) {
                Some(c) => c.velocity,
                None => {
                    let v = car.velocity();
                    Vec3::new(v[0], v[1], v[2])
                }
            };
            let relative = v - listening.camera_velocity();
            let factor = audio_mix::doppler((at - ear).to_array(), relative.to_array());
            engine.doppler.set(factor);
            if nearest.is_none_or(|(_, d, _)| at.distance(ear) < d) {
                nearest = Some((engine.car, at.distance(ear), factor));
            }
            // 41DE10: the high frequencies fade with the car's distance from the listener.
            let treble = audio_mix::ai_engine_treble_db(camera, at.distance(ear));
            engine.treble.store(audio_mix::treble_gain_hf(treble).to_bits(), Ordering::Relaxed);
            let at = Mat4::from_cols_array(&pose);
            let distances = distances(at, engine.model, ear);
            // The voice rows carry the nearer emitter's distance: the one `bus_levels` culls on
            // (A23B70 per source), up to 4 m short of the car's centre.
            engine.pans[0].locate(engine.car as i32, distances[0].min(distances[1]), ENGINE_DISTANCE.1);
            // Its backfire and whine: the AI group (4223D0: 0x11 for all of an
            // opponent's groups) at its GearBox, Exhaust and EngineBay.
            let (gearbox, cockpit) =
                sound.banks[engine.model].as_ref().map_or(([0., 0., 4.], [0.; 3]), |b| (b.gearbox, b.cockpit));
            let [bay, exhaust] = emitters[engine.model];
            let gains = [gearbox, exhaust, bay, cockpit].map(|e| listening.heard(ear, at.transform_point3(Vec3::from_array(e))));
            place(&engine.pans, gains, || listening.heard(ear, at.w_axis.truncate()));
            let ai = table.map_or(f32::NEG_INFINITY, |t| modes.group_db(t, camera, audio_mix::AI, trim));
            let levels = mech_audio::Levels {
                group_db: [ai; 5],
                distance: [
                    at.transform_point3(Vec3::from_array(gearbox)).distance(ear),
                    distances[1],
                    distances[0],
                    at.transform_point3(Vec3::from_array(cockpit)).distance(ear),
                ],
            };
            for (a, bits) in engine.mech.iter().zip(levels.to_bits()) {
                a.store(bits, Ordering::Relaxed);
            }
            engine.bus.store(
                pack_bus(bus_levels(
                    table,
                    &modes,
                    camera,
                    [audio_mix::AI; 2],
                    trim,
                    distances,
                )),
                Ordering::Relaxed,
            );
            engine.pool.hold(&mut voices, engine.car, grid_tools::voice_pool::UNIMPORTANT, [audio_mix::AI; 2]);
        }
    }
    if ListenerTrace::enabled() {
        let speed = listening.camera_velocity().length();
        let dt = trace.time.delta_secs();
        trace.trace.frame(dt, speed, nearest.map(|(car, _, f)| (car, f)));
    }
}

/// The player's control; silent once the race is frozen.
fn player_control(sound: &EngineSound, driving: &super::Driving, finished: bool) -> Control {
    let mut control = sound.control(driving);
    // The engine idles and may be revved during the countdown; the vehicles no
    // longer tick once the race is frozen.
    if finished {
        control.audible = false;
    }
    control
}
/// Whether the opponents' engines sound: not muted, paused, failed or
/// frozen.
fn opponents_audible(sound: &EngineSound, driving: &super::Driving, finished: bool) -> bool {
    !sound.muted && !driving.paused && driving.failure.is_none() && !finished
}
/// What a change of pushes the controls again without a tick: the player's
/// packed control and the opponents' audibility (bit 29, unused by `pack`).
/// Keyed on the player's control alone, a pause or freeze while the player's
/// engine was already silent left the opponents looping (row 95).
fn pushed_key(sound: &EngineSound, driving: &super::Driving, finished: bool) -> u64 {
    player_control(sound, driving, finished).pack() | u64::from(opponents_audible(sound, driving, finished)) << 29
}
/// Queue the current controls for the player's and the opponents' engines.
fn push_controls(
    sound: &mut EngineSound,
    driving: &super::Driving,
    finished: bool,
    opponent_engines: &Query<&OpponentEngine>,
) {
    let control = player_control(sound, driving, finished);
    let word = sound.whines.first().map_or(0, |w| w.word) | mech_bits(&driving.runtime.state.car.owner.vehicle);
    send(&sound.mailbox, control, word);
    sound.pushed = Some(pushed_key(sound, driving, finished));
    if let Some(opponents) = &driving.opponents {
        let audible = opponents_audible(sound, driving, finished);
        for engine in opponent_engines {
            let car = &opponents.multi.cars[engine.car];
            let control = vehicle_control(car, audible, driving.segment as u32);
            let word = sound.whines.get(engine.car).map_or(0, |w| w.word) | mech_bits(&car.state.car.owner.vehicle);
            send(&engine.mailbox, control, word);
        }
    }
}
/// 0x4430C0's replay level target in dB: the floor while the replay is paused, else full, at any
/// speed and backwards. Slow motion and a scrub are silent by their mix mode instead ([`mix_mode`]).
pub(crate) fn replay_level_target(mode: super::replay::player::Mode) -> f32 {
    if mode == super::replay::player::Mode::Pause { REPLAY_FLOOR_DB } else { 0. }
}
const REPLAY_FLOOR_DB: f32 = -48.;
/// 0x4430C0 moves the level 4 dB per call toward its target, within
/// [-48, 0] (+0x38C).
pub(crate) fn step_replay_level(level: f32, target: f32) -> f32 {
    (level + (target - level).clamp(-4., 4.)).clamp(REPLAY_FLOOR_DB, 0.)
}
/// A replayed car's engine control from its recorded inputs.
pub(crate) fn replayed_control(e: &super::replay::frame::Effects, audible: bool, generation: u32) -> Control {
    Control {
        normalized_rpm: e.rpm,
        throttle: e.throttle,
        audible,
        generation,
        gear: u32::from(e.gear),
    }
}
/// The recorded part of a replayed car's mechanical word ([`mech_bits`]).
fn replayed_mech(e: &super::replay::frame::Effects) -> u64 {
    u64::from(e.turbo_damage) << DAMAGE_SHIFT | if e.starter { STARTER_BIT } else { 0 }
}
/// Queue the replayed cars' controls, one per frame (the replay does not
/// tick); the live controls are pushed again when it ends.
fn push_replayed(
    sound: &mut EngineSound,
    driving: &super::Driving,
    cars: &[super::replay::frame::Car],
    opponent_engines: &Query<&OpponentEngine>,
) {
    let audible = !sound.muted && driving.failure.is_none();
    let generation = driving.segment as u32;
    let silent = Control { normalized_rpm: 0., throttle: 0., audible: false, generation, gear: 0 };
    let control = |car: usize| cars.get(car).map_or(silent, |c| replayed_control(&c.effects, audible, generation));
    let handbrake = cars.first().is_some_and(|c| c.effects.handbrake);
    let whine = |car: usize| {
        sound.replay_whines.get(car).map_or(0, |w| w.word) | cars.get(car).map_or(0, |c| replayed_mech(&c.effects))
    };
    send(&sound.mailbox, control(0), whine(0) | if handbrake { HANDBRAKE_BIT } else { 0 });
    sound.pushed = None;
    for engine in opponent_engines {
        send(&engine.mailbox, control(engine.car), whine(engine.car));
    }
}
/// 4518E0 for each replayed car, once per replay tick crossed this frame, on
/// its replayed words; a paused or slowed replay keeps the last voice (at
/// the replay level's floor).
fn tick_replayed_whines(
    sound: &mut EngineSound,
    driving: &super::Driving,
    words: &[super::replay::ReplayedWords],
    advanced: u32,
    opponent_engines: &Query<&OpponentEngine>,
) {
    let EngineSound { banks, replay_whines, .. } = sound;
    replay_whines.resize_with(words.len(), CarWhine::default);
    let settings = |model: usize| banks.get(model).and_then(|b| b.as_ref()).and_then(|b| b.whine.as_ref());
    let model = |car: usize| {
        if car == 0 {
            Some(0)
        } else {
            opponent_engines.iter().find(|e| e.car == car).map(|e| e.model)
        }
    };
    for (car, (whine, w)) in replay_whines.iter_mut().zip(words).enumerate() {
        let settings = model(car).and_then(settings);
        let seed = if car == 0 { 0x5eed } else { 0x5eed ^ car as u32 };
        for _ in 0..advanced {
            whine.tick(settings, driving.segment, seed, &w.vehicle);
        }
    }
}
/// Once per vehicle tick (FixedUpdate after the tick): queue its controls.
fn publish(
    mut sound: ResMut<EngineSound>,
    driving: Res<super::Driving>,
    listening: Listening,
    opponent_engines: Query<&OpponentEngine>,
) {
    let now = (driving.segment, driving.runtime.ticks);
    // A replay's controls come from its frames (`push_replayed`).
    if sound.ticked == Some(now) || listening.replayed().is_some() {
        return;
    }
    sound.ticked = Some(now);
    // 4518E0 for every car, per tick on its vehicle words.
    let segment = driving.segment;
    let EngineSound { banks, whines, .. } = &mut *sound;
    let cars = driving.opponents.as_ref().map_or(1, |o| o.multi.cars.len().max(1));
    whines.resize_with(cars, CarWhine::default);
    let settings = |model: usize| banks.get(model).and_then(|b| b.as_ref()).and_then(|b| b.whine.as_ref());
    whines[0].tick(settings(0), segment, 0x5eed, &driving.runtime.state.car.owner.vehicle);
    if let Some(opponents) = &driving.opponents {
        for engine in &opponent_engines {
            if let (Some(whine), Some(car)) = (whines.get_mut(engine.car), opponents.multi.cars.get(engine.car)) {
                whine.tick(settings(engine.model), segment, 0x5eed ^ engine.car as u32, &car.state.car.owner.vehicle);
            }
        }
    }
    let finished = listening.stopped(&driving);
    push_controls(&mut sound, &driving, finished, &opponent_engines);
}

/// Bounded real-device diagnostic, separate from silent offscreen captures.
pub(crate) fn check(root: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let bank = EngineBank::lacetti(root)?;
    let sound = EngineSound::new(bank);
    let mailbox = sound.mailbox.clone();
    push(
        &mailbox,
        Control {
            normalized_rpm: 0.5,
            throttle: 0.3,
            audible: true,
            generation: 0,
            gear: 0,
        },
    );
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        bevy::audio::AudioPlugin::default(),
    ))
    .add_audio_source::<EngineSource>()
    .insert_resource(sound)
    .add_systems(Startup, start);
    app.finish();
    app.cleanup();
    let began = std::time::Instant::now();
    let mut played = None;
    while began.elapsed() < Duration::from_secs(4) {
        app.update();
        let world = app.world_mut();
        let mut query = world.query::<&AudioSink>();
        if query.iter(world).any(|s| !s.is_paused() && !s.empty()) {
            played.get_or_insert_with(std::time::Instant::now);
        }
        if played.is_some_and(|p| p.elapsed() > Duration::from_secs(1)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    push(&mailbox, Control::unpack(0));
    std::thread::sleep(Duration::from_millis(30));
    if played.is_none() {
        return Err("engine audio output did not start within four seconds".into());
    }
    println!(
        "engine_audio version=2 event=device_check_passed playing_seconds=1 decoder_rate={RATE}"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Row 154: the listener's velocity is this frame's camera move over this frame's time.
    /// With the propagated `GlobalTransform` it was the previous frame's move over this frame's
    /// time, so a camera moving at a steady 50 m/s at uneven frame times (8/17/12/25 ms, as on
    /// the 120 Hz Mac, F958) read 16..156 m/s and every opponent's Doppler pitch jumped.
    #[test]
    fn the_listener_velocity_is_steady_at_uneven_frame_times() {
        use bevy::time::TimeUpdateStrategy;
        use std::time::Duration;
        fn drive_camera(time: Res<Time>, mut camera: Query<&mut Transform, With<crate::ViewerCamera>>) {
            for mut t in &mut camera {
                t.translation.z -= 50. * time.delta_secs();
            }
        }
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::transform::TransformPlugin))
            .init_resource::<ListenerMotion>()
            .add_systems(Update, (drive_camera, listener_motion).chain());
        app.world_mut().spawn((Transform::default(), crate::ViewerCamera));
        let mut speeds = Vec::new();
        for ms in [16, 16, 8, 17, 12, 25, 8, 17, 12, 25, 8, 33, 17] {
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(ms)));
            app.update();
            speeds.push(app.world().resource::<ListenerMotion>().velocity.length());
        }
        assert!(speeds[2..].iter().all(|s| (s - 50.).abs() < 0.01), "{speeds:?}");
    }
    /// A replay is heard from the shot it shows. The live shot (`drive_present`) and the
    /// replay's shot over it (`replay::frame_camera`) both place the viewer camera; a listener
    /// that ran between them heard the replay from the live camera, where the live car had
    /// stopped, and the replayed player engine was cut by distance at each replay loop
    /// (F1378). The reader is added first, so only the sets order it.
    #[test]
    fn listeners_hear_from_the_last_view_placed_this_frame() {
        #[derive(Resource, Default)]
        struct Heard(Vec<Vec3>);
        fn hear(listening: Listening, mut heard: ResMut<Heard>) {
            let ear = listening.ear(&Mat4::IDENTITY.to_cols_array());
            heard.0.push(ear);
        }
        fn live(mut camera: Query<&mut Transform, With<crate::ViewerCamera>>) {
            for mut t in &mut camera {
                t.translation = Vec3::new(588., 1., 253.);
            }
        }
        fn replayed(mut camera: Query<&mut Transform, With<crate::ViewerCamera>>) {
            for mut t in &mut camera {
                t.translation = Vec3::new(10., 2., 30.);
            }
        }
        let mut app = App::new();
        app.edit_schedule(Update, |s| {
            s.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new());
        });
        app.init_resource::<Heard>()
            .add_systems(Update, hear.in_set(Hear))
            .add_systems(Update, (live, replayed).chain().in_set(PlaceView));
        order_hearing(&mut app);
        app.world_mut().spawn((Transform::default(), crate::ViewerCamera));
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(app.world().resource::<Heard>().0, vec![Vec3::new(10., 2., 30.); 3]);
    }
    /// `pushed_key` keeps the opponents' audibility in bit 29, which no
    /// packed control uses.
    #[test]
    fn the_pushed_key_bit_is_free_in_a_packed_control() {
        let c = Control { normalized_rpm: 1., throttle: 1., audible: true, generation: u32::MAX, gear: 99 };
        assert_eq!(c.pack() & 1 << 29, 0);
        assert_eq!(Control::unpack(c.pack() | 1 << 29).pack(), c.pack());
    }
    /// 0x4430C0: full level except in a pause; 4 dB per call toward the target, never below -48 dB.
    #[test]
    fn the_replay_level_falls_in_a_pause() {
        use crate::replay::player::Mode;
        assert_eq!([Mode::Play, Mode::Scrub, Mode::Pause].map(replay_level_target), [0., 0., -48.]);
        let mut level = 0.;
        for _ in 0..11 {
            level = step_replay_level(level, -48.);
        }
        assert_eq!(level, -44.);
        level = step_replay_level(level, -96.);
        assert_eq!(level, -48.);
        level = step_replay_level(level, 0.);
        assert_eq!(level, -44.);
    }
    /// A replayed car sounds from its recorded engine speed, throttle and
    /// gear.
    #[test]
    fn a_replayed_car_drives_its_engine_from_the_recorded_inputs() {
        let effects = crate::replay::frame::Effects { rpm: 0.4, throttle: 0.8, gear: 3, ..Default::default() };
        let c = replayed_control(&effects, true, 7);
        assert_eq!((c.normalized_rpm, c.throttle, c.gear, c.generation, c.audible), (0.4, 0.8, 3, 7, true));
        assert!(!replayed_control(&effects, false, 7).audible);
        let stopped = crate::replay::frame::Effects { rpm: 0., ..effects };
        let c = replayed_control(&stopped, true, 7);
        assert!(c.audible && c.normalized_rpm == 0., "only its engine loops are silent");
    }
    /// The starter and the turbo damage reach a replayed car's mixer as they
    /// reached the live one: the replay records them, it does not guess.
    #[test]
    fn a_replayed_car_has_the_recorded_starter_and_turbo_damage() {
        let mut words = vec![0; 0xd000 / 4];
        words[0x1860 / 4] = 1;
        words[0xcdf4 / 4] = 0.65_f32.to_bits();
        let live = mech_bits(&words);
        let mut effects = crate::replay::frame::Effects { turbo_damage: turbo_damage(&words), starter: true, ..Default::default() };
        assert_eq!(effects.turbo_damage, 41);
        assert_eq!(replayed_mech(&effects), live);
        effects = crate::replay::frame::Effects { throttle: 1., rpm: 0.1, ..Default::default() };
        assert_eq!(replayed_mech(&effects), 0, "throttle alone is no starter");
    }
    /// A 50 ms frame (20 fps) runs three vehicle ticks back to back; the
    /// decoder plays them out one per 16 ms block instead of jumping to the
    /// last (docs/AUDIO_RESEARCH.md 8).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased sources; no audio device used"]
    fn a_slow_frame_reaches_the_mixer_one_tick_per_block() {
        std::thread::Builder::new().stack_size(16 * 1024 * 1024).spawn(|| {
            let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
            let bank = EngineBank::lacetti(std::path::Path::new(&root)).unwrap();
            let mailbox = mailbox();
            let mut decoder = EngineSource {
                bank,
                mailbox: mailbox.clone(),
                bus: Arc::new(AtomicU64::new(pack_bus(CHASE_BUS_DB))),
                failure: Arc::new(AtomicU32::new(0)),
                pans: centred(),
                doppler: None,
                mech: None,
                player: true,
                detune: 0.,
                treble: unfiltered(),
                pool: PoolLink::new(),
            }
            .decoder()
            .inner;
            // Each tick in its own gear: the gear reaches the mixer with the
            // RPM (before the gear clunk port it stayed 0, so no shift effect played).
            let control = |rpm: f32| Control { normalized_rpm: rpm, throttle: 0.5, audible: true, generation: 0, gear: (rpm * 10.).round() as u32 };
            push(&mailbox, control(0.3));
            for _ in 0..grid_tools::engine_audio_continuous::BLOCK {
                decoder.next();
            }
            for rpm in [0.4, 0.5, 0.6] {
                push(&mailbox, control(rpm));
            }
            let mut seen = Vec::new();
            for _ in 0..3 {
                decoder.next();
                seen.push((decoder.control.normalized_rpm, decoder.control.gear));
                for _ in 1..grid_tools::engine_audio_continuous::BLOCK {
                    decoder.next();
                }
            }
            let quantised = |rpm: f32| Control::unpack(control(rpm).pack()).normalized_rpm;
            assert_eq!(seen, [(quantised(0.4), 4), (quantised(0.5), 5), (quantised(0.6), 6)]);
        }).unwrap().join().unwrap();
    }
    /// Row 71: an opponent's engine heard through its Doppler factor. The Lacetti's mono mix at
    /// a steady 50 % RPM, played through `Spread::with_doppler` once still and once approaching
    /// the camera at 30 m/s from 50 m ahead: the fundamental period (autocorrelation peak) of
    /// the output shortens by f = 343/(343 − 30·50/50.01).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased sources; no audio device used"]
    fn an_approaching_opponent_engine_rises_by_the_doppler_factor() {
        std::thread::Builder::new().stack_size(16 * 1024 * 1024).spawn(|| {
            let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
            let bank = EngineBank::lacetti(std::path::Path::new(&root)).unwrap();
            let source = EngineSource {
                bank,
                mailbox: mailbox(),
                bus: Arc::new(AtomicU64::new(pack_bus([0.; 2]))),
                failure: Arc::new(AtomicU32::new(0)),
                pans: centred(),
                doppler: None,
                mech: None,
                player: false,
                detune: 0.,
                treble: unfiltered(),
                pool: PoolLink::new(),
            };
            let mut engine = source.decoder().inner;
            let control = Control { normalized_rpm: 0.5, throttle: 1., audible: true, generation: 0, gear: 3 };
            let mono: Vec<f32> = (0..RATE as usize * 4)
                .map(|frame| {
                    if frame % grid_tools::engine_audio_continuous::BLOCK == 0 {
                        push(&source.mailbox, control);
                    }
                    engine.next().unwrap().iter().sum()
                })
                .collect();
            // The fundamental period in samples of the second after the start-up second: the
            // first autocorrelation peak above 90 % of the largest one past the first dip.
            let period = |x: &[f32]| {
                let w = &x[RATE as usize..RATE as usize * 2];
                let ac: Vec<f64> = (0..2000).map(|l| w[..w.len() - l].iter().zip(&w[l..]).map(|(a, b)| f64::from(a * b)).sum()).collect();
                let dip = ac.iter().position(|&v| v < 0.).unwrap_or(1);
                let best = ac[dip..].iter().cloned().fold(f64::MIN, f64::max);
                let mut l = (dip..ac.len()).find(|&l| ac[l] > 0.9 * best).unwrap();
                while l + 1 < ac.len() && ac[l + 1] > ac[l] {
                    l += 1;
                }
                // Parabolic refinement of the peak.
                let (a, b, c) = (ac[l - 1], ac[l], ac[l + 1]);
                l as f64 + 0.5 * (a - c) / (a - 2. * b + c)
            };
            let heard = |factor: f32| -> Vec<f32> {
                let rate = Rate::unit();
                rate.set(factor);
                let mut s = Spread::with_doppler(mono.clone().into_iter().map(|v| [v]), [Pan::centre()], RATE, rate);
                std::iter::from_fn(|| {
                    let left = s.next()?;
                    s.next();
                    Some(left)
                })
                .collect()
            };
            let f = audio_mix::doppler([0., 0., 50.], [0., 0., -30.]);
            let (still, approaching) = (period(&heard(1.)), period(&heard(f)));
            let ratio = still / approaching;
            let rms = (mono[RATE as usize..].iter().map(|v| f64::from(v * v)).sum::<f64>() / (mono.len() - RATE as usize) as f64).sqrt();
            println!(
                "engine_audio version=3 doppler factor={f:.4} period_still={still:.2} period_approaching={approaching:.2} ratio={ratio:.4} rms={rms:.5}"
            );
            assert!(rms > 1e-3, "silent engine");
            assert!((ratio / f64::from(f) - 1.).abs() < 0.01, "ratio {ratio} vs factor {f}");
        }).unwrap().join().unwrap();
    }
    /// Row 71: the flow's audio states (§33). Pause → Paused, leaving it → Normal even during
    /// the start lights (until a restart), post-race stats → Intro, results → EndOfRace.
    #[test]
    fn mix_mode_follows_the_state_flow() {
        use crate::{pause_menu::{PauseMenu, Variant}, post_race::{PostRace, Stage}, time_trial::Trial};
        use grid_tools::time_trial::State;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(EngineSound::with_models(Vec::new()))
            .init_resource::<AudioMode>()
            .insert_resource(PauseMenu::new(Variant::TestDrive, false, false, Default::default()))
            .add_systems(Update, mix_mode);
        let countdown = |app: &mut App, seconds: f64| {
            let mut trial = Trial::new(1, grid_tools::time_trial::Mode::Wheels, false).unwrap();
            trial.state = State::new(1, f64::from(grid_tools::source_vehicle::DELTA), seconds).unwrap();
            app.insert_resource(trial);
        };
        let mode = |app: &mut App| {
            app.update();
            app.world().resource::<AudioMode>().0.lock().unwrap().mode()
        };
        let pause = |app: &mut App, open: bool| app.world_mut().resource_mut::<PauseMenu>().open = open;
        countdown(&mut app, 3.);
        assert_eq!(mode(&mut app), audio_mix::START_LINE);
        pause(&mut app, true);
        assert_eq!(mode(&mut app), audio_mix::PAUSED);
        pause(&mut app, false);
        // `c_pause_set_audio_normal`, though the lights still run.
        assert_eq!(mode(&mut app), audio_mix::NORMAL);
        assert_eq!(mode(&mut app), audio_mix::NORMAL);
        // The lights end, then a new countdown (a restart) is StartLine again.
        countdown(&mut app, 0.);
        assert_eq!(mode(&mut app), audio_mix::NORMAL);
        countdown(&mut app, 3.);
        assert_eq!(mode(&mut app), audio_mix::START_LINE);
        countdown(&mut app, 0.);
        let mut post = PostRace::new(Variant::TestDrive);
        post.stage = Stage::Stats;
        app.insert_resource(post);
        assert_eq!(mode(&mut app), audio_mix::INTRO);
        app.world_mut().resource_mut::<PostRace>().stage = Stage::Results;
        assert_eq!(mode(&mut app), audio_mix::END_OF_RACE);
        pause(&mut app, true);
        assert_eq!(mode(&mut app), audio_mix::PAUSED);
        // A replay from the pause menu (still open behind it) or the results sounds; the
        // terminal-damage replay keeps the flow's mode, and the menu's Paused returns after.
        use crate::replay::{Kind, Origin, Replay, frame, stream};
        let views = crate::camera::Views::fallback();
        for (origin, expected) in [(Origin::PauseMenu, audio_mix::NORMAL), (Origin::Results, audio_mix::NORMAL), (Origin::Race, audio_mix::PAUSED)] {
            let sample = frame::tests::snapshot(100);
            let mut stream = stream::Stream::new(stream::Limits::default(), None);
            let encoded = frame::Encoder::default().encode(&sample, 0);
            assert!(stream.push(sample.tick, &encoded));
            let mut playback = Replay::new(stream, None);
            assert!(playback.start(Kind::Instant, origin, false, &views));
            app.insert_resource(playback);
            assert_eq!(mode(&mut app), expected, "{origin:?}");
            app.world_mut().remove_resource::<Replay>();
            assert_eq!(mode(&mut app), audio_mix::PAUSED);
        }
    }
    /// flow.bin puts the darkening of the boards and of the replay after the race inside
    /// `set_audio_transition`; a touge's first run goes on in Paused (row 215).
    #[test]
    fn leaving_the_boards_darkens_in_the_transition_mix() {
        use crate::{pause_menu::Confirm, post_race::{PostRace, Return, Stage}, transition::{Fade, Speed}};
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(EngineSound::with_models(Vec::new()))
            .init_resource::<AudioMode>()
            .insert_resource(PostRace::new(crate::pause_menu::Variant::FreeRace))
            .insert_resource(Fade::clear())
            .add_systems(Update, mix_mode);
        let mode = |app: &mut App, stage: Stage| {
            app.world_mut().resource_mut::<PostRace>().stage = stage;
            app.update();
            app.world().resource::<AudioMode>().0.lock().unwrap().mode()
        };
        assert_eq!(mode(&mut app, Stage::Results), audio_mix::END_OF_RACE);
        app.world_mut().resource_mut::<Fade>().fade_to_black(Speed::Normal, "test");
        for stage in [Stage::Results, Stage::Scoreboard, Stage::Confirm(Confirm::Exit, Return::Results)] {
            assert_eq!(mode(&mut app, stage), audio_mix::TRANSITION, "{stage:?}");
        }
        // From the statistics to the staged results it stays Intro.
        assert_eq!(mode(&mut app, Stage::DriftScene), audio_mix::INTRO);
        app.world_mut().resource_mut::<PostRace>().touge_continue = true;
        assert_eq!(mode(&mut app, Stage::Results), audio_mix::PAUSED);
        app.world_mut().resource_mut::<PostRace>().touge_continue = false;
        app.world_mut().resource_mut::<Fade>().fade_to_clear(Speed::Normal, "test");
        assert_eq!(mode(&mut app, Stage::Results), audio_mix::END_OF_RACE);
    }
    /// A model whose bank fails to load leaves only that car silent: the
    /// others load, and the player's source is spawned only with a bank.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased sources; no audio device used"]
    fn a_failed_bank_silences_only_its_car() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let models = grid_tools::car::Car::list("lac,zzz,bmw").unwrap();
        let banks = load_banks(std::path::Path::new(&root), &models);
        assert_eq!(banks.iter().map(Option::is_some).collect::<Vec<_>>(), [true, false, true]);
        let spawned = |banks: Vec<Option<Arc<EngineBank>>>| {
            let mut app = App::new();
            app.add_plugins((bevy::asset::AssetPlugin::default(), bevy::app::TaskPoolPlugin::default()))
                .init_asset::<EngineSource>()
                .insert_resource(EngineSound::with_models(banks))
                .add_systems(Startup, start);
            app.update();
            app.world_mut().query::<&AudioPlayer<EngineSource>>().iter(app.world()).count()
        };
        assert_eq!(spawned(banks.clone()), 1);
        assert_eq!(spawned(banks[1..].to_vec()), 0);
    }
    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased sources; no audio device used"]
    fn source_engine_sound_pause_mute_reset_and_failure() {
        std::thread::Builder::new().stack_size(16*1024*1024).spawn(|| {
            let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
            let root = std::path::Path::new(&root);
            let bank = EngineBank::lacetti(root).unwrap();
            let mut decoder = EngineSource { bank: bank.clone(), mailbox: mailbox(), bus: Arc::new(AtomicU64::new(pack_bus(CHASE_BUS_DB))), failure: Arc::new(AtomicU32::new(0)), pans: centred(), doppler: None, mech: None, player: true, detune: 0., treble: unfiltered(), pool: PoolLink::new() }.decoder().inner;
            let sound = EngineSound::new(bank);
            decoder.mailbox = sound.mailbox.clone();
            decoder.bus = sound.bus.clone();
            let mut app = App::new();
            app.insert_resource(sound).init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<crate::voice_pool::VoicePool>()
                .add_message::<AppExit>()
                .insert_resource(crate::Driving { shown: Default::default(), runtime: grid_tools::source_vehicle::Runtime::lacetti(root,"slot_00",200679).unwrap(), geometry: None, paused:false, failure:None, notices:Vec::new(), scripted_ticks:None, scripted:Default::default(),handbrake_from:None, last_controls:None, segment:0, started:std::time::Instant::now(), opponents: None, auto_reset: Default::default(), reset_line: None, reset_tracker: None })
                .insert_resource(crate::input::Actions::new(crate::input::ActionMap::keyboard(),crate::input::Pads::Off)).init_resource::<crate::input::ShiftQueue>().init_resource::<Time>().insert_resource(crate::pause_menu::PauseMenu::new(crate::pause_menu::Variant::TestDrive,false,false,Default::default())).add_systems(Update,(crate::input::sample,crate::pause_menu::update,crate::drive_actions,crate::drive_tick,update).chain());
            let control = |app: &App| Control::unpack(app.world().resource::<EngineSound>().mailbox.lock().unwrap().latest()[0]);
            let press = |app: &mut App,key| {let mut input=app.world_mut().resource_mut::<ButtonInput<KeyCode>>();input.reset_all();input.press(key);};
            press(&mut app,KeyCode::ArrowUp);app.update();
            assert!(control(&app).audible);assert_eq!(control(&app).throttle,1.);
            assert!(decoder.by_ref().take(2400).any(|s|s.iter().sum::<f32>().abs()>0.01));
            press(&mut app,KeyCode::KeyP);app.update();
            assert!(!control(&app).audible);
            assert_eq!(app.world().resource::<crate::Driving>().runtime.ticks,1);
            for _ in 0..600 {decoder.next();}
            assert!(decoder.by_ref().take(1000).all(|s|s==[0.;4]));
            press(&mut app,KeyCode::KeyM);app.update();
            assert!(app.world().resource::<EngineSound>().muted);
            press(&mut app,KeyCode::KeyR);app.update();
            assert_eq!(control(&app).generation,1);assert!(!control(&app).audible);
            assert!(!app.world().resource::<crate::Driving>().paused);
            press(&mut app,KeyCode::KeyM);app.update();
            // Reset restores the running idle engine (native stationary reference).
            assert!(control(&app).audible);
            press(&mut app,KeyCode::ArrowUp);app.update();assert!(control(&app).audible);
            app.world_mut().resource_mut::<crate::Driving>().failure=Some("test failure".into());
            let before=app.world().resource::<crate::Driving>().runtime.state.car.owner.vehicle.clone();
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().reset_all();app.update();
            assert!(!control(&app).audible);
            assert_eq!(app.world().resource::<crate::Driving>().runtime.state.car.owner.vehicle,before);
            press(&mut app,KeyCode::KeyR);app.update();
            assert!(control(&app).audible);assert_eq!(control(&app).generation,2);
            press(&mut app,KeyCode::ArrowUp);app.update();assert!(control(&app).audible);
            eprintln!("source_engine_audio mailbox_pause_mute_reset_failure=1 decoder_silence=1 no_device_opened=1");
        }).unwrap().join().unwrap();
    }
}
