//! Car collision sounds (docs/AUDIO_RESEARCH.md §9): once per vehicle tick
//! (as the engine and tyre parameters, F453) every car's solved contacts go
//! through the original's collision listener (`grid_tools::collision_audio`)
//! and the one-shots play on the player's Panel Coll group or the AI group,
//! with the A23B70 distance law; each car's scrape loop (453710/458780)
//! follows on the same groups. The player's damage and suspension sounds
//! (`grid_tools::damage_audio`, §27) use the same bank and mixer.
//! Presentation only, never feeds physics.
use bevy::{
    audio::{AddAudioSource, ChannelCount, SampleRate, Source},
    prelude::*,
};
use grid_tools::{
    audio_mix::{self, Table},
    collision_audio::{AI, Bank, Car, Heights, LOOP_SLOTS, Listener, Mixer, PANEL_COLL, TUMBLE, TUMBLE_SLOTS, WORLD_COLL, contacts_of},
    damage_audio::{self, Damage, Place},
    source_vehicle::{DELTA, Runtime, multi::Contacted},
    voice_pool::{IMPORTANT, UNIMPORTANT, VITAL, full_level_db},
};
use super::voice_pool::{self, Kind, VoicePool};
use std::{
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};

const RATE: u32 = grid_tools::engine_audio::RATE;

/// For the audio thread: a one-shot (variety, pitch, linear gain, pan),
/// loop slot k's level and pan (car k's scrape below `LOOP_SLOTS`), the
/// end of a loop, or every loop silent until its next level.
enum Start {
    Shot(String, f32, f32, super::voice_out::Gains),
    Scrape(usize, String, f32, f32, super::voice_out::Gains),
    Stop(usize),
    Hush,
}

#[derive(Resource)]
pub(crate) struct CollisionSound {
    bank: Arc<Bank>,
    table: Option<Arc<Table>>,
    listener: Listener,
    /// Heights per field model; `car_model[k]` selects car k's.
    heights: Vec<Heights>,
    car_model: Vec<usize>,
    /// Per field model: the carsetup EngineBay and Cockpit offsets.
    emitters: Vec<[[f32; 3]; 2]>,
    /// The player's damage sounds.
    damage: Damage,
    starts: Sender<Start>,
    last: Option<(u64, u64)>,
    /// The loops were hushed and no tick has run since.
    hushed: bool,
    /// One-shots waiting for the voice pool's verdict (`release_shots`).
    waiting: Vec<(u64, Start)>,
    shots: u64,
}

/// The track props' sounds (`audioProps.bin`).
#[derive(Resource)]
pub(crate) struct PropSounds(pub(crate) grid_tools::prop_audio::Table);

/// Every pooled collision sound's full level: volume + group + distance, the
/// floor beyond the variety's maximum distance (A23B70).
fn level_db(volume_db: f32, group_db: f32, distance_db: Option<f32>) -> f32 {
    full_level_db(volume_db + group_db + distance_db.unwrap_or(f32::NEG_INFINITY))
}

impl CollisionSound {
    /// A one-shot asks the shared voice pool for a channel (docs/AUDIO_RESEARCH.md
    /// §45); it reaches the audio thread only if the pool's next update grants
    /// one, as the original binds or drops a started voice in its next
    /// VoiceManager update (A32B70).
    fn shot(&mut self, pool: &mut VoicePool, car: usize, priority: u8, group: usize, level_db: f32, start: Start) {
        let seconds = match &start {
            Start::Shot(variety, pitch, ..) => self.bank.varieties.get(variety).map_or(0., |v| {
                v.samples
                    .iter()
                    .filter_map(|&s| self.bank.sounds.get(s))
                    .map(|s| s.pcm.len() as f32 / s.channels.max(1) as f32 / s.rate.max(1) as f32)
                    .fold(0., f32::max)
                    / pitch.clamp(0.5, 2.)
            }),
            _ => 0.,
        };
        self.shots += 1;
        let key = voice_pool::key(Kind::Collision, car, self.shots);
        pool.start_shot(key, priority, u8::try_from(group).unwrap_or(u8::MAX), level_db, seconds);
        self.waiting.push((key, start));
    }
    /// A loop (car k's scrape, the player's damage loops) holds a channel
    /// while it sounds; without one it plays silent.
    fn held_loop(&self, pool: &mut VoicePool, car: usize, slot: usize, priority: u8, group: usize, level_db: f32) -> bool {
        let key = voice_pool::key(Kind::Scrape, car, slot as u64);
        pool.hold(key, priority, u8::try_from(group).unwrap_or(u8::MAX), level_db);
        pool.allowed(key)
    }
}

/// The voice-pool key slot of a car's tumble loop (its scrape is 0, the
/// player's damage loops 1 + slot).
const TUMBLE_KEY: usize = 100;

/// Sends the one-shots the pool granted and forgets the ones it dropped.
fn release_shots(mut sound: ResMut<CollisionSound>, pool: Res<VoicePool>) {
    let sound = &mut *sound;
    for (key, start) in std::mem::take(&mut sound.waiting) {
        if pool.pending(key) {
            sound.waiting.push((key, start));
        } else if pool.granted().contains(&key) {
            let _ = sound.starts.send(start);
        }
    }
}

#[derive(Asset, TypePath)]
pub(crate) struct CollisionSource {
    bank: Arc<Bank>,
    starts: Mutex<Option<Receiver<Start>>>,
}
pub(crate) struct Decoder {
    mixer: Mixer,
    starts: Option<Receiver<Start>>,
    count: usize,
    /// The output layout's interleaving and the sends.
    out: super::voice_out::Out,
}
impl Iterator for Decoder {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if !self.out.frame_due() {
            return self.out.sample(|| None);
        }
        if self.count.is_multiple_of(64)
            && let Some(starts) = &self.starts
        {
            while let Ok(start) = starts.try_recv() {
                match start {
                    Start::Shot(variety, pitch, gain, pan) => {
                        self.mixer.start(&variety, pitch, gain, pan);
                    }
                    Start::Scrape(slot, variety, pitch, gain, pan) => self.mixer.looped(slot, &variety, pitch, gain, pan),
                    Start::Stop(slot) => self.mixer.stop(slot),
                    Start::Hush => self.mixer.hush(),
                }
            }
        }
        self.count = self.count.wrapping_add(1);
        let mixer = &mut self.mixer;
        self.out.sample(|| Some(mixer.sample_frame()))
    }
}
impl Source for Decoder {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        self.out.channel_count()
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(RATE).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
impl Decodable for CollisionSource {
    type Decoder = Decoder;
    fn decoder(&self) -> Decoder {
        Decoder {
            mixer: super::voice_out::with_channels(Mixer::new(self.bank.clone(), RATE), Mixer::set_channels),
            starts: self.starts.lock().ok().and_then(|mut s| s.take()),
            count: 0,
            out: super::voice_out::Out::spatial("collision").group(super::voice_out::FilterGroup::InCar),
        }
    }
}

pub(crate) fn install(
    app: &mut App,
    bank: Arc<Bank>,
    table: Option<Arc<Table>>,
    heights: Vec<Heights>,
    emitters: Vec<[[f32; 3]; 2]>,
    car_model: Vec<usize>,
) {
    app.add_audio_source::<CollisionSource>();
    install_systems(app, bank, table, heights, emitters, car_model);
}
/// `install` without the device playback (the race-start mix test).
pub(crate) fn install_systems(
    app: &mut App,
    bank: Arc<Bank>,
    table: Option<Arc<Table>>,
    heights: Vec<Heights>,
    emitters: Vec<[[f32; 3]; 2]>,
    car_model: Vec<usize>,
) {
    let (starts, receiver) = channel();
    let source = CollisionSource { bank: bank.clone(), starts: Mutex::new(Some(receiver)) };
    app.insert_resource(CollisionSound {
        listener: Listener::new(bank.clone()),
        bank,
        table,
        heights,
        car_model,
        emitters,
        damage: Damage::default(),
        starts,
        last: None,
        hushed: false,
        waiting: Vec::new(),
        shots: 0,
    })
    .insert_resource(PendingSource(Some(source)))
    .init_resource::<GlassBreaks>()
    .init_resource::<PartSeparations>()
    .add_systems(Startup, start)
    .add_systems(FixedUpdate, tick.after(super::drive_tick))
    .add_systems(Update, (audibility, replayed.after(super::replay::control), release_shots).in_set(super::engine_sound::Hear));
    super::engine_sound::order_hearing(app);
    voice_pool::install(app);
}

/// Backlog row 95: the scrape and damage loops follow the vehicle
/// ticks, so once the ticks stop (the frozen race end after a wreck or the
/// last finish, pause, a drive failure) they would loop at their last level
/// until exit. The original keeps simulating, so 458780 fades a resting
/// car's scrape to −48 dB, and its Paused mode drops the car groups to
/// −48 dB [O, AUDIO_RESEARCH §29]. Here they glide to silence when the ticks
/// stop, as the engine and tyre voices do (F434), and return with the next
/// tick's levels.
fn audibility(mut sound: ResMut<CollisionSound>, driving: Res<super::Driving>, listening: super::engine_sound::Listening) {
    let audible = !driving.paused && driving.failure.is_none() && !listening.stopped(&driving);
    if !audible && !sound.hushed {
        let _ = sound.starts.send(Start::Hush);
        sound.hushed = true;
        log_line!("collision_audio version=2 event=hush paused={} failure={}", driving.paused, driving.failure.is_some());
    }
}

/// A loop on slot 0 at `gain`, as a tick sends a scrape (tests).
#[cfg(test)]
pub(crate) fn test_loop(sound: &CollisionSound, gain: f32) {
    let variety = sound.bank.varieties.iter().find(|(_, v)| !v.samples.is_empty()).map(|(k, _)| k.clone()).unwrap();
    let _ = sound.starts.send(Start::Scrape(0, variety, 1., gain, super::voice_out::front([1.; 2])));
}

#[derive(Resource)]
struct PendingSource(Option<CollisionSource>);

/// Windows that cracked or smashed since the last tick, as (car, window in
/// `WINDOWS` order, smashed): the damage parts' glass found from the
/// deformation, the "game broadcaster" messages 43CE90 plays.
#[derive(Resource, Default)]
pub(crate) struct GlassBreaks(pub(crate) Vec<(usize, usize, bool)>);

/// Parts that came off since the last tick, as (car, original part id, the
/// part's world centre): the damage code's separation callback 43D850.
#[derive(Resource, Default)]
pub(crate) struct PartSeparations(pub(crate) Vec<(usize, u32, [f32; 3])>);

fn start(mut commands: Commands, mut pending: ResMut<PendingSource>, mut assets: ResMut<Assets<CollisionSource>>) {
    if let Some(source) = pending.0.take() {
        // ONCE: the decoder never ends; LOOP's rodio `repeat_infinite` would
        // keep every sample played to replay it (F482).
        commands.spawn((AudioPlayer(assets.add(source)), PlaybackSettings::ONCE));
        println!(
            "collision_audio version=2 event=queued rate={RATE} groups=PanelColl,AI impacts=front_back,sides,roof sweeteners=low,high scrapes=loop"
        );
    }
}

/// Once per successful vehicle tick: every car's contacts. The listener's
/// one-shots are also kept for the replay (`replay::PendingShots`), as the
/// original's collision messages are recorded into its replay channel
/// (42D580 → 0x68A580).
pub(crate) fn tick(
    mut sound: ResMut<CollisionSound>,
    (mut glass, mut separations): (ResMut<GlassBreaks>, ResMut<PartSeparations>),
    driving: Res<super::Driving>,
    listening: super::engine_sound::Listening,
    mut pending: Option<ResMut<super::replay::PendingShots>>,
    mut pool: ResMut<VoicePool>,
    prop_sounds: Option<Res<PropSounds>>,
) {
    let now = (driving.segment, driving.runtime.ticks);
    if sound.last.is_some_and(|(segment, _)| segment != now.0) {
        // A new segment: the player's damage voices start again.
        sound.damage = Damage::default();
        for slot in 0..damage_audio::SLOTS {
            let _ = sound.starts.send(Start::Stop(LOOP_SLOTS + slot));
        }
    }
    if sound.last == Some(now) || now.1 == 0 || driving.paused || driving.failure.is_some() {
        sound.last = Some(now);
        return;
    }
    sound.last = Some(now);
    sound.hushed = false;
    let sound = &mut *sound;
    sound.listener.tick(DELTA);
    let mut cars: Vec<(&Runtime, Vec<(grid_tools::body_impacts::Impact, Contacted)>)> = Vec::new();
    match &driving.opponents {
        Some(o) => {
            for (k, runtime) in std::iter::once(&driving.runtime).chain(o.multi.cars.iter().skip(1)).enumerate() {
                cars.push((runtime, o.multi.contact_impacts(k)));
            }
        }
        None => cars.push((&driving.runtime, driving.runtime.contact_impacts())),
    }
    let (trim, camera, modes) = (listening.trim(), listening.camera(), listening.modes());
    // The player's groups are heard by the Car listener 43F7A0 at the car drawn this frame,
    // the AI group and WorldColl by the camera listener (433AA0, car_listener.rs).
    let tick_pose = Mat4::from_cols_array(&driving.runtime.pose());
    let camera_ear = listening.camera_ear(tick_pose);
    let car_ear = listening.car_ear(driving.shown_pose(0).unwrap_or(tick_pose));
    let group_db = |sound: &CollisionSound, group: usize| {
        sound.table.as_ref().map_or(-9., |t| modes.group_db(t, camera, group, trim))
    };
    for (k, (runtime, impacts)) in cars.into_iter().enumerate() {
        let model = sound.car_model.get(k).copied().unwrap_or(0);
        let Some(&heights) = sound.heights.get(model) else { continue };
        let solved: Vec<_> = impacts.iter().map(|(x, _)| *x).collect();
        let car = Car::of(runtime, heights, k == 0, &solved);
        let position = Vec3::new(car.pose[12], car.pose[13], car.pose[14]);
        // The player's groups use the Car listener, the AI group the camera (433AA0).
        let listener = if k == 0 { car_ear } else { camera_ear };
        let mut plays = Vec::new();
        // Each play's pool priority (docs/AUDIO_RESEARCH.md §45): car contacts
        // and crash impacts Vital, the landing Important, the displacement Unimportant,
        // the glass the car's +0xA3C4 (player Important, AI Unimportant).
        let mut priorities: Vec<u8> = Vec::new();
        let car_priority = if k == 0 { IMPORTANT } else { UNIMPORTANT };
        // The first one-shot of a call that set the Crashed mix carries the
        // message's Crashed flag (+0x24) into the replay [I: one per call;
        // the mix is set once per tick either way].
        let mut crashed_at = None;
        if !impacts.is_empty() {
            let contacts = contacts_of(runtime, &car, &impacts);
            let table = sound.table.clone();
            let mut crashed = false;
            let mut crash = || {
                let set = table.as_deref().is_some_and(|t| listening.crash(t));
                crashed |= set;
                set
            };
            sound.listener.contacts_crashing(k, &car, &contacts, &mut crash, &mut plays);
            priorities.resize(plays.len(), VITAL);
            if crashed && !plays.is_empty() {
                crashed_at = Some(0);
            }
        }
        // 455FA0: the landing after airtime.
        let airborne = grid_tools::collision_audio::airborne(runtime);
        {
            let table = sound.table.clone();
            let first = plays.len();
            let mut crashed = false;
            let mut crash = || {
                let set = table.as_deref().is_some_and(|t| listening.crash(t));
                crashed |= set;
                set
            };
            sound.listener.landing(k, &car, airborne, DELTA, &mut crash, &mut plays);
            priorities.resize(plays.len(), IMPORTANT);
            if crashed && plays.len() > first {
                crashed_at.get_or_insert(first);
            }
        }
        // 4486E0: the player's yaw/pitch displacement.
        if k == 0 {
            let omega = grid_tools::collision_audio::angular_velocity(runtime);
            sound.listener.displacement(&car, omega, &mut plays);
            priorities.resize(plays.len(), UNIMPORTANT);
        }
        // 455FA0 → 454560: the tumble loop at the cockpit, on group slot +0
        // (Panel Coll for the player, AI otherwise) at the car's +0xA3C4
        // priority; once started it is never stopped (§17.3). Below the
        // quietest level it holds no channel [I].
        let omega = grid_tools::collision_audio::angular_velocity(runtime);
        if let Some(x) = sound.listener.tumble(k, airborne, omega)
            && let Some(curve) = sound.bank.infos.get(TUMBLE)
            && let Some(variety) = sound.bank.varieties.get(&curve.variety)
        {
            let (volume_db, pitch) = curve.at(x);
            let offsets = sound.emitters.get(model).copied().unwrap_or([[0., 0., 2.], [0., 0.5, 0.]]);
            let at = Mat4::from_cols_array(&car.pose).transform_point3(Vec3::from_array(offsets[1]));
            let group_id = if k == 0 { PANEL_COLL } else { AI };
            let distance_db = audio_mix::distance_db(at.distance(listener.position), variety.min_distance, variety.max_distance);
            let group = group_db(sound, group_id);
            let level = level_db(volume_db, group, distance_db);
            let heard = volume_db >= grid_tools::collision_audio::QUIETEST
                && sound.held_loop(&mut pool, k, TUMBLE_KEY, car_priority, group_id, level);
            let gain = if heard { audio_mix::backend_gain(volume_db, group, distance_db) } else { 0. };
            let pan = listener.gains(at);
            let _ = sound.starts.send(Start::Scrape(TUMBLE_SLOTS + k, curve.variety.clone(), pitch, gain, pan));
        }
        // 43CE90: cracked and smashed windows.
        for &(_, window, smashed) in glass.0.iter().filter(|(car, ..)| *car == k) {
            sound.listener.glass(&car, window, smashed, &mut plays);
        }
        // 43D850 → 43BB10: parts that came off.
        for &(_, id, position) in separations.0.iter().filter(|(car, ..)| *car == k) {
            sound.listener.separation(&car, id, position, &mut plays);
        }
        priorities.resize(plays.len(), car_priority);
        // 458780 after the step: the scrape loop's level, pitch and place.
        if let Some(voice) = sound.listener.scrape_frame(k, &car)
            && let Some(variety) = sound.bank.varieties.get(&voice.variety)
        {
            let distance = (position + Vec3::from_array(voice.offset)).distance(listener.position);
            let distance_db = audio_mix::distance_db(distance, variety.min_distance, variety.max_distance);
            let group = group_db(sound, voice.group);
            let level = level_db(voice.volume_db, group, distance_db);
            let gain = if sound.held_loop(&mut pool, k, 0, car_priority, voice.group, level) {
                audio_mix::backend_gain(voice.volume_db, group, distance_db)
            } else {
                0.
            };
            let pan = listener.gains(position + Vec3::from_array(voice.offset));
            let _ = sound.starts.send(Start::Scrape(k, voice.variety, voice.pitch, gain, pan));
        }
        // 457BE0's player calls: suspension, engine, brake and steering damage.
        if k == 0 {
            let input = damage_audio::Input::vehicle(&runtime.state.car.owner.vehicle, runtime.velocity());
            let frame = sound.damage.frame(&sound.bank, &mut sound.listener, &input, DELTA);
            let pose = Mat4::from_cols_array(&car.pose);
            let offsets = sound.emitters.get(model).copied().unwrap_or([[0., 0., 2.], [0., 0.5, 0.]]);
            let wheels = runtime.wheels();
            let place = |p: Place| {
                pose.transform_point3(Vec3::from_array(match p {
                    Place::EngineBay => offsets[0],
                    Place::Cockpit => offsets[1],
                    Place::Wheel(i) => wheels[i.min(3)].anchor,
                }))
            };
            // Engine, Other Mech and Displacement are the player's groups: the Car listener.
            let heard_from = |group: usize| {
                if super::car_listener::CAR_GROUPS.contains(&group) { car_ear } else { camera_ear }
            };
            for slot in frame.stops {
                pool.release(voice_pool::key(Kind::Scrape, 0, (1 + slot) as u64));
                let _ = sound.starts.send(Start::Stop(LOOP_SLOTS + slot));
            }
            for l in frame.loops {
                let Some(variety) = sound.bank.varieties.get(&l.variety) else { continue };
                let (at, from) = (place(l.place), heard_from(l.group));
                let distance_db =
                    audio_mix::distance_db(at.distance(from.position), variety.min_distance, variety.max_distance);
                let group = group_db(sound, l.group);
                let level = level_db(l.volume_db, group, distance_db);
                let gain = if sound.held_loop(&mut pool, 0, 1 + l.slot, IMPORTANT, l.group, level) {
                    audio_mix::backend_gain(l.volume_db, group, distance_db)
                } else {
                    0.
                };
                let pan = from.gains(at);
                let _ = sound.starts.send(Start::Scrape(LOOP_SLOTS + l.slot, l.variety, l.pitch, gain, pan));
            }
            for shot in frame.shots {
                let Some(variety) = sound.bank.varieties.get(&shot.variety) else { continue };
                let (at, from) = (place(shot.place), heard_from(shot.group));
                let distance_db =
                    audio_mix::distance_db(at.distance(from.position), variety.min_distance, variety.max_distance);
                let group = group_db(sound, shot.group);
                let gain = audio_mix::backend_gain(shot.volume_db, group, distance_db);
                if gain > 0. {
                    let pan = from.gains(at);
                    let level = level_db(shot.volume_db, group, distance_db);
                    let start = Start::Shot(shot.variety, shot.pitch, gain, pan);
                    sound.shot(&mut pool, 0, IMPORTANT, shot.group, level, start);
                }
            }
        }
        for (i, (play, priority)) in plays.into_iter().zip(priorities).enumerate() {
            if let Some(pending) = pending.as_mut() {
                pending.push(super::replay::frame::Shot {
                    car: u8::try_from(k).unwrap_or(u8::MAX),
                    variety: play.variety.clone(),
                    volume_db: play.volume_db,
                    pitch: play.pitch,
                    position: play.position,
                    group: u8::try_from(play.group).unwrap_or(0).min(127),
                    crashed: crashed_at == Some(i),
                });
            }
            let Some(variety) = sound.bank.varieties.get(&play.variety) else { continue };
            let distance = Vec3::from_array(play.position).distance(listener.position);
            let distance_db = audio_mix::distance_db(distance, variety.min_distance, variety.max_distance);
            let group = group_db(sound, play.group);
            let gain = audio_mix::backend_gain(play.volume_db, group, distance_db);
            if gain > 0. {
                // The contact relative to the listener: the player's hits
                // from the car (Car listener), AI cars' from the camera.
                let pan = listener.gains(Vec3::from_array(play.position));
                listener.note("impact", Vec3::from_array(play.position), gain);
                let level = level_db(play.volume_db, group, distance_db);
                let start = Start::Shot(play.variety, play.pitch, gain, pan);
                sound.shot(&mut pool, k, priority, play.group, level, start);
            }
        }
    }
    glass.0.clear();
    separations.0.clear();
    // §53: the props hit, broken and uprooted this tick: World Coll, heard
    // from the camera, Important.
    let Some(prop_sounds) = prop_sounds else { return };
    let (world, bodies, track) = match &driving.opponents {
        Some(o) => (o.multi.dynamic_props(), o.multi.bodies(), driving.runtime.track()),
        None => (driving.runtime.dynamic_props(), driving.runtime.bodies(), driving.runtime.track()),
    };
    let Some(world) = world else { return };
    let mut plays = Vec::new();
    grid_tools::prop_audio::step(&prop_sounds.0, &mut sound.listener, world, track.props(), bodies, &mut plays);
    for (k, play) in plays {
        if let Some(pending) = pending.as_mut() {
            pending.push(super::replay::frame::Shot {
                car: u8::try_from(k).unwrap_or(u8::MAX),
                variety: play.variety.clone(),
                volume_db: play.volume_db,
                pitch: play.pitch,
                position: play.position,
                group: u8::try_from(play.group).unwrap_or(0).min(127),
                crashed: false,
            });
        }
        let Some(variety) = sound.bank.varieties.get(&play.variety) else { continue };
        let at = Vec3::from_array(play.position);
        let distance_db =
            audio_mix::distance_db(at.distance(camera_ear.position), variety.min_distance, variety.max_distance);
        let group = group_db(sound, play.group);
        let gain = audio_mix::backend_gain(play.volume_db, group, distance_db);
        if gain > 0. {
            let pan = camera_ear.gains(at);
            camera_ear.note("prop", at, gain);
            let level = level_db(play.volume_db, group, distance_db);
            let start = Start::Shot(play.variety, play.pitch, gain, pan);
            sound.shot(&mut pool, k, IMPORTANT, play.group, level, start);
        }
    }
}

/// A replay's collision one-shots: those of the frames crossed forward this
/// frame (`replay::Session::heard`), heard as the live ones are (the player's
/// from the replayed car, the AI group's from the camera) at the replay level
/// (0x4430C0). The original re-dispatches its recorded collision channel
/// (0x694190 → 0x693080) to the live handler 436300 [D static]; whether its
/// role check lets them sound on playback is capture-only (docs/REPLAY.md 2.7).
fn replayed(
    mut sound: ResMut<CollisionSound>,
    engine: Option<Res<super::engine_sound::EngineSound>>,
    listening: super::engine_sound::Listening,
    mut pool: ResMut<VoicePool>,
) {
    let sound = &mut *sound;
    let Some(session) = listening.replay_session() else { return };
    let Some(player) = session.shown.as_ref().and_then(|s| s.cars.first()) else { return };
    if session.heard.is_empty() {
        return;
    }
    let pose = player.pose.to_mat4();
    let (camera_ear, car_ear) = (listening.camera_ear(pose), listening.car_ear(pose));
    let replay_db = engine.as_ref().map_or(0., |e| e.replay_db());
    let (trim, camera, modes) = (listening.trim() + replay_db, listening.camera(), listening.modes());
    for shot in &session.heard {
        let Some(variety) = sound.bank.varieties.get(&shot.variety) else { continue };
        // A prop's sound (World Coll) is the camera's whichever car hit it.
        let own = shot.car == 0 && usize::from(shot.group) != WORLD_COLL;
        let listener = if own { car_ear } else { camera_ear };
        let at = Vec3::from_array(shot.position);
        let group = sound.table.as_ref().map_or(-9., |t| modes.group_db(t, camera, usize::from(shot.group), trim));
        let distance_db =
            audio_mix::distance_db(at.distance(listener.position), variety.min_distance, variety.max_distance);
        let gain = audio_mix::backend_gain(shot.volume_db, group, distance_db);
        if gain > 0. {
            let pan = listener.gains(at);
            // The replay's collision sounds are Important (its own handler).
            let level = level_db(shot.volume_db, group, distance_db);
            let start = Start::Shot(shot.variety.clone(), shot.pitch, gain, pan);
            sound.shot(&mut pool, usize::from(shot.car), IMPORTANT, usize::from(shot.group), level, start);
        }
        // 436300: a Crashed message sets the Crashed mix for 0.2 s.
        if shot.crashed
            && let Some(table) = &sound.table
        {
            listening.crash(table);
        }
    }
}
