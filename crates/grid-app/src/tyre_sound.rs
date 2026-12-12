//! Tyre/surface audio: the original-style driver (TYRE_AUDIO_RESEARCH.md)
//! runs once per successful physics tick for the player car (four wheels) and
//! every opponent (wheel object 0, peel/slide/skid; 457BE0); the audio thread
//! mixes looping car_surfaces voices at the original group and distance levels
//! (docs/AUDIO_RESEARCH.md). Presentation only, never feeds physics.
use bevy::{
    audio::{AddAudioSource, ChannelCount, SampleRate, Source},
    prelude::*,
};
use grid_tools::{
    audio_mix::Table,
    audio_pacing::Paced,
    engine_audio_continuous::BLOCK,
    source_vehicle::{DELTA, Runtime},
    tyre_audio::{self, Bank, Driver, Inputs, KICK, Mixer, ROLL, SKID, VOICES, Voice},
    voice_pool::{IMPORTANT, UNIMPORTANT},
};
use super::stereo::{Pan, Stereo};
use super::voice_pool::{self, Kind, VoicePool};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const RATE: u32 = grid_tools::engine_audio::RATE;
type Voices = [[Voice; VOICES]; 4];
type Levels = [[f32; VOICES]; 4];

/// What one car's audio source reads: voice targets, one set per vehicle
/// tick (`audio_pacing`), and backend levels.
#[derive(Clone)]
struct Frame {
    voices: Paced<Voices>,
    levels: Levels,
}
type Shared = Arc<Mutex<Frame>>;

#[derive(Resource)]
pub(crate) struct TyreSound {
    bank: Arc<Bank>,
    table: Option<Arc<Table>>,
    /// Car 0 is the player; car k is opponent k of the shared world.
    drivers: Vec<Driver>,
    shared: Vec<Shared>,
    /// Each car's stereo pan (`stereo`).
    pans: Vec<Pan>,
    audible: Arc<AtomicBool>,
    last: Option<(u64, u64)>,
    /// Each car's driver while a replay is shown, run once per crossed replay
    /// tick on its replayed words (`replay::ReplayedWords`).
    replay_drivers: Vec<Driver>,
    /// Each car's voices in the shared voice pool.
    pooled: Vec<[[Pooled; VOICES]; 4]>,
}
/// One tyre voice's state in the shared voice pool.
#[derive(Clone, Copy, Default)]
struct Pooled {
    /// The voice's start (`Voice::generation`) last seen.
    generation: Option<u32>,
    /// A skid that lost its channel: 44FE60 starts it again only on the next
    /// surface change (a new generation).
    lost: bool,
}
impl TyreSound {
    fn new(bank: Arc<Bank>, table: Option<Arc<Table>>) -> Self {
        Self {
            bank,
            table,
            drivers: Vec::new(),
            shared: Vec::new(),
            pans: Vec::new(),
            audible: Arc::new(AtomicBool::new(false)),
            last: None,
            replay_drivers: Vec::new(),
            pooled: Vec::new(),
        }
    }
    fn driver(&self, car: usize) -> Driver {
        if car == 0 {
            Driver::new(self.bank.clone())
        } else {
            Driver::opponent(self.bank.clone())
        }
    }
}

#[derive(Asset, TypePath)]
pub(crate) struct TyreSource {
    bank: Arc<Bank>,
    shared: Shared,
    audible: Arc<AtomicBool>,
    pan: Pan,
    /// The player's wheels and skids are in the InCar filter group, an opponent's in AI (Main).
    group: super::voice_out::FilterGroup,
}
pub(crate) struct Decoder {
    mixer: Mixer,
    shared: Shared,
    audible: Arc<AtomicBool>,
    voices: Voices,
    playing: bool,
    count: usize,
}
impl Iterator for Decoder {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.count.is_multiple_of(64) {
            // Never block the audio thread; keep the previous targets if busy.
            if let Ok(mut frame) = self.shared.try_lock() {
                // One tick's voice targets per 16 ms block, so a slow
                // frame's ticks are not collapsed into one step.
                if self.count.is_multiple_of(BLOCK) {
                    self.voices = frame.voices.take();
                }
                self.mixer.bus_db = frame.levels;
            }
            self.playing = self.audible.load(Ordering::Relaxed);
        }
        self.count = self.count.wrapping_add(1);
        let value = self.mixer.sample(&self.voices, self.playing);
        Some(if value.is_finite() { value } else { 0. })
    }
}
impl Source for Decoder {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::new(1).unwrap()
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(RATE).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
impl Decodable for TyreSource {
    type Decoder = Stereo<Decoder>;
    fn decoder(&self) -> Stereo<Decoder> {
        let frame = self.shared.lock().unwrap().clone();
        let mut mixer = Mixer::new(self.bank.clone(), RATE);
        mixer.bus_db = frame.levels;
        let decoder = Decoder {
            mixer,
            shared: self.shared.clone(),
            audible: self.audible.clone(),
            voices: frame.voices.latest(),
            playing: false,
            count: 0,
        };
        Stereo::new(decoder, self.pan.clone(), RATE).group(self.group)
    }
}

pub(crate) fn install(app: &mut App, bank: Arc<Bank>, table: Option<Arc<Table>>) {
    app.add_audio_source::<TyreSource>();
    install_systems(app, bank, table);
}
/// `install` without the device playback (the race-start mix test).
pub(crate) fn install_systems(app: &mut App, bank: Arc<Bank>, table: Option<Arc<Table>>) {
    voice_pool::install(app);
    app.insert_resource(TyreSound::new(bank, table))
        .add_systems(Startup, start)
        .add_systems(FixedUpdate, tick.after(super::drive_tick))
        .add_systems(Update, (replayed.after(super::replay::control), audibility).chain().in_set(super::engine_sound::Hear));
    super::engine_sound::order_hearing(app);
}
fn start(
    mut commands: Commands,
    mut sound: ResMut<TyreSound>,
    mut assets: ResMut<Assets<TyreSource>>,
    driving: Option<Res<super::Driving>>,
) {
    let cars = driving
        .as_ref()
        .and_then(|d| d.opponents.as_ref())
        .map_or(1, |o| o.multi.cars.len().max(1));
    for car in 0..cars {
        let driver = sound.driver(car);
        let shared = Arc::new(Mutex::new(Frame {
            voices: Paced::new(driver.voices()),
            levels: [[f32::NEG_INFINITY; VOICES]; 4],
        }));
        let pan = Pan::centre();
        let handle = assets.add(TyreSource {
            bank: sound.bank.clone(),
            shared: shared.clone(),
            audible: sound.audible.clone(),
            pan: pan.clone(),
            group: if car == 0 { super::voice_out::FilterGroup::InCar } else { super::voice_out::FilterGroup::Main },
        });
        sound.pans.push(pan);
        // ONCE: the decoder never ends; LOOP's rodio `repeat_infinite` would
        // keep every sample played to replay it (F482).
        commands.spawn((AudioPlayer(handle), PlaybackSettings::ONCE));
        sound.drivers.push(driver);
        sound.shared.push(shared);
    }
    println!(
        "tyre_audio version=2 event=queued rate={RATE} cars={cars} player=4_wheels,roll,peel,slide,skid,scrub opponents=wheel0,peel,slide,skid groups=Wheels,Skids,AI distance=presets fidelity=experimental"
    );
}

/// Car `k` of the shared world; car 0 is the player runtime.
fn runtime(driving: &super::Driving, car: usize) -> Option<&Runtime> {
    if car == 0 {
        Some(&driving.runtime)
    } else {
        driving.opponents.as_ref()?.multi.cars.get(car)
    }
}

/// Advance the drivers exactly once per successful vehicle tick; reset with the car.
fn tick(mut sound: ResMut<TyreSound>, driving: Res<super::Driving>, replay: Option<Res<super::replay::Replay>>) {
    let now = (driving.segment, driving.runtime.ticks);
    let sound = &mut *sound;
    // A replay's voices come from its frames (`replayed`); the live drivers
    // start again after it.
    if replay.is_some_and(|r| r.session.is_some()) {
        sound.last = None;
        return;
    }
    match sound.last {
        Some(last) if last == now => return,
        Some((segment, ticks)) if segment == now.0 && ticks + 1 == now.1 => {}
        _ => {
            for car in 0..sound.drivers.len() {
                sound.drivers[car] = sound.driver(car);
            }
        }
    }
    sound.last = Some(now);
    if now.1 == 0 {
        return;
    }
    for (car, (driver, shared)) in sound.drivers.iter_mut().zip(&sound.shared).enumerate() {
        let Some(runtime) = runtime(&driving, car) else {
            continue;
        };
        driver.tick(&Inputs {
            vehicle: &runtime.state.car.owner.vehicle,
            physical: &runtime.state.car.owner.physical,
            surfaces: runtime.surfaces(),
            delta: DELTA,
        });
        if let Ok(mut frame) = shared.lock() {
            frame.voices.push(driver.voices());
        }
    }
}

/// While a replay is shown: each car's driver runs once per replay tick
/// crossed this frame on the replayed words. The original records no tyre
/// sound; the port regenerates it from the replayed cars [I] (docs/REPLAY.md
/// 3.2).
fn replayed(mut sound: ResMut<TyreSound>, driving: Res<super::Driving>, listening: super::engine_sound::Listening) {
    let sound = &mut *sound;
    let Some(session) = listening.replay_session().filter(|s| !s.words.is_empty()) else {
        if !sound.replay_drivers.is_empty() {
            // Back to the live race: its drivers start again on the next tick
            // (`tick`); until then the replay's last voices must not sound.
            sound.replay_drivers.clear();
            let silent: Vec<_> = (0..sound.shared.len()).map(|car| sound.driver(car).voices()).collect();
            restart_voices(&sound.shared, &silent);
        }
        return;
    };
    if sound.replay_drivers.is_empty() {
        let drivers: Vec<Driver> = (0..sound.shared.len()).map(|car| sound.driver(car)).collect();
        // The live race's last voices are still queued (row 276): a shown
        // replay is audible at once, so they would sound until the first
        // crossed replay tick. Start every car from its new driver's.
        restart_voices(&sound.shared, &drivers.iter().map(Driver::voices).collect::<Vec<_>>());
        sound.replay_drivers = drivers;
    }
    for _ in 0..session.advanced {
        for (car, ((driver, shared), words)) in
            sound.replay_drivers.iter_mut().zip(&sound.shared).zip(&session.words).enumerate()
        {
            let Some(runtime) = runtime(&driving, car) else {
                continue;
            };
            driver.tick(&Inputs {
                vehicle: &words.vehicle,
                physical: &words.physical,
                surfaces: runtime.surfaces(),
                delta: DELTA,
            });
            if let Ok(mut frame) = shared.lock() {
                frame.voices.push(driver.voices());
            }
        }
    }
}

/// Replace each car's queued voices with `voices` (a new driver's), so the
/// decoders hold nothing from the previous source (live race or replay).
fn restart_voices(shared: &[Shared], voices: &[Voices]) {
    for (shared, voices) in shared.iter().zip(voices) {
        if let Ok(mut frame) = shared.lock() {
            frame.voices = Paced::new(*voices);
        }
    }
}

/// Car `car`'s pose, vehicle and physical words: the replayed ones while a
/// replay is shown, else the live runtime's.
fn car_words<'a>(
    replay: Option<&'a super::replay::Session>,
    car: usize,
    runtime: &'a Runtime,
) -> ([f32; 16], &'a [u32], &'a [u32]) {
    match replay.and_then(|s| s.words.get(car)) {
        Some(w) => (pose_of(&w.physical), &w.vehicle, &w.physical),
        None => (runtime.pose(), &runtime.state.car.owner.vehicle, &runtime.state.car.owner.physical),
    }
}

/// The pose words (physical `+1D0`).
fn pose_of(physical: &[u32]) -> [f32; 16] {
    std::array::from_fn(|i| physical.get(0x1d0 / 4 + i).map_or(0., |w| f32::from_bits(*w)))
}

/// Car `car`'s sounding tyre voices ask the shared voice pool for channels
/// (docs/AUDIO_RESEARCH.md §45): the loops are held at their full level
/// (voice + group + distance), the kick-up starts as a one-shot; a voice
/// without a channel is silenced through its backend level. The player's
/// tyres are Important, the opponents' Unimportant (4492D0, 449270). A lost
/// roll, peel, slide or scrub asks again every tick; a lost skid only on its
/// next start; a lost kick-up is gone.
fn pool_voices(
    pool: &mut VoicePool,
    pooled: &mut [[Pooled; VOICES]; 4],
    bank: &Bank,
    car: usize,
    voices: &Voices,
    levels: &mut Levels,
) {
    use grid_tools::audio_mix::{AI, SKIDS, WHEELS};
    let priority = if car == 0 { IMPORTANT } else { UNIMPORTANT };
    for (w, ((targets, buses), states)) in voices.iter().zip(levels.iter_mut()).zip(pooled.iter_mut()).enumerate() {
        for (v, ((voice, bus), state)) in targets.iter().zip(buses.iter_mut()).zip(states.iter_mut()).enumerate() {
            let key = voice_pool::key(Kind::Tyre, car, (w * VOICES + v) as u64);
            let Some(index) = voice.sample else {
                pool.release(key);
                *state = Pooled::default();
                continue;
            };
            let group = match (car, v) {
                (1.., _) => AI,
                (_, ROLL | KICK) => WHEELS,
                _ => SKIDS,
            } as u8;
            let level = voice.volume_db + *bus;
            let new = state.generation != Some(voice.generation);
            state.generation = Some(voice.generation);
            if v == KICK {
                if new {
                    let seconds = bank.samples.get(index).map_or(0., |pcm| pcm.len() as f32)
                        / bank.rates.get(index).map_or(1., |&r| r.max(1) as f32)
                        / voice.pitch.clamp(0.5, 2.);
                    pool.start_shot(key, priority, group, level, seconds);
                } else if !pool.playing(key) {
                    *bus = f32::NEG_INFINITY;
                }
                continue;
            }
            if new {
                state.lost = false;
            }
            if state.lost {
                *bus = f32::NEG_INFINITY;
                continue;
            }
            pool.hold(key, priority, group, level);
            if !pool.allowed(key) {
                *bus = f32::NEG_INFINITY;
                if v == SKID {
                    state.lost = true;
                    pool.release(key);
                }
            }
        }
    }
}

fn audibility(
    mut sound: ResMut<TyreSound>,
    driving: Res<super::Driving>,
    engine: Option<Res<super::engine_sound::EngineSound>>,
    listening: super::engine_sound::Listening,
    mut pool: ResMut<VoicePool>,
) {
    let sound = &mut *sound;
    let (trim, camera, modes) = (listening.trim(), listening.camera(), listening.modes());
    // A replay is heard from its replayed cars, at the replay level.
    let replay = listening.replay_session().filter(|s| !s.words.is_empty());
    let trim = match replay {
        Some(_) => trim + engine.as_ref().map_or(0., |e| e.replay_db()),
        None => trim,
    };
    let words = |car: usize, runtime| car_words(replay, car, runtime);
    let ear = listening.ear(&words(0, &driving.runtime).0);
    // The player's tyres are heard by the Car listener 43F7A0 at the car drawn this frame.
    let car_ear = listening.car_ear(match (replay, driving.shown_pose(0)) {
        (None, Some(shown)) => shown,
        _ => Mat4::from_cols_array(&words(0, &driving.runtime).0),
    });
    for (car, shared) in sound.shared.iter().enumerate() {
        let Some(runtime) = runtime(&driving, car) else {
            continue;
        };
        let (pose, vehicle, physical) = words(car, runtime);
        let from = if car == 0 { car_ear.position } else { ear };
        let distances = tyre_audio::wheel_positions(vehicle, physical).map(|p| Vec3::from_array(p).distance(from));
        let levels =
            tyre_audio::bus_levels(sound.table.as_deref(), &modes, camera, car == 0, trim, distances);
        // Opponents' tyres (AI group) are heard from the camera; the
        // player's four wheels are mixed into one source at the car's centre
        // heard by the Car listener [I: no per-wheel panning].
        if let Some(pan) = sound.pans.get(car) {
            // Where the car is drawn this frame, as its engine (row 154).
            let at = match (replay, driving.shown_pose(car)) {
                (None, Some(shown)) => shown.w_axis.truncate(),
                _ => Vec3::new(pose[12], pose[13], pose[14]),
            };
            pan.set(if car == 0 { car_ear.gains(at) } else { listening.heard(ear, at) });
            // The voice rows carry the nearest wheel's distance, the one the levels cull on.
            pan.locate(car as i32, distances.iter().copied().fold(f32::MAX, f32::min), tyre_audio::DISTANCES.iter().map(|d| d.1).fold(0., f32::max));
        }
        let mut levels = levels;
        if sound.pooled.len() <= car {
            sound.pooled.resize(car + 1, Default::default());
        }
        let drivers = if replay.is_some() && !sound.replay_drivers.is_empty() { &sound.replay_drivers } else { &sound.drivers };
        if let Some(driver) = drivers.get(car) {
            pool_voices(&mut pool, &mut sound.pooled[car], &sound.bank, car, &driver.voices(), &mut levels);
        }
        if let Ok(mut frame) = shared.lock() {
            frame.levels = levels;
        }
    }
    let audible = !engine.is_some_and(|e| e.muted)
        && driving.failure.is_none()
        && (replay.is_some() || !driving.paused && !listening.stopped(&driving));
    sound.audible.store(audible, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::audio::PlaybackMode;

    /// A replay's start (or end) drops the live race's queued voices: the
    /// decoder's next block is the new driver's, not the last skid (row 276).
    #[test]
    fn a_source_switch_drops_the_queued_voices() {
        let loud = Voice { sample: Some(0), generation: 7, volume_db: 0., pitch: 1. };
        let stale = [[loud; VOICES]; 4];
        let shared: Shared = Arc::new(Mutex::new(Frame {
            voices: Paced::new(stale),
            levels: [[0.; VOICES]; 4],
        }));
        for _ in 0..3 {
            shared.lock().unwrap().voices.push(stale);
        }
        let silent = [[Voice::default(); VOICES]; 4];
        restart_voices(std::slice::from_ref(&shared), &[silent]);
        let mut frame = shared.lock().unwrap();
        assert_eq!(frame.voices.queued(), 0);
        assert_eq!(frame.voices.take(), silent);
        assert_eq!(frame.voices.latest(), silent);
    }

    /// The voices never end; a looped player would keep every sample played
    /// so far (F482).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased sources; no audio device used"]
    fn endless_tyre_voices_play_once() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let bank = Bank::load(std::path::Path::new(&root)).unwrap();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<TyreSource>()
            .insert_resource(TyreSound::new(bank, None))
            .add_systems(Startup, start);
        app.update();
        let world = app.world_mut();
        let modes: Vec<PlaybackMode> = world
            .query::<&PlaybackSettings>()
            .iter(world)
            .map(|s| s.mode)
            .collect();
        assert_eq!(modes.len(), 1);
        assert!(modes.iter().all(|m| matches!(m, PlaybackMode::Once)));
    }
}
