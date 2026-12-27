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
    audio_mix::{self, FilterGroup, Table},
    collision_audio::{AI, Bank, Car, EXTRA_SLOTS, Heights, LOOP_SLOTS, Listener, Mixer, PANEL_COLL, Play, TUMBLE, TUMBLE_SLOTS, WORLD_COLL, contacts_of},
    damage_audio::{self, Condition, Damage, Failures, Place},
    extra_damage_audio::{self as extra, Extra, Touching},
    source_vehicle::{DELTA, Runtime, multi::Contacted},
    voice_pool::{IMPORTANT, UNIMPORTANT, VITAL, full_level_db},
};
use super::{replay, voice_pool::{self, Kind, VoicePool}};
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
    /// Per field model: the carsetup EngineBay, Cockpit and GearBox offsets.
    emitters: Vec<[[f32; 3]; 3]>,
    /// Per field model: its front and rear bumper are chrome steel.
    steel: Vec<[bool; 2]>,
    /// Every car's extra damage sounds; empty while they are off.
    extra: Vec<Extra>,
    /// The player's damage sounds.
    damage: Damage,
    /// Each car's tyres, wheels, engine and gearbox as last heard.
    failures: Vec<Failures>,
    /// The shown replay's own loop state; `None` without a replay.
    replay: Option<ReplayLoops>,
    starts: Starts,
    last: Option<(u64, u64)>,
    /// The loops were hushed and no tick has run since.
    hushed: bool,
    /// One-shots waiting for the voice pool's verdict (`release_shots`).
    waiting: Vec<(u64, FilterGroup, Start)>,
    shots: u64,
}

/// The two voices these sounds are mixed in, one per camera filter group: the
/// cockpit view dulls the engine's damage and the opponents' hits twice as
/// much as the player's own hits, wheels and displacements (0x4283C0).
struct Starts([Sender<Start>; 2]);
impl Starts {
    fn send(&self, filter: FilterGroup, start: Start) {
        let _ = self.0[filter as usize].send(start);
    }
    /// The end of loop `slot`, whichever voice plays it.
    fn stop(&self, slot: usize) {
        self.0.iter().for_each(|s| drop(s.send(Start::Stop(slot))));
    }
}

/// A model's EngineBay, Cockpit and GearBox offsets without its engine bank.
pub(crate) const OFFSETS: [[f32; 3]; 3] = [[0., 0., 2.], [0., 0.5, 0.], [0., 0.2, 1.]];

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
        self.waiting.push((key, FilterGroup::of(group), start));
    }
    /// A loop (car k's scrape, the player's damage loops) holds a channel
    /// while it sounds; without one it plays silent.
    fn held_loop(&self, pool: &mut VoicePool, car: usize, slot: usize, priority: u8, group: usize, level_db: f32) -> bool {
        let key = voice_pool::key(Kind::Scrape, car, slot as u64);
        pool.hold(key, priority, u8::try_from(group).unwrap_or(u8::MAX), level_db);
        pool.allowed(key)
    }
    /// Car `k`'s carsetup EngineBay, Cockpit and GearBox offsets.
    fn offsets(&self, k: usize) -> [[f32; 3]; 3] {
        let model = self.car_model.get(k).copied().unwrap_or(0);
        self.emitters.get(model).copied().unwrap_or(OFFSETS)
    }
    /// 455FA0 → 454560: car `k`'s tumble loop at level `x`, at the cockpit, on
    /// group slot +0 (Panel Coll for the player, AI otherwise) at the car's
    /// +0xA3C4 priority; once started it is never stopped (§17.3). Below the
    /// quietest level it holds no channel [I].
    fn tumble_loop(&self, pool: &mut VoicePool, k: usize, x: f32, on: &Emitters, hearing: &Hearing) {
        let Some(curve) = self.bank.infos.get(TUMBLE) else { return };
        let Some(variety) = self.bank.varieties.get(&curve.variety) else { return };
        let (volume_db, pitch) = curve.at(x);
        let (group_id, listener, priority) = if k == 0 {
            (PANEL_COLL, hearing.car, IMPORTANT)
        } else {
            (AI, hearing.camera, UNIMPORTANT)
        };
        let at = on.at(Place::Cockpit);
        let distance_db = audio_mix::distance_db(at.distance(listener.position), variety.min_distance, variety.max_distance);
        let group = (hearing.group_db)(group_id);
        let level = level_db(volume_db, group, distance_db);
        let heard = volume_db >= grid_tools::collision_audio::QUIETEST
            && self.held_loop(pool, k, TUMBLE_KEY, priority, group_id, level);
        let gain = if heard { audio_mix::backend_gain(volume_db, group, distance_db) } else { 0. };
        let start = Start::Scrape(TUMBLE_SLOTS + k, curve.variety.clone(), pitch, gain, listener.gains(at));
        self.starts.send(FilterGroup::of(group_id), start);
    }
    /// The player's damage loops at their levels.
    fn damage_loops(&self, pool: &mut VoicePool, loops: &[damage_audio::Loop], on: &Emitters, hearing: &Hearing) {
        self.car_loops(pool, 0, (1, LOOP_SLOTS), loops, on, hearing);
    }
    /// Loops of car `k`; `first` is the voice pool's and the mixer's slot of loop slot 0.
    fn car_loops(&self, pool: &mut VoicePool, k: usize, first: (usize, usize), loops: &[damage_audio::Loop], on: &Emitters, hearing: &Hearing) {
        for l in loops {
            let Some(variety) = self.bank.varieties.get(&l.variety) else { continue };
            let (at, from) = (on.at(l.place), hearing.of(l.group));
            let distance_db =
                audio_mix::distance_db(at.distance(from.position), variety.min_distance, variety.max_distance);
            let group = (hearing.group_db)(l.group);
            let level = level_db(l.volume_db, group, distance_db);
            let gain = if self.held_loop(pool, k, first.0 + l.slot, car_priority(k), l.group, level) {
                audio_mix::backend_gain(l.volume_db, group, distance_db)
            } else {
                0.
            };
            let pan = from.gains(at);
            from.note(&l.variety, at, gain);
            self.starts.send(FilterGroup::of(l.group), Start::Scrape(first.1 + l.slot, l.variety.clone(), l.pitch, gain, pan));
        }
    }
    /// One-shots of car `k`: the player's damage and suspension, every car's flat tyres.
    fn damage_shots(&mut self, pool: &mut VoicePool, k: usize, shots: Vec<damage_audio::Shot>, on: &Emitters, hearing: &Hearing) {
        for shot in shots {
            let Some(variety) = self.bank.varieties.get(&shot.variety) else { continue };
            let (at, from) = (on.at(shot.place), hearing.of(shot.group));
            let distance_db =
                audio_mix::distance_db(at.distance(from.position), variety.min_distance, variety.max_distance);
            let group = (hearing.group_db)(shot.group);
            let gain = audio_mix::backend_gain(shot.volume_db, group, distance_db);
            if gain > 0. {
                let pan = from.gains(at);
                let level = level_db(shot.volume_db, group, distance_db);
                let start = Start::Shot(shot.variety, shot.pitch, gain, pan);
                self.shot(pool, k, car_priority(k), shot.group, level, start);
            }
        }
    }
    /// Ends the player's damage loops in `slots`.
    fn stop_damage(&self, pool: &mut VoicePool, slots: impl IntoIterator<Item = usize>) {
        for slot in slots {
            pool.release(voice_pool::key(Kind::Scrape, 0, (1 + slot) as u64));
            self.starts.stop(LOOP_SLOTS + slot);
        }
    }
    /// Car `k`'s extra damage sounds of one frame: `loops` at their levels, and what `frame` stops
    /// and starts.
    fn extra_sounds(&mut self, pool: &mut VoicePool, k: usize, loops: &[damage_audio::Loop], frame: damage_audio::Frame, on: &Emitters, hearing: &Hearing) {
        self.stop_extra(pool, k, frame.stops);
        self.car_loops(pool, k, (EXTRA_KEY, EXTRA_SLOTS + k * extra::SLOTS), loops, on, hearing);
        self.damage_shots(pool, k, frame.shots, on, hearing);
    }
    fn stop_extra(&self, pool: &mut VoicePool, k: usize, slots: impl IntoIterator<Item = usize>) {
        for slot in slots {
            pool.release(voice_pool::key(Kind::Scrape, k, (EXTRA_KEY + slot) as u64));
            self.starts.stop(EXTRA_SLOTS + k * extra::SLOTS + slot);
        }
    }
    /// Ends every loop a replay started (it closed or jumped).
    fn stop_replay(&self, pool: &mut VoicePool, replay: &ReplayLoops) {
        self.stop_damage(pool, 0..damage_audio::SLOTS);
        for k in 0..replay.tumble.len() {
            pool.release(voice_pool::key(Kind::Scrape, k, TUMBLE_KEY as u64));
            self.starts.stop(TUMBLE_SLOTS + k);
            self.stop_extra(pool, k, 0..extra::SLOTS);
        }
    }
}

/// A car's +0xA3C4: the player's sounds are Important, the others' not.
fn car_priority(k: usize) -> u8 {
    if k == 0 { IMPORTANT } else { UNIMPORTANT }
}

/// What car `k` drags over the road and the ground under its flat tyres (`extra_damage_audio`).
fn touching(driving: &super::Driving, bank: &Bank, k: usize, runtime: &Runtime, steel: [bool; 2]) -> Touching {
    let mut out = Touching::default();
    let props = match &driving.opponents {
        Some(o) => o.multi.dynamic_props(),
        None => driving.runtime.dynamic_props(),
    };
    let pose = Mat4::from_cols_array(&runtime.pose());
    for ride in props.iter().flat_map(|p| &p.rides).filter(|r| r.car == k) {
        let speed = Vec3::from_array(ride.velocity).length();
        let out_of = Vec3::from_array(ride.point) - pose.w_axis.truncate();
        let place = [pose.x_axis, pose.z_axis].map(|axis| out_of.dot(axis.truncate()));
        let material = extra::material(ride.part, steel);
        let ground = driving.runtime.track_surface_at(ride.point, ride.normal);
        out.slide(material, speed, place, extra::soft(bank, ground, material != extra::Material::Body));
    }
    let words = &runtime.state.car.owner.vehicle;
    for i in (0..4).filter(|&i| Condition::vehicle(words).flat[i]) {
        let token = words[(0x1990 + 0x150 * i + 0xc0) / 4];
        if extra::soft(bank, runtime.surfaces().mechanics_name(token), true) {
            out.soft_wheel(i);
        }
    }
    out
}

/// Who hears a sound this frame, and the group levels.
struct Hearing<'a> {
    camera: super::car_listener::Ear,
    car: super::car_listener::Ear,
    group_db: &'a dyn Fn(usize) -> f32,
}
impl Hearing<'_> {
    /// The player's groups are the Car listener's, the rest the camera's.
    fn of(&self, group: usize) -> super::car_listener::Ear {
        if super::car_listener::CAR_GROUPS.contains(&group) { self.car } else { self.camera }
    }
}

/// Where a car's sounds sit: its pose, its carsetup EngineBay, Cockpit and
/// GearBox offsets and its wheels' anchors.
struct Emitters {
    pose: Mat4,
    offsets: [[f32; 3]; 3],
    wheels: [[f32; 3]; 4],
}
impl Emitters {
    fn at(&self, place: Place) -> Vec3 {
        self.pose.transform_point3(Vec3::from_array(match place {
            Place::EngineBay => self.offsets[0],
            Place::Cockpit => self.offsets[1],
            Place::Gearbox => self.offsets[2],
            Place::Wheel(i) => self.wheels[i.min(3)],
            Place::At(at) => at,
        }))
    }
}

/// The loops of a shown replay, run on its recorded cars once per crossed
/// vehicle tick. The original's audio manager keeps its frame call in the
/// replay state (scheduler mask 0x3F) and its vehicle channel restores the
/// damage levels, pedals, wheels and velocities, so 457BE0 plays every car's
/// tumble and the player's damage and suspension sounds there too; its
/// contacts come from the physics, which the replay does not run (mask 2), so
/// no car scrapes (docs/REPLAY.md 2.7). The live race's own state waits
/// untouched for the replay to close.
struct ReplayLoops {
    listener: Listener,
    damage: Damage,
    input: damage_audio::Input,
    /// Replay time (s) of the last frame.
    time: f64,
    /// The player's loops and each car's tumble level at the last tick.
    loops: Vec<damage_audio::Loop>,
    tumble: Vec<Option<f32>>,
    /// Each car's extra damage sounds and their loops at the last tick.
    extra: Vec<(Extra, Vec<damage_audio::Loop>)>,
}
impl ReplayLoops {
    fn new(bank: Arc<Bank>, cars: &[replay::frame::Car], time: f64) -> Self {
        let input = cars.first().map(replayed_input).unwrap_or_default();
        Self {
            listener: Listener::new(bank),
            damage: Damage::starting(&input),
            input,
            time,
            loops: Vec::new(),
            tumble: vec![None; cars.len()],
            extra: vec![Default::default(); cars.len()],
        }
    }
    /// The replay went backwards, looped or skipped more than it plays.
    fn jumped(&self, time: f64) -> bool {
        let ticks = (time - self.time) / f64::from(DELTA);
        !(0. ..=f64::from(replay::MAX_ADVANCED) + 1.).contains(&ticks)
    }
    /// `advanced` vehicle ticks up to the cars shown at `time`; the loops to
    /// stop and the one-shots to start.
    fn step(&mut self, bank: &Bank, cars: &[replay::frame::Car], time: f64, advanced: u32) -> damage_audio::Frame {
        let mut out = damage_audio::Frame::default();
        self.time = time;
        let Some(player) = cars.first() else { return out };
        let to = replayed_input(player);
        for i in 1..=advanced {
            self.listener.tick(DELTA);
            for (k, (car, level)) in cars.iter().zip(&mut self.tumble).enumerate() {
                let airborne = car.effects.wheels.iter().all(|w| w.token == 0);
                *level = self.listener.tumble(k, airborne, car.effects.angular_velocity.to_array());
            }
            let input = self.input.toward(&to, i as f32 / advanced as f32);
            let frame = self.damage.frame(bank, &mut self.listener, &input, DELTA);
            self.loops = frame.loops;
            out.stops.extend(frame.stops);
            out.shots.extend(frame.shots);
        }
        if advanced > 0 {
            self.input = to;
        }
        out
    }
}

impl ReplayLoops {
    /// `advanced` ticks of car `k`'s extra damage sounds: what stops and starts.
    fn step_extra(&mut self, bank: &Bank, k: usize, car: &replay::frame::Car, advanced: u32) -> damage_audio::Frame {
        let mut out = damage_audio::Frame::default();
        let Some((extra, loops)) = self.extra.get_mut(k) else { return out };
        let e = &car.effects;
        let input = extra::Input {
            touching: Touching(e.touching),
            wheels: std::array::from_fn(|i| extra::Wheel {
                flat: e.wheel_exclusions >> i & 0x11 == 1,
                grounded: e.wheels[i].token != 0,
                spin: e.wheels[i].omega,
                radius: e.wheels[i].radius,
                load: e.wheels[i].load,
            }),
            speed: car.velocity.length(),
            worn: Some(e.worn),
        };
        for _ in 0..advanced {
            let frame = extra.frame(bank, &input, k == 0, DELTA);
            *loops = frame.loops;
            out.stops.extend(frame.stops);
            out.shots.extend(frame.shots);
        }
        out
    }
}

/// The player's damage sound inputs from its recorded state.
fn replayed_input(car: &replay::frame::Car) -> damage_audio::Input {
    let e = &car.effects;
    damage_audio::Input {
        engine: e.damage.engine,
        brake: e.damage.brake,
        steering: -e.damage.steering,
        revs: e.rpm,
        // The replay stores the engine speed over its maximum: 0 is stalled.
        stalled: e.rpm <= 0.,
        wheel_damage: e.damage.wheels,
        suspension_damage: e.damage.suspension,
        brake_damage: e.damage.brakes,
        travel: std::array::from_fn(|i| car.wheels[i].displacement),
        grounded: std::array::from_fn(|i| e.wheels[i].token != 0),
        speed: car.velocity.length(),
    }
}

/// The voice-pool key slot of a car's tumble loop (its scrape is 0, the
/// player's damage loops 1 + slot).
const TUMBLE_KEY: usize = 100;
/// The first voice-pool key slot of a car's extra damage loops.
const EXTRA_KEY: usize = 110;

/// Sends the one-shots the pool granted and forgets the ones it dropped.
fn release_shots(mut sound: ResMut<CollisionSound>, pool: Res<VoicePool>) {
    let sound = &mut *sound;
    for (key, filter, start) in std::mem::take(&mut sound.waiting) {
        if pool.pending(key) {
            sound.waiting.push((key, filter, start));
        } else if pool.granted().contains(&key) {
            sound.starts.send(filter, start);
        }
    }
}

#[derive(Asset, TypePath)]
pub(crate) struct CollisionSource {
    bank: Arc<Bank>,
    filter: FilterGroup,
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
            out: super::voice_out::Out::spatial(match self.filter {
                FilterGroup::InCar => "collision",
                FilterGroup::Main => "collision_main",
            })
            .group(self.filter),
        }
    }
}

pub(crate) fn install(
    app: &mut App,
    bank: Arc<Bank>,
    table: Option<Arc<Table>>,
    heights: Vec<Heights>,
    emitters: Vec<[[f32; 3]; 3]>,
    car_model: Vec<usize>,
    steel: Vec<[bool; 2]>,
) {
    app.add_audio_source::<CollisionSource>();
    install_systems(app, bank, table, heights, emitters, car_model, steel);
}
/// `install` without the device playback (the race-start mix test).
pub(crate) fn install_systems(
    app: &mut App,
    bank: Arc<Bank>,
    table: Option<Arc<Table>>,
    heights: Vec<Heights>,
    emitters: Vec<[[f32; 3]; 3]>,
    car_model: Vec<usize>,
    steel: Vec<[bool; 2]>,
) {
    let [main, in_car] = [FilterGroup::Main, FilterGroup::InCar].map(|filter| {
        let (starts, receiver) = channel();
        (starts, CollisionSource { bank: bank.clone(), filter, starts: Mutex::new(Some(receiver)) })
    });
    app.insert_resource(CollisionSound {
        listener: Listener::new(bank.clone()),
        bank,
        table,
        heights,
        car_model,
        emitters,
        steel,
        extra: Vec::new(),
        damage: Damage::default(),
        failures: Vec::new(),
        replay: None,
        starts: Starts([main.0, in_car.0]),
        last: None,
        hushed: false,
        waiting: Vec::new(),
        shots: 0,
    })
    .insert_resource(PendingSource(vec![main.1, in_car.1]))
    .init_resource::<GlassBreaks>()
    .init_resource::<PartSeparations>()
    .init_resource::<LooseParts>()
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
        sound.starts.0.iter().for_each(|s| drop(s.send(Start::Hush)));
        sound.hushed = true;
        log_line!("collision_audio version=2 event=hush paused={} failure={}", driving.paused, driving.failure.is_some());
    }
}

/// A loop on slot 0 at `gain`, as a tick sends a scrape (tests).
#[cfg(test)]
pub(crate) fn test_loop(sound: &CollisionSound, gain: f32) {
    let variety = sound.bank.varieties.iter().find(|(_, v)| !v.samples.is_empty()).map(|(k, _)| k.clone()).unwrap();
    sound.starts.send(FilterGroup::InCar, Start::Scrape(0, variety, 1., gain, super::voice_out::front([1.; 2])));
}

#[derive(Resource)]
struct PendingSource(Vec<CollisionSource>);

/// Windows that cracked or smashed since the last tick, as (car, window in
/// `WINDOWS` order, smashed): the damage parts' glass found from the
/// deformation, the "game broadcaster" messages 43CE90 plays.
#[derive(Resource, Default)]
pub(crate) struct GlassBreaks(pub(crate) Vec<(usize, usize, bool)>);

/// Parts that came off since the last tick, as (car, original part id, the
/// part's world centre): the damage code's separation callback 43D850.
#[derive(Resource, Default)]
pub(crate) struct PartSeparations(pub(crate) Vec<(usize, u32, [f32; 3])>);

/// Loose parts since the last tick, each as (car, original part id, the
/// part's world centre): every hinged part that hangs (the callback 44E0E0)
/// and every one that struck the stop of its hinge, with the speed the stop
/// took from it in m/s (43D870).
#[derive(Resource, Default)]
pub(crate) struct LooseParts {
    pub(crate) hanging: Vec<(usize, u32, [f32; 3])>,
    pub(crate) slams: Vec<(usize, u32, f32, [f32; 3])>,
}

fn start(mut commands: Commands, mut pending: ResMut<PendingSource>, mut assets: ResMut<Assets<CollisionSource>>) {
    for source in pending.0.drain(..) {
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
#[allow(clippy::too_many_arguments)] // a Bevy system
pub(crate) fn tick(
    mut sound: ResMut<CollisionSound>,
    mut glass: ResMut<GlassBreaks>,
    (mut separations, mut loose): (ResMut<PartSeparations>, ResMut<LooseParts>),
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
        sound.failures.clear();
        for slot in 0..damage_audio::SLOTS {
            sound.starts.stop(LOOP_SLOTS + slot);
        }
    }
    let extra_on = listening.extra_damage();
    if !extra_on || sound.last.is_some_and(|(segment, _)| segment != now.0) {
        let worn: Vec<_> = sound.extra.iter().filter(|_| extra_on).map(Extra::resumed).collect();
        for k in 0..std::mem::replace(&mut sound.extra, worn).len() {
            sound.stop_extra(&mut pool, k, 0..extra::SLOTS);
        }
        if let Some(pending) = pending.as_mut() {
            pending.1.clear();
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
    let table = sound.table.clone();
    let group_db = |group: usize| table.as_ref().map_or(-9., |t| modes.group_db(t, camera, group, trim));
    let hearing = Hearing { camera: camera_ear, car: car_ear, group_db: &group_db };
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
        // 455FA0 → 454560: the tumble loop.
        let on = Emitters {
            pose: Mat4::from_cols_array(&car.pose),
            offsets: sound.offsets(k),
            wheels: runtime.wheels().map(|w| w.anchor),
        };
        let omega = grid_tools::collision_audio::angular_velocity(runtime);
        if let Some(x) = sound.listener.tumble(k, airborne, omega) {
            sound.tumble_loop(&mut pool, k, x, &on, &hearing);
        }
        // 43CE90: cracked and smashed windows.
        for &(_, window, smashed) in glass.0.iter().filter(|(car, ..)| *car == k) {
            sound.listener.glass(&car, window, smashed, &mut plays);
        }
        // 43D850 → 43BB10: parts that came off.
        for &(_, id, position) in separations.0.iter().filter(|(car, ..)| *car == k) {
            sound.listener.separation(&car, id, position, &mut plays);
        }
        // 44D9D0 and 43C0C0: loose parts that rattle and slam.
        let shaken = sound.listener.shaken(k, omega);
        for &(_, id, position) in loose.hanging.iter().filter(|(car, ..)| *car == k) {
            sound.listener.dangling(&car, id, shaken, position, &mut plays);
        }
        for &(_, id, speed, position) in loose.slams.iter().filter(|(car, ..)| *car == k) {
            sound.listener.slam(&car, id, speed, position, &mut plays);
        }
        // 433380, 4334B0, 4335C0 and 43BED0: a burst tyre, a lost wheel, a
        // dead engine, a damaged gearbox. Kept for the replay like the hits.
        if sound.failures.len() <= k {
            sound.failures.resize_with(k + 1, Failures::default);
        }
        let condition = Condition::vehicle(&runtime.state.car.owner.vehicle);
        let burst = if extra_on { extra::burst(&sound.bank) } else { damage_audio::BURST };
        for shot in sound.failures[k].step(&sound.bank, &mut sound.listener, condition, k == 0, burst) {
            let position = on.at(shot.place).to_array();
            plays.push(Play { variety: shot.variety, volume_db: shot.volume_db, pitch: shot.pitch, position, group: shot.group });
        }
        priorities.resize(plays.len(), car_priority);
        // 458780 after the step: the scrape loop's level, pitch and place.
        if let Some(voice) = sound.listener.scrape_frame(k, &car)
            && let Some(variety) = sound.bank.varieties.get(&voice.variety)
        {
            let distance = (position + Vec3::from_array(voice.offset)).distance(listener.position);
            let distance_db = audio_mix::distance_db(distance, variety.min_distance, variety.max_distance);
            let group = group_db(voice.group);
            let level = level_db(voice.volume_db, group, distance_db);
            let gain = if sound.held_loop(&mut pool, k, 0, car_priority, voice.group, level) {
                audio_mix::backend_gain(voice.volume_db, group, distance_db)
            } else {
                0.
            };
            let pan = listener.gains(position + Vec3::from_array(voice.offset));
            sound.starts.send(FilterGroup::of(voice.group), Start::Scrape(k, voice.variety, voice.pitch, gain, pan));
        }
        // 457BE0's player calls: suspension, engine, brake and steering damage.
        if k == 0 {
            let input = damage_audio::Input::vehicle(&runtime.state.car.owner.vehicle, runtime.velocity());
            let mut frame = sound.damage.frame(&sound.bank, &mut sound.listener, &input, DELTA);
            if extra_on {
                extra::steam(&sound.bank, &mut frame.loops);
            }
            sound.stop_damage(&mut pool, frame.stops);
            sound.damage_loops(&mut pool, &frame.loops, &on, &hearing);
            sound.damage_shots(&mut pool, 0, frame.shots, &on, &hearing);
        }
        if extra_on {
            let steel = sound.steel.get(model).copied().unwrap_or_default();
            let touching = touching(&driving, &sound.bank, k, runtime, steel);
            let input = extra::Input::vehicle(&runtime.state.car.owner.vehicle, runtime.velocity(), touching);
            if sound.extra.len() <= k {
                sound.extra.resize_with(k + 1, Extra::default);
            }
            let mut frame = sound.extra[k].frame(&sound.bank, &input, k == 0, DELTA);
            if let Some(pending) = pending.as_mut() {
                let all = &mut pending.1;
                if all.len() <= k {
                    all.resize(k + 1, Default::default());
                }
                all[k] = (touching.0, sound.extra[k].worn());
            }
            let loops = std::mem::take(&mut frame.loops);
            sound.extra_sounds(&mut pool, k, &loops, frame, &on, &hearing);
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
            let group = group_db(play.group);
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
    loose.hanging.clear();
    loose.slams.clear();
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
    grid_tools::prop_audio::landings(&prop_sounds.0, &mut sound.listener, world, bodies, &mut plays);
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
        let group = group_db(play.group);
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
/// The tumble and damage loops are regenerated ([`ReplayLoops`]).
fn replayed(
    mut sound: ResMut<CollisionSound>,
    engine: Option<Res<super::engine_sound::EngineSound>>,
    listening: super::engine_sound::Listening,
    mut pool: ResMut<VoicePool>,
) {
    let sound = &mut *sound;
    let Some(session) = listening.replay_session() else {
        if let Some(loops) = sound.replay.take() {
            sound.stop_replay(&mut pool, &loops);
        }
        return;
    };
    let Some(shown) = session.shown.as_ref() else { return };
    let Some(player) = shown.cars.first() else { return };
    let pose = player.pose.to_mat4();
    let (camera_ear, car_ear) = (listening.camera_ear(pose), listening.car_ear(pose));
    let replay_db = engine.as_ref().map_or(0., |e| e.replay_db());
    let (trim, camera, modes) = (listening.trim() + replay_db, listening.camera(), listening.modes());
    let table = sound.table.clone();
    let group_db = |group: usize| table.as_ref().map_or(-9., |t| modes.group_db(t, camera, group, trim));
    let hearing = Hearing { camera: camera_ear, car: car_ear, group_db: &group_db };
    // The loops run on the crossed ticks; their levels follow the replay
    // level every frame, so a pause fades them with the engines.
    let (bank, time) = (sound.bank.clone(), session.player.time);
    let mut loops = match sound.replay.take() {
        Some(loops) if loops.jumped(time) => {
            sound.stop_replay(&mut pool, &loops);
            ReplayLoops::new(bank.clone(), &shown.cars, time)
        }
        Some(loops) => loops,
        None => ReplayLoops::new(bank.clone(), &shown.cars, time),
    };
    let frame = loops.step(&bank, &shown.cars, time, session.advanced);
    let on: Vec<Emitters> = (shown.cars.iter().enumerate())
        .map(|(k, car)| Emitters {
            pose: car.pose.to_mat4(),
            offsets: sound.offsets(k),
            wheels: car.geometry.map(|g| g.anchor),
        })
        .collect();
    for (k, (on, level)) in on.iter().zip(&loops.tumble).enumerate() {
        if let Some(x) = *level {
            sound.tumble_loop(&mut pool, k, x, on, &hearing);
        }
    }
    if listening.extra_damage() {
        extra::steam(&bank, &mut loops.loops);
        for (k, car) in shown.cars.iter().enumerate() {
            let frame = loops.step_extra(&bank, k, car, session.advanced);
            let levels = loops.extra.get(k).map_or(&[][..], |e| &e.1);
            sound.extra_sounds(&mut pool, k, levels, frame, &on[k], &hearing);
        }
    }
    sound.stop_damage(&mut pool, frame.stops);
    sound.damage_loops(&mut pool, &loops.loops, &on[0], &hearing);
    sound.damage_shots(&mut pool, 0, frame.shots, &on[0], &hearing);
    sound.replay = Some(loops);
    for shot in &session.heard {
        let Some(variety) = sound.bank.varieties.get(&shot.variety) else { continue };
        // A prop's sound (World Coll) is the camera's whichever car hit it.
        let own = shot.car == 0 && usize::from(shot.group) != WORLD_COLL;
        let listener = if own { car_ear } else { camera_ear };
        let at = Vec3::from_array(shot.position);
        let group = group_db(usize::from(shot.group));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay::frame::{Car, tests::car};

    fn ticks(n: u32) -> f64 {
        f64::from(n) * f64::from(DELTA)
    }

    /// The recorded player runs the damage loops and every recorded car its
    /// tumble; two crossed ticks in one frame give the levels of two frames
    /// of one tick, and a frame that crosses none changes nothing.
    #[test]
    fn a_replay_runs_the_damage_and_tumble_loops_on_its_ticks() {
        let bank = Arc::new(Bank::default());
        let mut player = car(0., 0.);
        player.effects.damage.engine = 0.5;
        player.effects.damage.brake = 0.8;
        player.effects.damage.brakes = [0.6, 0., 0., 0.];
        player.effects.damage.wheels = [0.; 4];
        let mut rolling = car(5., 0.);
        rolling.effects.wheels.iter_mut().for_each(|w| w.token = 0);
        rolling.effects.angular_velocity = Vec3::new(3., 0., 0.);
        let cars: [Car; 2] = [player, rolling];
        let mut one = ReplayLoops::new(bank.clone(), &cars, 0.);
        let mut two = ReplayLoops::new(bank.clone(), &cars, 0.);
        for n in 1..=6 {
            one.step(&bank, &cars, ticks(n), 1);
            if n % 2 == 0 {
                two.step(&bank, &cars, ticks(n), 2);
            }
        }
        let slots: Vec<_> = one.loops.iter().map(|l| l.slot).collect();
        assert_eq!(slots, [damage_audio::ENGINE_SLOT, damage_audio::BRAKE_SLOT]);
        assert!(one.loops.iter().all(|l| l.volume_db > -48.), "{:?}", one.loops);
        assert_eq!(one.loops, two.loops);
        assert_eq!(one.tumble, two.tumble);
        assert_eq!(one.tumble[0], None);
        assert!(one.tumble[1].is_some_and(|x| (x - 0.15).abs() < 1e-5), "{:?}", one.tumble);
        let held = (one.loops.clone(), one.tumble.clone());
        let frame = one.step(&bank, &cars, ticks(6), 0);
        assert_eq!(frame, damage_audio::Frame::default());
        assert_eq!(held, (one.loops.clone(), one.tumble.clone()));
        // Released brakes stop their loop.
        let mut released = cars.clone();
        released[0].effects.damage.brake = 0.;
        let frame = one.step(&bank, &released, ticks(7), 1);
        assert_eq!(frame.stops, [damage_audio::BRAKE_SLOT]);
    }

    /// The recorded contacts and flat tyres make the extra sounds of the live race.
    #[test]
    fn a_replay_scrapes_and_thumps_as_the_race_did() {
        let mut bank = Bank::default();
        for name in ["CarScrapeSideRoad", "RimRolling", "RimScraping", "FlappingWheels"] {
            let curve = grid_tools::collision_audio::Curve {
                variety: name.into(), min_vel: 0., max_vel: 1., min_vol: 0., max_vol: 0., min_pitch: 1., max_pitch: 1.,
            };
            bank.infos.insert(name.into(), curve);
        }
        let bank = Arc::new(bank);
        let mut car = car(20., 0.);
        let mut touching = Touching::default();
        touching.slide(extra::Material::Body, 20., [0.5, -2.], false);
        car.effects.touching = touching.0;
        car.effects.wheel_exclusions = 0b0100_0110;
        car.effects.wheels.iter_mut().for_each(|w| w.omega = 20. / w.radius);
        let mut live = Extra::default();
        let input = extra::Input {
            touching,
            // Wheel 2 is flat and off.
            wheels: std::array::from_fn(|i| extra::Wheel {
                flat: i == 1,
                grounded: true,
                spin: car.effects.wheels[i].omega,
                radius: car.effects.wheels[i].radius,
                load: 9000.,
            }),
            speed: car.velocity.length(),
            worn: None,
        };
        let mut replayed = ReplayLoops::new(bank.clone(), std::slice::from_ref(&car), 0.);
        let mut thumps = 0;
        // 48 m under three times the nominal load: the metal is heard.
        for _ in 0..150 {
            let race = live.frame(&bank, &input, true, DELTA);
            car.effects.worn = live.worn();
            let shown = replayed.step_extra(&bank, 0, &car, 1);
            assert_eq!((&race.loops, &race.shots), (&replayed.extra[0].1, &shown.shots));
            thumps += shown.shots.len();
        }
        assert!(thumps > 3, "{thumps}");
        assert_eq!(replayed.extra[0].1.iter().map(|l| l.slot).collect::<Vec<_>>(), [0, 4, 12]);
    }

    /// Seen from the driver's seat, a sound at each wheel (a burst, the thumps, the rim) comes from
    /// that wheel's side; on headphones with HRTF also from in front or behind. x is the car's left.
    #[test]
    fn a_wheels_sounds_come_from_its_corner_of_the_cockpit() {
        use grid_tools::{binaural, speaker_pan::Layout};
        // The car somewhere on the track, turned by 2 radians.
        let on = Emitters {
            pose: Mat4::from_rotation_translation(Quat::from_rotation_y(2.), Vec3::new(120., 3., -40.)),
            offsets: OFFSETS,
            wheels: [[0.75, 0., -1.3], [-0.75, 0., -1.3], [0.75, 0., 1.3], [-0.75, 0., 1.3]],
        };
        let seat = super::super::car_listener::Ear { position: on.pose.transform_point3(Vec3::new(0., 0.6, -0.1)), ..super::super::car_listener::Ear::of_car(on.pose) };
        let mut brightness = [0f32; 4];
        for (i, (left, front)) in [(true, false), (false, false), (true, true), (false, true)].into_iter().enumerate() {
            let heard = seat.hears(on.at(Place::Wheel(i)));
            assert_eq!((heard[0] < 0., heard[2] > 0.), (left, front), "wheel {i}: {heard:?}");
            let g = Layout::Stereo.gains(heard);
            let (near, far) = if left { (g[0], g[1]) } else { (g[1], g[0]) };
            assert!(near > 1.5 * far, "wheel {i}: {g:?}");
            // HRTF: a short noise at the wheel, by the energy at each ear.
            let gains = Layout::Binaural.gains(heard);
            let mut head = binaural::Renderer::new(RATE as f32);
            let (mut ears, mut treble, mut last, mut seed) = ([0f32; 2], 0f32, [0f32; 2], 1u32);
            for _ in 0..9600 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = seed as f32 / u32::MAX as f32 - 0.5;
                let e = head.process(&gains.map(|g| g * noise));
                for k in 0..2 {
                    ears[k] += e[k] * e[k];
                    treble += (e[k] - last[k]).powi(2);
                }
                last = e;
            }
            let (near, far) = if left { (ears[0], ears[1]) } else { (ears[1], ears[0]) };
            assert!(near > 2. * far, "wheel {i}: {ears:?}");
            brightness[i] = treble / (ears[0] + ears[1]);
        }
        // The front wheels are brighter than the rear ones: how a head tells them apart.
        assert!(brightness[2] > 1.05 * brightness[0] && brightness[3] > 1.05 * brightness[1], "{brightness:?}");
    }

    /// A rewind, a loop to the start and a long skip start the loops again;
    /// a pause and playing forward do not.
    #[test]
    fn a_replay_jump_starts_the_loops_again() {
        let loops = ReplayLoops::new(Arc::new(Bank::default()), &[car(0., 0.)], 10.);
        assert!(!loops.jumped(10.));
        assert!(!loops.jumped(10. + ticks(replay::MAX_ADVANCED)));
        assert!(loops.jumped(10. - ticks(1)));
        assert!(loops.jumped(10. + ticks(60)));
    }
}
