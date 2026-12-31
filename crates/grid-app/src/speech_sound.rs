//! Race engineer speech (docs/SPEECH_AUDIO_RESEARCH.md): the original's event speech for the
//! events of `grid_tools::speech::SLICE` (race start, positions, finish, the player's damage,
//! performance, strategy and rules lines). One voice on the
//! Codriver group plays the lines from the installation; while it plays the mix is in Talking
//! (0x411D40). Presentation only.
use bevy::{
    audio::{AddAudioSource, ChannelCount, SampleRate, Source},
    prelude::*,
};
use grid_tools::{
    audio_mix::{self, Table},
    source_vehicle::DELTA,
    speech::{self, Collector, Entry, Identities, Kind, Line, Manager, RaceView, Rules},
    voices::{self, Voices},
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};

const RATE: u32 = grid_tools::engine_audio::RATE;
/// 0x42FFC0 plays a line with group 14, a PA line with 15 [I: Codriver and 3DSpeech].
pub(crate) const CODRIVER: usize = 14;
const PA: usize = 15;
/// The engineer's play counts, a file of the data dir. The original keeps them in the
/// profile, which every kind of race shares (0x437B50, 0x437C60).
const COUNTS: &str = "speech-counts.txt";
const COUNTS_HEADER: &str = "grid-speech-counts 1";
/// The manager's generator seed [AUTHORED: the original's state is not reproducible].
const SEED: u32 = 5489;
/// The lamp clusters at the front, left and right in turn (`lamp_clusters`).
const FRONT_LAMPS: std::ops::Range<u8> = 0..6;

pub(crate) enum Command {
    Play(Arc<[i16]>, bool),
    Stop,
}

#[derive(Resource)]
pub(crate) struct SpeechSound {
    root: PathBuf,
    language: &'static str,
    table: Option<Arc<Table>>,
    manager: Manager,
    collector: Collector,
    player_slot: usize,
    /// The race's drivers (docs/SPEECH_AUDIO_RESEARCH.md §15).
    identities: Identities,
    /// The career race's values (§19).
    career: Option<speech::CareerRace>,
    /// The player car's carsetup `openCockpit` (`speech::open_cockpit`).
    open_cockpit: bool,
    track: Track,
    commands: Sender<Command>,
    /// Codriver and 3DSpeech levels in dB.
    group_db: Arc<[AtomicU32; 2]>,
    /// The line playing ends at this vehicle time (s) [I: the voice's state is taken from the
    /// line's length at 32 kHz rather than from the device, so a run without one still advances].
    ends: f64,
    /// Seconds of speech after the race's last tick ([`speaks_on`]).
    after: f64,
    /// Talking was set for the line playing.
    talking: bool,
    last: Option<(u64, u64)>,
    /// Flashbacks used so far in this race.
    flashbacks: u32,
    /// ReactiveCrowd excitement (level, hold seconds) for the crowd sound, oldest first.
    pub(crate) crowd: Vec<(f32, f32)>,
    /// Each car's damage status (vehicle +0xD234) last frame.
    statuses: Vec<u32>,
}

/// What the speech needs of the event besides its resources.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Track {
    /// A Midnight Touge, which has no `TougeEvent`.
    pub midnight_touge: bool,
    /// `speech::drift_track`.
    pub japan: bool,
    pub downhill: bool,
}

#[derive(Asset, TypePath)]
pub(crate) struct SpeechSource {
    commands: std::sync::Mutex<Option<Receiver<Command>>>,
    group_db: Arc<[AtomicU32; 2]>,
    playback: Option<Arc<AtomicU32>>,
}
pub(crate) struct Decoder {
    commands: Option<Receiver<Command>>,
    group_db: Arc<[AtomicU32; 2]>,
    line: Option<(Arc<[i16]>, bool)>,
    /// Position in the line, in line samples.
    at: f64,
    gain: f32,
    value: f32,
    channel: usize,
    count: usize,
    playback: Option<Arc<AtomicU32>>,
}

const VOICE_IDLE: u32 = 1;
const VOICE_QUEUED: u32 = 2;
const VOICE_PLAYING: u32 = 3;
/// `0x57DFC0` ignores a cue after it has spent over ten seconds busy.
const INTRO_BUSY_LIMIT: f32 = 10.;

impl Decoder {
    fn playback(&self, value: u32) {
        if let Some(state) = &self.playback {
            state.store(value, Ordering::Relaxed);
        }
    }

    fn sample(&mut self) -> f32 {
        let Some((line, _)) = &self.line else { return 0. };
        let i = self.at as usize;
        if i + 1 >= line.len() {
            self.line = None;
            self.playback(VOICE_IDLE);
            return 0.;
        }
        // 32 kHz to the output rate, linear [I: the backend's resampler is not reconstructed].
        let t = (self.at - i as f64) as f32;
        let value = (f32::from(line[i]) * (1. - t) + f32::from(line[i + 1]) * t) / 32768.;
        self.at += f64::from(speech::LINE_RATE) / f64::from(RATE);
        value * self.gain
    }
}
impl Iterator for Decoder {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.channel == 0 {
            if self.count.is_multiple_of(64) {
                if let Some(commands) = &self.commands {
                    while let Ok(command) = commands.try_recv() {
                        match command {
                            Command::Play(line, pa) => {
                                self.line = Some((line, pa));
                                self.at = 0.;
                                self.playback(VOICE_PLAYING);
                            }
                            Command::Stop => {
                                self.line = None;
                                self.playback(VOICE_IDLE);
                            }
                        }
                    }
                }
                let group = self.line.as_ref().map_or(0, |(_, pa)| usize::from(*pa));
                self.gain = audio_mix::backend_gain(0., f32::from_bits(self.group_db[group].load(Ordering::Relaxed)), Some(0.));
            }
            self.count = self.count.wrapping_add(1);
            self.value = self.sample();
        }
        self.channel ^= 1;
        // A 2D voice: centred.
        Some(if self.value.is_finite() { self.value } else { 0. })
    }
}
impl Source for Decoder {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::new(2).unwrap()
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(RATE).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
impl Decodable for SpeechSource {
    type Decoder = super::voice_out::Tapped<Decoder>;
    fn decoder(&self) -> Self::Decoder {
        let commands = self.commands.lock().ok().and_then(|mut c| c.take());
        let playback = commands.as_ref().and(self.playback.clone());
        if let Some(state) = &playback {
            state.store(VOICE_IDLE, Ordering::Relaxed);
        }
        super::voice_out::Tapped::new(Decoder {
            // One decoder owns the queue; a second decoder plays nothing.
            commands,
            group_db: self.group_db.clone(),
            line: None,
            at: 0.,
            gain: 0.,
            value: 0.,
            channel: 0,
            count: 0,
            playback,
        })
    }
}

/// `grid-app --speech-files`: the installation's speech files the ported
/// events can play, relative to the game root, one per line. A run plays
/// only some, so tools/trace_bundle_files.ps1 adds these to the bundle (F608).
#[cfg(not(target_os = "android"))]
pub(crate) fn list_files(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let profile = crate::settings::load(args)?;
    let root = crate::game_root(profile.root.clone())?;
    let voice = Voice::of(&profile, &root);
    let names = voice.name.as_deref()
        .map(|name| speech::player_name_lines(name).into_iter().chain(speech::guide_name_lines(name)))
        .into_iter()
        .flatten();
    for line in Rules::load(&root)?.playable_lines().into_iter().chain(names) {
        let path = line.path(std::path::Path::new(""), voice.language.folder());
        if grid_formats::game_fs::is_file(root.join(&path)) {
            println!("{}", path.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

/// Whose voices speak, and the name they call the player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Voice {
    pub language: Voices,
    pub name: Option<String>,
}

impl Voice {
    /// `[game] speech_language` and `audio_name`. A name belongs to its language, as in the
    /// original, which asks again after a change (0x502450); the port keeps a name that both
    /// languages have, else says none [AUTHORED]. Without a choice it is the spoken name
    /// that equals the player's (0x51F1E0), else Jack in English [AUTHORED: the owner's choice; the
    /// original's profile screen always asks] and none in the other languages.
    pub(crate) fn of(profile: &crate::settings::Settings, root: &std::path::Path) -> Self {
        let language = Voices::choose(root, profile.speech_language);
        let name = match profile.audio_name {
            Some(None) => None,
            Some(Some((of, id))) => {
                voices::carried(of, id, language, |v| voices::spoken_names(root, v)).map(|id| id.to_string())
            }
            None => profile
                .player_name
                .as_deref()
                .and_then(|player| voices::name_like(&voices::spoken_names(root, language), player).map(|n| n.id.to_string()))
                .or_else(|| (language == Voices::English).then(|| "M_46".into())),
        };
        Self { language, name }
    }
}

/// Loads the rules from `root`; without them the race runs silent of speech.
#[allow(clippy::too_many_arguments)]
pub(crate) fn install(
    app: &mut App,
    root: PathBuf,
    table: Option<Arc<Table>>,
    player_slot: usize,
    identities: Identities,
    voice: Voice,
    career: Option<speech::CareerRace>,
    open_cockpit: bool,
    track: Track,
) -> Result<(), String> {
    let rules = Arc::new(Rules::load(&root)?);
    let (commands, source, group_db) = source();
    let lines = rules.messages.iter().filter(|m| rules.events[m.event].on).count();
    let mut manager = Manager::new(rules, SEED);
    let counted = load_counts(&mut manager, crate::settings::data_dir());
    println!("speech_audio version=1 event=counts messages={counted}");
    manager.set_ai_names(identities.entries.iter().map(|i| i.name_file.clone()).collect());
    manager.set_player_name(voice.name.as_deref());
    let keys: Vec<String> = identities.entries.iter().map(|i| format!("{}/{}", i.key, i.team)).collect();
    println!(
        "speech_audio version=1 event=drivers keys={} teammate={} teammate_number={} audio_name={}",
        keys.join(","),
        identities.teammate.map_or(-1, |t| t as i64),
        identities.teammate_number,
        voice.name.as_deref().unwrap_or("off")
    );
    if let Some(c) = &career {
        println!(
            "speech_audio version=1 event=career final_race={} final_event={} standing={:?} absent={:?} one_two={} bonus_place={} no_damage={}",
            c.final_race as u8, c.final_event as u8, c.standing, c.absent_best, c.one_two as u8, c.bonus_place, c.no_damage as u8
        );
    }
    app.insert_resource(SpeechSound {
        root,
        language: voice.language.folder(),
        table,
        manager,
        collector: Collector::default(),
        player_slot,
        identities,
        career,
        open_cockpit,
        track,
        commands,
        group_db,
        ends: 0.,
        after: 0.,
        talking: false,
        last: None,
        flashbacks: 0,
        crowd: Vec::new(),
        statuses: Vec::new(),
    })
    .add_systems(FixedUpdate, tick.after(super::drive_tick))
    .add_systems(Last, store_counts_on_exit);
    queue_source(app, source);
    println!("speech_audio version=1 event=queued rate={RATE} line_rate={} language={} events={} messages={lines} group=Codriver", speech::LINE_RATE, voice.language.folder(), speech::SLICE.join(","));
    Ok(())
}

#[cfg(not(target_os = "android"))]
impl SpeechSound {
    /// The race that follows in the same app: its drivers and its place in the career.
    pub(crate) fn next_race(&mut self, identities: Identities, career: Option<speech::CareerRace>) {
        self.manager.set_ai_names(identities.entries.iter().map(|i| i.name_file.clone()).collect());
        (self.identities, self.career) = (identities, career);
    }
}

/// Sets the saved play counts; how many messages had one. A line that does not read is left
/// out: at worst the engineer repeats himself.
fn load_counts(manager: &mut Manager, dir: &std::path::Path) -> usize {
    let text = grid_formats::game_fs::read_to_string(dir.join(COUNTS)).unwrap_or_default();
    let mut lines = text.lines();
    if lines.next() != Some(COUNTS_HEADER) {
        return 0;
    }
    lines
        .filter_map(|line| line.split_once(' '))
        .filter_map(|(message, n)| Some((message, n.parse().ok()?)))
        .map(|(message, n)| manager.set_total(message, n))
        .count()
}

fn store_counts(manager: &Manager, dir: &std::path::Path) -> std::io::Result<()> {
    let lines: String = manager.totals().map(|(message, n)| format!("{message} {n}\n")).collect();
    crate::settings::write_replacing(&dir.join(COUNTS), format!("{COUNTS_HEADER}\n{lines}"))
}

/// A race the autopilot or a script drives does not count, as for the achievements.
fn store_counts_on_exit(
    mut exits: MessageReader<AppExit>,
    sound: Res<SpeechSound>,
    driving: Res<super::Driving>,
) {
    if exits.read().next().is_some()
        && crate::achievements::race::tracked_player(&driving)
        && let Err(error) = store_counts(&sound.manager, crate::settings::data_dir())
    {
        warn!("speech counts: {error}");
    }
}

/// A voice of its own: its commands, the source to queue and the level of its two groups.
pub(crate) fn source() -> (Sender<Command>, SpeechSource, Arc<[AtomicU32; 2]>) {
    let (commands, receiver) = channel();
    let group_db = Arc::new([AtomicU32::new(audio_mix::SILENT.to_bits()), AtomicU32::new(audio_mix::SILENT.to_bits())]);
    let source = SpeechSource {
        commands: std::sync::Mutex::new(Some(receiver)),
        group_db: group_db.clone(),
        playback: None,
    };
    (commands, source, group_db)
}

#[derive(Resource)]
struct PendingSource(Vec<SpeechSource>);

pub(crate) fn queue_source(app: &mut App, source: SpeechSource) {
    if let Some(mut pending) = app.world_mut().get_resource_mut::<PendingSource>() {
        pending.0.push(source);
    } else {
        app.add_audio_source::<SpeechSource>()
            .insert_resource(PendingSource(vec![source]))
            .add_systems(Startup, start);
    }
}

fn start(mut commands: Commands, mut pending: ResMut<PendingSource>, mut assets: ResMut<Assets<SpeechSource>>) {
    for source in pending.0.drain(..) {
        // ONCE: the decoder never ends (F482).
        commands.spawn((AudioPlayer(assets.add(source)), PlaybackSettings::ONCE));
    }
}

/// Direct external speech for a scripted race intro (0x445220 → 0x42FDD0).
/// It shares the Codriver output and trim, independently of conditional radio.
#[derive(Resource)]
pub(crate) struct IntroVoice {
    /// How long the line can hold the intro.
    pub(crate) seconds: f32,
    line: Line,
    samples: Option<Arc<[i16]>>,
    commands: Sender<Command>,
    group_db: Arc<[AtomicU32; 2]>,
    playback: Arc<AtomicU32>,
    table: Option<Arc<Table>>,
    elapsed: f32,
    requested: bool,
    talking: bool,
}

/// One of the takes of the intro line `cue`, and its samples.
fn intro_line(root: &std::path::Path, language: Voices, cue: &str, seed: u32) -> Result<(Line, Arc<[i16]>), String> {
    let bank = speech::Bank::load(root)?;
    let speech = bank.speeches.into_iter().find(|line| line.name == cue && !line.variations.is_empty())
        .ok_or_else(|| format!("intro speech {cue} missing from the bank"))?;
    let index = grid_tools::series::Mt::new(seed).range(0, speech.variations.len() as u32) as usize;
    let line = Line { message: speech.name, folder: speech.folder, file: speech.variations[index].clone(), pa: false };
    let path = line.path(root, language.folder());
    let bytes = grid_formats::game_fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let (samples, tail) = bytes.as_chunks::<2>();
    if !tail.is_empty() || samples.len() < 2 {
        return Err(format!("invalid intro speech PCM: {}", path.display()));
    }
    Ok((line, samples.iter().map(|b| i16::from_le_bytes(*b)).collect()))
}

fn intro_seconds(samples: &[i16]) -> f32 {
    (samples.len() as f32 / speech::LINE_RATE as f32).min(INTRO_BUSY_LIMIT)
}

pub(crate) fn install_intro(
    app: &mut App,
    root: &std::path::Path,
    language: Voices,
    table: Option<Arc<Table>>,
    cue: &str,
    seed: u32,
) -> Result<(), String> {
    let (line, samples) = intro_line(root, language, cue, seed)?;
    let (commands, receiver) = channel();
    let group_db = Arc::new([AtomicU32::new(audio_mix::SILENT.to_bits()), AtomicU32::new(audio_mix::SILENT.to_bits())]);
    let playback = Arc::new(AtomicU32::new(0));
    queue_source(app, SpeechSource {
        commands: std::sync::Mutex::new(Some(receiver)),
        group_db: group_db.clone(),
        playback: Some(playback.clone()),
    });
    app.insert_resource(IntroVoice {
        seconds: intro_seconds(&samples),
        line, samples: Some(samples), commands, group_db, playback, table,
        elapsed: 0., requested: false, talking: false,
    });
    Ok(())
}

impl IntroVoice {
    /// The line of the next match's intro.
    #[cfg(not(target_os = "android"))]
    pub(crate) fn prepare(&mut self, root: &std::path::Path, language: Voices, cue: &str, seed: u32) -> Result<(), String> {
        // Without its line the intro is silent, not the last match's.
        (self.samples, self.elapsed, self.seconds, self.requested) = (None, 0., 0., false);
        let (line, samples) = intro_line(root, language, cue, seed)?;
        self.seconds = intro_seconds(&samples);
        (self.line, self.samples) = (line, Some(samples));
        Ok(())
    }

    pub(crate) fn start(&mut self) {
        let Some(samples) = self.samples.take() else { return };
        // A disabled audio plugin never installs this resource. A backend
        // without an output device never creates the decoder.
        if self.playback.compare_exchange(VOICE_IDLE, VOICE_QUEUED, Ordering::Relaxed, Ordering::Relaxed).is_err() {
            return;
        }
        self.requested = self.commands.send(Command::Play(samples, false)).is_ok();
        if self.requested {
            log_line!("speech_intro event=play cue={} file={}/{}", self.line.message, self.line.folder, self.line.file);
        }
    }

    pub(crate) fn advance(&mut self, dt: f32) -> bool {
        let busy = self.requested && self.playback.load(Ordering::Relaxed) >= VOICE_QUEUED;
        if busy {
            self.elapsed += dt;
        }
        busy && self.elapsed <= INTRO_BUSY_LIMIT
    }

    pub(crate) fn update(
        &mut self,
        listening: &super::engine_sound::Listening,
        mode: Option<&super::engine_sound::AudioMode>,
        active: bool,
    ) {
        if !self.requested {
            return;
        }
        let state = self.playback.load(Ordering::Relaxed);
        let playing = active && state == VOICE_PLAYING;
        if let Some(Ok(mut mix)) = mode.map(|mode| mode.0.lock()) {
            if playing && !self.talking && mix.mode() != audio_mix::INTRO && ducks(listening.speech_trim()) {
                self.talking = mix.set_tied(audio_mix::TALKING);
            } else if !playing && self.talking {
                mix.release();
                self.talking = false;
            }
        }
        let trim = listening.speech_trim();
        let level = self.table.as_ref().map_or(-9. + trim, |table| {
            listening.modes().group_db(table, listening.camera(), CODRIVER, trim)
        });
        self.group_db[0].store(level.to_bits(), Ordering::Relaxed);
        if !active || state == VOICE_IDLE {
            self.requested = false;
            if state != VOICE_IDLE {
                let _ = self.commands.send(Command::Stop);
            }
            log_line!("speech_intro event={} cue={}", if active { "complete" } else { "stop" }, self.line.message);
        }
    }
}

/// A drift event the player drives alone (Drift GP, Freestyle): one entry, without the virtual
/// rivals, which `numCarsInRace` leaves out (controller type 3) [I: the original's race place of
/// a car alone on the track is taken as the first].
fn solo_view(
    driving: &super::Driving,
    trial: &super::time_trial::Trial,
    event: &super::drift_event::DriftEvent,
    kind: Kind,
    career: Option<&speech::CareerRace>,
) -> RaceView {
    let player = &driving.runtime;
    let clock = trial.race_time(player.ticks);
    let run = event.run();
    let vehicle = &player.state.car.owner.vehicle;
    let wheels = grid_tools::tyre_audio::wheel_positions(vehicle, &player.state.car.owner.physical);
    let velocity = player.velocity();
    let laps = run.map_or(Vec::new(), |s| s.lap_times(0));
    let car = speech::Car::read(vehicle);
    // 0x430F50: half the car's physical mass, as in `view`.
    let mass = f32::from_bits(player.state.car.owner.physical[0x3f0 / 4]);
    let hit = player.impacts_off_track().iter().any(|x| x.impact >= 0.5 * mass);
    RaceView {
        career: career.cloned(),
        clock: clock.unwrap_or(0.),
        started: clock.is_some(),
        over: trial.finished(),
        track_laps: event.laps,
        entries: vec![Entry {
            time: clock.unwrap_or(0.),
            progress: run.map_or(0., |s| s.laps_covered(0)),
            laps: laps.len() as u32,
            speed: (velocity[0] * velocity[0] + velocity[1] * velocity[1] + velocity[2] * velocity[2]).sqrt(),
            position: 1,
            finished: trial.finished(),
            last_lap: laps.last().copied(),
            terminal: vehicle[0xd234 / 4] != 7,
            damage: car.total(),
            racing: !trial.finished(),
            ..Default::default()
        }],
        kind,
        contacts: if hit { vec![speech::Contact { car: 0, other: None }] } else { Vec::new() },
        car,
        off_track: driving.reset_line.as_ref().is_some_and(|line| !line.on_track(&wheels)),
        wrong_way: super::race_hud::wrong_way(driving),
        parts_lost: parts_lost(player),
        teammate_number: -1,
        ..Default::default()
    }
}

/// 0x9FF4F0 reports a part when its detached body is made: the parts detached this tick.
fn parts_lost(player: &grid_tools::source_vehicle::Runtime) -> Vec<u32> {
    player
        .parts()
        .changes
        .iter()
        .filter(|c| c.state == grid_tools::loose_parts::State::Detached)
        .filter_map(|c| speech::part_id(c.part))
        .collect()
}

/// What the extra lines ask of the race (`speech::extra`, docs/EXTRA_SPEECH.md).
fn extra_view(
    driving: &super::Driving,
    drift: Option<&super::drift_event::DriftEvent>,
    touge: Option<&super::touge_event::TougeEvent>,
    career: Option<&speech::CareerRace>,
) -> speech::extra::View {
    use grid_tools::loose_parts::State;
    let player = &driving.runtime;
    let vehicle = &player.state.car.owner.vehicle;
    let pose = player.pose();
    let loose = |end: &str| player.parts().changes.iter().any(|c| c.state == State::Loose && c.part.starts_with(end));
    let mut headlights = [0; 2];
    if player.deformation_enabled {
        for side in 0..2 {
            // A side is dark once all its lamps are smashed.
            let lamps = FRONT_LAMPS.skip(side).step_by(2);
            let mut known = lamps.filter_map(|c| grid_world::deformation_publication::lamp_cluster_smashed(vehicle, c)).peekable();
            if known.peek().is_some() {
                headlights[0] += u32::from(known.all(|smashed| smashed));
                headlights[1] += 1;
            }
        }
    }
    let [flag_touched, flag_zone] = drift.map_or([false; 2], |d| d.speech_flags());
    speech::extra::View {
        windscreen: player.windscreen_smashed(),
        headlights,
        bumpers: [loose("bumper_f"), loose("bumper_b")],
        // The car's up axis is level or points down.
        on_roof: pose[5] < 0.3,
        line_distance: drift
            .and(driving.reset_line.as_ref())
            .map_or(0., |line| line.limits_near([pose[12], pose[13], pose[14]]).1.abs()),
        flag_touched,
        flag_zone,
        penalty_cost: touge.is_some_and(|event| event.penalties_cost_the_win()),
        sponsor_limit: career.is_some_and(|c| c.sponsor_no_damage)
            && grid_tools::source_vehicle::assists::mechanical_damage::indicators(vehicle).is_some_and(|s| s.any),
        places: driving.opponents.as_ref().map_or(Vec::new(), |o| o.positions(player)),
    }
}

/// The race as the collector sees it, from the shared-world standings.
fn view(
    driving: &super::Driving,
    trial: Option<&super::time_trial::Trial>,
    kind: Kind,
    player_slot: usize,
    ids: &Identities,
    career: Option<&speech::CareerRace>,
) -> Option<RaceView> {
    let o = driving.opponents.as_ref()?;
    let standings = &o.standings;
    let clock = trial.and_then(|t| t.race_time(driving.runtime.ticks));
    let speeds = o.speeds(&driving.runtime);
    let positions = o.positions(&driving.runtime);
    let order = standings.order();
    let player = &driving.runtime;
    // Car 0 is the player (its own runtime); the opponents are the shared world's cars 1….
    let car = |k: usize| if k == 0 { Some(player) } else { o.multi.cars.get(k) };
    let entries = (0..standings.len())
        .map(|k| {
            let laps = standings.lap_times(k);
            Entry {
                time: standings.finished(k).unwrap_or(clock.unwrap_or(0.)),
                progress: standings.progress(k),
                laps: laps.len() as u32,
                speed: speeds.get(k).copied().unwrap_or(0.) as f32,
                position: order.iter().position(|&c| c == k).map_or(0, |p| p + 1),
                finished: standings.status(k) == grid_tools::race::Status::Finished,
                // The opponents fill the other grid slots in order.
                grid: match k {
                    0 => player_slot,
                    k if k - 1 < player_slot => k - 1,
                    k => k,
                },
                last_lap: laps.last().copied(),
                ai: k != 0,
                terminal: car(k).is_some_and(|c| c.state.car.owner.vehicle[0xd234 / 4] != 7),
                damage: car(k).map_or(0., |c| {
                    let vehicle = &c.state.car.owner.vehicle;
                    if k == 0 { speech::Car::read(vehicle).total() } else { speech::ai_total_percent(vehicle) }
                }),
                key: ids.entries.get(k).map_or(0, |i| i.key),
                team: ids.entries.get(k).map_or(0, |i| i.team),
                driver: ids.entries.get(k).map_or(0, |i| i.driver),
                // The track order's key: the arc along the racing line every frame, finished
                // cars included [I: nearest line point; the original's route tracker +0x78].
                arc: positions.get(k).map_or(0., |&p| o.ai.line.arc(p)),
                racing: standings.status(k) == grid_tools::race::Status::Racing,
            }
        })
        .collect();
    // 0x430F50 on every car: a contact whose impulse is at least half the car's physical mass
    // (car +DB0 → +3F0) [I: the port's solved contact impulse].
    let mut contacts = Vec::new();
    for k in 0..o.race_cars() {
        let Some(c) = car(k) else { continue };
        let mass = f32::from_bits(c.state.car.owner.physical[0x3f0 / 4]);
        for (impact, other) in o.multi.contact_impacts(k) {
            if impact.impact >= 0.5 * mass {
                let other = match other {
                    grid_tools::source_vehicle::multi::Contacted::Car(j) if j < o.race_cars() => Some(j),
                    _ => None,
                };
                contacts.push(speech::Contact { car: k, other });
            }
        }
    }
    let vehicle = &player.state.car.owner.vehicle;
    let wheels = grid_tools::tyre_audio::wheel_positions(vehicle, &player.state.car.owner.physical);
    Some(RaceView {
        career: career.cloned(),
        // 0x8EF920: any HUD damage icon lit, only read with a no-damage objective.
        damage_indicator: career.is_some_and(|c| c.no_damage)
            && grid_tools::source_vehicle::assists::mechanical_damage::indicators(vehicle).is_some_and(|s| s.any),
        clock: clock.unwrap_or(0.),
        started: clock.is_some(),
        over: standings.over(),
        track_laps: standings.laps(),
        entries,
        player: 0,
        kind,
        contacts,
        car: speech::Car::read(vehicle),
        // The player's driver test of type 11 on the racing line [I: the port's player has no
        // driver object; the AI's test is applied to its wheel anchors].
        off_track: driving.reset_line.as_ref().is_some_and(|line| !line.on_track(&wheels)),
        wrong_way: super::race_hud::wrong_way(driving),
        // Set by the caller from the event resources.
        drift: None,
        class_place: 0,
        hour: None,
        touge_penalties: None,
        parts_lost: parts_lost(player),
        // Set by the caller from the player car's carsetup (`speech::open_cockpit`).
        open_cockpit: false,
        status_changes: Vec::new(),
        ai_events: Vec::new(),
        teammate: ids.teammate,
        teammate_number: ids.teammate_number,
        extra: None,
    })
}

/// Classes numbered from 0 in the order of their values (`class_positions` clamps at 5).
fn dense(sort: &[i32]) -> Vec<i32> {
    let mut values = sort.to_vec();
    values.sort_unstable();
    values.dedup();
    sort.iter().map(|v| values.binary_search(v).unwrap_or(0) as i32).collect()
}

/// A Pro Touge stands still with its last car's finish, and only then it is known that the
/// penalties cost the win: with the extras the engineer gets a few seconds more to say it.
fn speaks_on(penalties_cost: bool, after: f64, busy: bool) -> bool {
    penalties_cost && grid_tools::extra_content::cut_content() && (after < 8. || busy)
}

#[allow(clippy::too_many_arguments)]
fn tick(
    mut sound: ResMut<SpeechSound>,
    driving: Res<super::Driving>,
    listening: super::engine_sound::Listening,
    mode: Option<Res<super::engine_sound::AudioMode>>,
    drift: Option<Res<super::drift_event::DriftEvent>>,
    le_mans: Option<Res<super::le_mans_event::LeMansEvent>>,
    touge: Option<Res<super::touge_event::TougeEvent>>,
    derby: Option<Res<super::demolition_event::DemolitionEvent>>,
    classes: Option<Res<super::post_race::CarClasses>>,
    flashback: Option<Res<super::flashback::Flashback>>,
    intro: Option<Res<IntroVoice>>,
) {
    if intro.as_ref().is_some_and(|intro| intro.requested) {
        return;
    }
    let sound = &mut *sound;
    let now = (driving.segment, driving.runtime.ticks);
    if sound.last.is_some_and(|(segment, _)| segment != now.0) {
        // Restart Race: 0x452520(1) and 0x444E30(1).
        sound.collector.restart();
        sound.manager.reset_race();
        let _ = sound.commands.send(Command::Stop);
        sound.ends = 0.;
        sound.after = 0.;
        sound.statuses.clear();
    }
    let mut time = now.1 as f64 * f64::from(DELTA) + sound.after;
    let mut busy = time < sound.ends;
    let speaks_on = sound.last == Some(now)
        && !driving.paused
        && speaks_on(touge.as_ref().is_some_and(|event| event.penalties_cost_the_win()), sound.after, busy);
    if speaks_on {
        sound.after += f64::from(DELTA);
        time += f64::from(DELTA);
        busy = time < sound.ends;
    }
    // 427ED0: Talking returns to the remembered mode once the voice has stopped.
    if sound.talking && !busy {
        sound.talking = false;
        if let Some(Ok(mut mix)) = mode.as_ref().map(|m| m.0.lock())
            && mix.release()
        {
            log_line!("audio_mode version=1 event=set mode={} after=speech", audio_mix::MODE_NAMES[mix.mode()]);
        }
    }
    let (camera, modes) = (listening.camera(), listening.modes());
    let trim = listening.speech_trim();
    for (slot, group) in [CODRIVER, PA].into_iter().enumerate() {
        let level = sound.table.as_ref().map_or(-9., |t| modes.group_db(t, camera, group, trim));
        sound.group_db[slot].store(level.to_bits(), Ordering::Relaxed);
    }
    let fresh = (sound.last != Some(now) || speaks_on) && now.1 != 0 && driving.failure.is_none();
    let since = sound.last.replace(now);
    let (root, language) = (sound.root.clone(), sound.language);
    let exists = |line: &Line| grid_formats::game_fs::is_file(line.path(&root, language));
    // A flashback jump-in: 0x452520(0) and `usedFlashback` [I: taken when the flashback manager
    // counts one used].
    let used = flashback.as_ref().map_or(0, |f| f.manager.used);
    if used > sound.flashbacks {
        sound.collector.flashback();
    }
    sound.flashbacks = used;
    let out = if driving.paused {
        // The pause menu: the original's Paused mix clears the queue and stops speech; the
        // collector clears its records once.
        sound.collector.pause();
        sound.manager.frame(0., &speech::Params::default(), busy, true, &exists)
    } else if fresh {
        let format = drift.as_ref().map(|d| d.format);
        let day = le_mans.as_deref().filter(|event| event.limit.is_some());
        let kind = Kind {
            drift: drift.is_some(),
            drift_battle: format == Some(grid_tools::virtual_race::Format::DriftBattle),
            drift_freestyle: format == Some(grid_tools::virtual_race::Format::DriftFreestyle),
            // 0x451A20: the 24 Hours, else the `Endurance` discipline (the Le Mans Series, whose
            // races carry the cars' classes). Another race on the Sarthe is a normal race.
            le_mans: day.is_some() || classes.as_ref().is_some_and(|c| !c.0.is_empty()),
            le_mans_24: day.is_some(),
            touge: touge.is_some() || sound.track.midnight_touge,
            midnight_touge: sound.track.midnight_touge,
            derby: derby.is_some(),
            japan: sound.track.japan,
            downhill: sound.track.downhill,
        };
        let trial = listening.trial.as_deref();
        let Some(mut v) = view(&driving, trial, kind, sound.player_slot, &sound.identities, sound.career.as_ref())
            .or_else(|| Some(solo_view(&driving, trial?, drift.as_deref()?, kind, sound.career.as_ref())))
        else {
            return;
        };
        v.open_cockpit = sound.open_cockpit;
        if let Some(o) = driving.opponents.as_ref() {
            // 0x90B5B0: the place within the car's class.
            let sort: Vec<i32> = match (day, classes.as_ref()) {
                (Some(event), _) => event.classes.iter().map(|c| c.sort_order).collect(),
                (None, Some(c)) => c.0.iter().map(|name| c.0.iter().position(|n| n == name).unwrap_or(0) as i32).collect(),
                _ => Vec::new(),
            };
            v.class_place = o.standings.class_positions(&dense(&sort)).first().map_or(0, |p| p + 1);
        }
        v.hour = day.map(|event| (event.time_of_day * 24.) as u32);
        v.touge_penalties = touge.as_ref().map(|event| event.penalties[0].counts[event.run]);
        // 0x438C10 copies the player's drift scorer (car 0) into its record (0x4390F7).
        v.drift = drift.as_ref().and_then(|d| d.speech_state());
        if grid_tools::extra_content::cut_content() {
            v.extra = Some(extra_view(&driving, drift.as_deref(), touge.as_deref(), sound.career.as_ref()));
        }
        // The choreographer's messages since the last speech frame (several ticks can pass).
        if let Some(o) = driving.opponents.as_ref() {
            v.ai_events = o
                .ai_messages
                .iter()
                .filter(|&&(segment, t, _)| since.is_none_or(|(s, last)| segment != s || t > last))
                .map(|&(.., m)| m)
                .collect();
        }
        // 0x9E64E0 broadcasts a TerminalDamageMessage when a car's status leaves running (7).
        if let Some(o) = driving.opponents.as_ref() {
            let statuses: Vec<u32> = (0..o.race_cars())
                .map(|k| if k == 0 { &driving.runtime } else { &o.multi.cars[k] })
                .map(|c| c.state.car.owner.vehicle[0xd234 / 4])
                .collect();
            if statuses.len() == sound.statuses.len() {
                v.status_changes = statuses
                    .iter()
                    .zip(&sound.statuses)
                    .enumerate()
                    .filter(|(_, (now, before))| now != before && **now != 7)
                    .map(|(k, (now, _))| (k, *now))
                    .collect();
            }
            sound.statuses = statuses;
        }
        let params = sound.collector.update(&v, DELTA).clone();
        sound.manager.frame(DELTA, &params, busy, false, &exists)
    } else {
        return;
    };
    if let Some(event) = out.crowd {
        // Bounded when no crowd sound drains it (a track without crowds).
        if sound.crowd.len() >= 8 {
            sound.crowd.remove(0);
        }
        sound.crowd.push(event);
        log_line!("speech_audio version=1 event=crowd level={} hold={}", event.0, event.1);
    }
    if out.stop {
        let _ = sound.commands.send(Command::Stop);
        sound.ends = time;
    }
    if let Some(line) = out.play {
        let path = line.path(&root, language);
        match grid_formats::game_fs::read(&path) {
            Ok(bytes) => {
                let samples: Arc<[i16]> = bytes.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
                sound.ends = time + samples.len() as f64 / f64::from(speech::LINE_RATE);
                let _ = sound.commands.send(Command::Play(samples, line.pa));
                log_line!("speech_audio version=1 event=play message={} file={}/{} tick={}", line.message, line.folder, line.file, now.1);
                // 0x42FFC0 → 0x411D40: Talking while the line plays, not for PA lines.
                if !line.pa
                    && ducks(trim)
                    && let Some(Ok(mut mix)) = mode.as_ref().map(|m| m.0.lock())
                    && mix.set_tied(audio_mix::TALKING)
                {
                    sound.talking = true;
                    log_line!("audio_mode version=1 event=set mode=Talking");
                }
            }
            Err(error) => warn!("speech line {}: {error}", path.display()),
        }
    }
}

/// Whether a line lowers the other sounds: not with the Speech Volume at 0. Three races of the
/// original recorded that way hold no Talking mix (docs/MUSIC_RESEARCH.md §7).
fn ducks(speech_trim: f32) -> bool {
    speech_trim > audio_mix::NOISE_FLOOR
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_nobody_hears_does_not_quiet_the_race() {
        assert!(!ducks(audio_mix::slider_db(0.)));
        assert!(ducks(audio_mix::slider_db(0.1)) && ducks(audio_mix::slider_db(1.)));
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_voice_and_the_name_follow_the_settings() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT"));
        let of = |text: &str| {
            let mut settings = crate::settings::Settings::default();
            settings.apply(text, std::path::Path::new(".")).unwrap();
            let voice = Voice::of(&settings, &root);
            (voice.language, voice.name.unwrap_or("off".into()))
        };
        let english = "[game]\nspeech_language = english\n";
        let german = "[game]\nspeech_language = german\n";
        assert_eq!(of(english), (Voices::English, "M_46".into()));
        assert_eq!(of(german), (Voices::German, "off".into()));
        assert_eq!(of(&format!("{english}audio_name = off\nplayer_name = Adam Smith\n")).1, "off");
        assert_eq!(of(&format!("{english}player_name = adam smith\n")).1, "M_02");
        assert_eq!(of(&format!("{german}player_name = Tobias\n")).1, "M_46");
        assert_eq!(of(&format!("{german}audio_name = german M_03\n")).1, "M_03");
        // English M_03 is Alan, whom the German voices do not know; both know Alexander.
        assert_eq!(of(&format!("{german}audio_name = M_05\n")).1, "M_01");
        assert_eq!(of(&format!("{german}audio_name = M_03\n")).1, "off");
    }

    /// The engineer remembers over races and starts what he said how often; a missing or
    /// foreign file is an empty memory.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn play_counts_last_from_race_to_race() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT"));
        let rules = Arc::new(Rules::load(&root).unwrap());
        let dir = std::env::temp_dir().join(format!("grid-speech-counts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let names: Vec<String> = rules.messages.iter().filter(|m| rules.events[m.event].on).map(|m| m.name.clone()).collect();
        let mut race = Manager::new(rules.clone(), SEED);
        assert_eq!(load_counts(&mut race, &dir), 0);
        race.set_total(&names[0], 3);
        race.set_total(&names[1], 1);
        store_counts(&race, &dir).unwrap();
        let mut next = Manager::new(rules.clone(), SEED);
        assert_eq!(load_counts(&mut next, &dir), 2);
        assert!(next.totals().eq(race.totals()));
        std::fs::write(dir.join(COUNTS), format!("something else\n{} 3\n", names[0])).unwrap();
        assert_eq!(load_counts(&mut Manager::new(rules, SEED), &dir), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
