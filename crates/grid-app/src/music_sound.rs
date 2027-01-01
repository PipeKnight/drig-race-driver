//! The original's music (docs/MUSIC_RESEARCH.md): the race's song in layers and the replay's song
//! after it (`grid_tools::music::Director`), and the menu's song by the garage. Read from the
//! player's installation beside the game; a missing file leaves that music out. Presentation
//! only.
use crate::voice_out::Tapped;
use bevy::{
    audio::{AddAudioSource, ChannelCount, SampleRate, Source},
    prelude::*,
};
use grid_tools::{
    audio_mix::{self, Table},
    music::{self, CHANNELS, DELTA, Director, Installed, MenuFade, MenuPlayer, MenuSong, Mode, Order, Player, Race, Scene, Track},
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};

const RATE: u32 = grid_tools::engine_audio::RATE;
/// Updates made up at most in one frame after a stall.
const CATCH_UP: f32 = 0.25;
const MPH: f32 = 2.236_936_3;

enum Message {
    /// A song that finished loading, for the order it answers.
    Play(u32, Arc<[u8]>),
    Stop,
    Level([[f32; 2]; CHANNELS]),
    Menu(Arc<[i16]>),
    MenuLevel(f32),
    MenuRewind,
}

#[derive(Asset, TypePath)]
pub(crate) struct MusicSource {
    messages: Mutex<Option<Receiver<Message>>>,
    /// The number of the last order: a song that loads late for an older one is dropped.
    wanted: Arc<AtomicU32>,
}
pub(crate) struct Decoder {
    messages: Option<Receiver<Message>>,
    wanted: Arc<AtomicU32>,
    race: Player,
    menu: Option<MenuPlayer>,
    frame: [f32; 2],
    channel: usize,
    count: usize,
}
impl Decoder {
    fn receive(&mut self) {
        let Some(messages) = &self.messages else { return };
        while let Ok(message) = messages.try_recv() {
            match message {
                Message::Play(order, song) if order == self.wanted.load(Ordering::Relaxed) => self.race.play(song),
                Message::Play(..) => {}
                Message::Stop => self.race.stop(),
                Message::Level(gains) => self.race.level(gains),
                Message::Menu(song) => self.menu = Some(MenuPlayer::new(song)),
                Message::MenuLevel(gain) => {
                    if let Some(menu) = &mut self.menu {
                        menu.target = gain;
                    }
                }
                Message::MenuRewind => {
                    if let Some(menu) = &mut self.menu {
                        menu.rewind();
                    }
                }
            }
        }
    }
}
impl Iterator for Decoder {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.channel == 0 {
            if self.count.is_multiple_of(64) {
                self.receive();
            }
            self.count = self.count.wrapping_add(1);
            self.frame = self.race.frame();
            if let Some(menu) = &mut self.menu {
                let song = menu.frame();
                self.frame[0] += song[0];
                self.frame[1] += song[1];
            }
        }
        let value = self.frame[self.channel];
        self.channel ^= 1;
        Some(value)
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
impl Decodable for MusicSource {
    type Decoder = Tapped<Decoder>;
    fn decoder(&self) -> Self::Decoder {
        Tapped::new(Decoder {
            // One decoder owns the queue; a second decoder plays nothing.
            messages: self.messages.lock().ok().and_then(|mut m| m.take()),
            wanted: self.wanted.clone(),
            race: Player::default(),
            menu: None,
            frame: [0.; 2],
            channel: 0,
            count: 0,
        })
    }
}

/// The voice's queue, its orders' counter and the source to start.
fn voice() -> (Sender<Message>, Arc<AtomicU32>, MusicSource) {
    let (messages, receiver) = channel();
    let wanted = Arc::new(AtomicU32::new(0));
    (messages, wanted.clone(), MusicSource { messages: Mutex::new(Some(receiver)), wanted })
}

#[derive(Resource)]
struct Pending(Option<MusicSource>);

fn start(mut commands: Commands, mut pending: ResMut<Pending>, mut assets: ResMut<Assets<MusicSource>>) {
    if let Some(source) = pending.0.take() {
        // ONCE: the decoder never ends (F482).
        commands.spawn((AudioPlayer(assets.add(source)), PlaybackSettings::ONCE));
    }
}

fn play_source(app: &mut App, source: MusicSource) {
    app.add_audio_source::<MusicSource>().insert_resource(Pending(Some(source))).add_systems(Startup, start);
}

fn seed() -> u32 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.subsec_nanos())
}

/// What [`look`] found, as bits: 1 the menu's songs, 2 the race's. Both until a screen has looked.
static FOUND: AtomicU32 = AtomicU32::new(3);

/// Which music the installation holds, for the settings' rows.
fn look(root: &Path) -> Installed {
    let found = music::installed(root);
    FOUND.store(u32::from(found.menu) | u32::from(found.race) << 1, Ordering::Relaxed);
    if !(found.menu && found.race) {
        println!("music version=1 event=absent menu={} race={}", !found.menu, !found.race);
    }
    found
}
pub(crate) fn installed() -> Installed {
    let found = FOUND.load(Ordering::Relaxed);
    Installed { menu: found & 1 != 0, race: found & 2 != 0 }
}

/// The race's music.
#[derive(Resource)]
pub(crate) struct RaceMusic {
    root: PathBuf,
    table: Arc<Table>,
    director: Director,
    /// The song the career gives the race; the menu may change the mode during it.
    key: Option<u32>,
    mode: Mode,
    messages: Sender<Message>,
    wanted: Arc<AtomicU32>,
    due: f32,
    segment: Option<u64>,
}

/// `song`: `[game] race_song`, the career's song for a key race.
pub(crate) fn install(app: &mut App, root: &Path, table: Arc<Table>, mode: Mode, song: Option<u32>) {
    if !look(root).race {
        return;
    }
    let (sound, source) = race(root.to_owned(), table, mode, song);
    play_source(app, source);
    app.insert_resource(sound).add_systems(Update, play.in_set(crate::engine_sound::Hear));
    crate::engine_sound::order_hearing(app);
    println!("music version=1 event=queued mode={} song={}", mode.key(), song.unwrap_or(0));
}

fn race(root: PathBuf, table: Arc<Table>, mode: Mode, key: Option<u32>) -> (RaceMusic, MusicSource) {
    let (messages, wanted, source) = voice();
    let director = Director::new(mode, key, seed());
    (RaceMusic { root, table, director, key, mode, messages, wanted, due: 0., segment: None }, source)
}

impl RaceMusic {
    /// The song the career gives the race that follows in the same app.
    #[cfg(not(target_os = "android"))]
    pub(crate) fn next_race(&mut self, key: Option<u32>) {
        let stop = self.director.restart();
        self.director = Director::new(self.mode, key, seed());
        self.key = key;
        if let Some(order) = stop {
            self.order(order);
        }
    }

    fn order(&mut self, order: Order) {
        let number = self.wanted.fetch_add(1, Ordering::Relaxed) + 1;
        match order {
            Order::Stop => {
                let _ = self.messages.send(Message::Stop);
                log_line!("music version=1 event=stop");
            }
            Order::Play(track) => {
                log_line!("music version=1 event=play file={}", track.file());
                let (root, messages, wanted) = (self.root.clone(), self.messages.clone(), self.wanted.clone());
                std::thread::spawn(move || match track.load(&root) {
                    Ok(song) if wanted.load(Ordering::Relaxed) == number => {
                        let _ = messages.send(Message::Play(number, song));
                    }
                    Ok(_) => {}
                    Err(error) => warn!("Music unavailable: {error}"),
                });
            }
        }
    }
    /// The updates due in `seconds` of `scene`, and the levels at the group's `group_db`.
    fn advance(&mut self, seconds: f32, mode: Mode, scene: &Scene, group_db: f32) {
        if mode != self.mode {
            // 0x47B040: the option applies at once; the song stops or a new one starts.
            let stop = self.director.restart();
            self.director = Director::new(mode, self.key, seed());
            self.mode = mode;
            if let Some(order) = stop {
                self.order(order);
            }
        }
        self.due = (self.due + seconds).min(CATCH_UP);
        let mut levels = None;
        while self.due >= DELTA {
            self.due -= DELTA;
            let (order, now) = self.director.tick(DELTA, scene);
            levels = Some(now);
            if let Some(order) = order {
                self.order(order);
            }
        }
        if let (Some(levels), Some(track)) = (levels, self.director.playing()) {
            let _ = self.messages.send(Message::Level(music::gains(track, &levels, group_db)));
        }
    }
    pub(crate) fn playing(&self) -> Option<Track> {
        self.director.playing()
    }
}

/// The results, their replays and staged scenes (`StatePostRace`); not the wreck screen, which
/// interrupts a race that can still go on.
fn after_race(stage: crate::post_race::Stage) -> bool {
    use crate::post_race::{Return, Stage};
    !matches!(stage, Stage::Hidden | Stage::Wreck | Stage::Confirm(_, Return::Wreck))
}

/// Music Volume as a group trim in dB (4124A0, slider kind 3).
fn trim(volume: u8) -> f32 {
    audio_mix::slider_db(f32::from(volume) / 100.)
}

#[allow(clippy::too_many_arguments)]
fn play(
    mut sound: ResMut<RaceMusic>,
    driving: Res<crate::Driving>,
    listening: crate::engine_sound::Listening,
    menu: Option<Res<crate::pause_menu::PauseMenu>>,
    post: Option<Res<crate::post_race::PostRace>>,
    drift: Option<Res<crate::drift_event::DriftEvent>>,
    le_mans: Option<Res<crate::le_mans_event::LeMansEvent>>,
    flashback: Option<Res<crate::flashback::Flashback>>,
    time: Res<Time<Real>>,
) {
    let sound = &mut *sound;
    let (volume, mode) = menu.as_ref().map_or((100, sound.mode), |m| (m.values.music, m.values.race_music));
    let group = listening.modes().group_db(&sound.table, listening.camera(), music::RACE_GROUP, trim(volume));
    if sound.segment.replace(driving.segment).is_some_and(|before| before != driving.segment)
        && let Some(order) = sound.director.restart()
    {
        sound.order(order);
    }
    // The pause menu holds the song's layers; its mix silences the group (Paused, -48 dB).
    let paused = menu.is_some_and(|m| m.open);
    let [x, y, z, _] = driving.runtime.velocity();
    let speed = Vec3::new(x, y, z).length();
    let (place, laps, done) = if let Some(o) = &driving.opponents {
        let standings = &o.standings;
        let place = standings.order().iter().position(|&c| c == 0).map_or(1, |p| p as u32 + 1);
        (place, standings.laps(), standings.lap_times(0).len() as u32)
    } else if let Some(event) = &drift {
        (1, event.laps, event.run().map_or(0, |run| run.lap_times(0).len() as u32))
    } else {
        (1, 0, 0)
    };
    // The last 120 s of the day's real length (0x434440).
    let clock = listening.trial.as_ref().and_then(|t| t.race_time(driving.runtime.ticks));
    let limit = le_mans.as_ref().and_then(|event| event.limit);
    let scene = Scene {
        race: Race {
            mph: speed * MPH,
            place,
            last_lap: laps == done + 1,
            replay: listening.replay_session().is_some()
                || flashback.is_some_and(|f| f.stage != crate::flashback::Stage::Idle),
        },
        after_race: post.is_some_and(|p| after_race(p.stage)),
        le_mans_end: limit.zip(clock).is_some_and(|(limit, clock)| limit > 120. && clock >= limit - 120.),
    };
    sound.advance(if paused { 0. } else { time.delta_secs() }, mode, &scene, group);
    if paused && let Some(track) = sound.playing() {
        let levels = [audio_mix::NOISE_FLOOR; CHANNELS];
        let _ = sound.messages.send(Message::Level(music::gains(track, &levels, group)));
    }
}

/// The menu's song, decoding beside the opening screen.
#[derive(Resource)]
struct MenuMusic {
    loading: Option<Mutex<Receiver<Result<MenuSong, String>>>>,
    messages: Sender<Message>,
    /// The Music group on a front-end screen at full volume.
    group_db: f32,
    volume: u8,
    fade: MenuFade,
    /// A film is on: it stops the song, which starts again after it (0x57FA20, 0x59B6A0).
    film: bool,
}

/// The song of the hosted garage behind a front-end screen, `femusic` without one.
pub(crate) fn install_menu(app: &mut App, root: &Path, volume: u8) {
    if crate::frame_pacing::audio_off() || !app.is_plugin_added::<bevy::audio::AudioPlugin>() {
        return;
    }
    if !look(root).menu {
        return;
    }
    let table = match Table::load(root) {
        Ok(table) => table,
        Err(error) => {
            warn!("Audio group mix unavailable; no menu music: {error}");
            return;
        }
    };
    let garage = app.world().get_resource::<crate::garage_world::GarageCamera>().map_or(1, |camera| camera.phase());
    let (send, receive) = channel();
    let root = root.to_owned();
    std::thread::spawn(move || {
        let _ = send.send(MenuSong::load(&root, garage));
    });
    let (messages, _, source) = voice();
    play_source(app, source);
    app.insert_resource(MenuMusic {
        loading: Some(Mutex::new(receive)),
        messages,
        group_db: menu_db(&table),
        volume,
        fade: MenuFade::default(),
        film: false,
    })
    .add_systems(Update, play_menu);
    println!("music version=1 event=queued file={} garage={garage}", music::menu_song(garage));
}

fn menu_db(table: &Table) -> f32 {
    table.group_db(audio_mix::NORMAL, audio_mix::Camera::FrontEnd, music::MENU_GROUP, 0.)
}

fn play_menu(
    mut sound: ResMut<MenuMusic>,
    time: Res<Time<Real>>,
    fade: Option<Res<crate::transition::Fade>>,
    front: Option<Res<crate::front_end::FrontEnd>>,
    film: Option<Res<crate::film::HoldsInput>>,
) {
    let sound = &mut *sound;
    if let Some(loading) = &sound.loading {
        use std::sync::mpsc::TryRecvError;
        let received = loading.lock().map_or(Err(TryRecvError::Disconnected), |r| r.try_recv());
        match received {
            Err(TryRecvError::Empty) => return,
            Ok(Ok(song)) => {
                let _ = sound.messages.send(Message::Menu(song.pcm));
            }
            Ok(Err(error)) => warn!("Menu music unavailable: {error}"),
            Err(TryRecvError::Disconnected) => {}
        }
        sound.loading = None;
    }
    if let Some(front) = front {
        sound.volume = front.options.music;
    }
    if film.is_some() {
        sound.film = true;
        let _ = sound.messages.send(Message::MenuLevel(0.));
        return;
    }
    if std::mem::take(&mut sound.film) {
        sound.fade = MenuFade::default();
        let _ = sound.messages.send(Message::MenuRewind);
    }
    let leaving = fade.is_some_and(|f| f.leaving());
    let gain = sound.fade.tick(time.delta_secs(), leaving).map_or(0., |db| {
        audio_mix::backend_gain(db, sound.group_db + trim(sound.volume), Some(0.))
    });
    let _ = sound.messages.send(Message::MenuLevel(gain));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(decoder: &mut Tapped<Decoder>, seconds: f32) -> f32 {
        let count = (seconds * RATE as f32) as usize * 2;
        ((0..count).map(|_| decoder.next().unwrap().powi(2)).sum::<f32>() / count as f32).sqrt()
    }

    /// The whole path the player gets: system, messages and decoder.
    #[test]
    fn the_menu_song_fades_in_follows_its_volume_and_leaves() {
        let (messages, _, source) = voice();
        let mut decoder = source.decoder();
        let (send, receive) = channel();
        // A 1 kHz tone; the output stage removes a constant level.
        let pcm = (0..64_000).map(|i| if i / 2 % 32 < 16 { 16_384 } else { -16_384 }).collect();
        send.send(Ok(MenuSong { pcm })).unwrap();
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .insert_resource(MenuMusic {
                loading: Some(Mutex::new(receive)),
                messages,
                group_db: -6.,
                volume: 100,
                fade: MenuFade::default(),
                film: false,
            })
            .add_systems(Update, play_menu);
        let mut step = |app: &mut App, frames: usize| {
            let mut level = 0.;
            for _ in 0..frames {
                app.world_mut().resource_mut::<Time<Real>>().advance_by(Duration::from_secs_f32(1. / 30.));
                app.update();
                level = rms(&mut decoder, 1. / 30.);
            }
            level
        };
        let early = step(&mut app, 3);
        let full = step(&mut app, 90);
        assert!(early > 0. && early < full * 0.2, "{early} {full}");
        app.world_mut().resource_mut::<MenuMusic>().volume = 50;
        let half = step(&mut app, 5);
        assert!((half / full - 10f32.powf(-12. / 20.)).abs() < 0.02, "{half} {full}");
        // Silent while a film plays, then as at the start.
        app.insert_resource(crate::film::HoldsInput);
        assert!(step(&mut app, 3) < 1e-4);
        app.world_mut().remove_resource::<crate::film::HoldsInput>();
        let again = step(&mut app, 3);
        assert!(again > 0. && again < half * 0.2, "{again} {half}");
        assert!((step(&mut app, 90) / half - 1.).abs() < 0.02);
        let mut fade = crate::transition::Fade::clear();
        fade.leave(crate::transition::Next::Close, crate::transition::Speed::Normal, "test");
        app.insert_resource(fade);
        assert!(step(&mut app, 95) < 1e-4);
    }

    #[test]
    fn a_song_that_loads_after_its_order_was_replaced_is_dropped() {
        let (messages, wanted, source) = voice();
        let mut decoder = source.decoder();
        let song: Arc<[u8]> = (0..8 * 3200).map(|i| if i / 8 % 32 < 16 { 0x90 } else { 0x10 }).collect();
        let level = || Message::Level([[1.; 2]; CHANNELS]);
        wanted.store(2, Ordering::Relaxed);
        messages.send(Message::Play(1, song.clone())).unwrap();
        messages.send(level()).unwrap();
        assert_eq!(rms(&mut decoder, 0.2), 0.);
        messages.send(Message::Play(2, song)).unwrap();
        messages.send(level()).unwrap();
        assert!(rms(&mut decoder, 0.2) > 0.1);
        messages.send(Message::Stop).unwrap();
        rms(&mut decoder, 0.1);
        assert!(rms(&mut decoder, 0.1) < 1e-4);
    }

    #[test]
    fn the_results_have_the_replays_music_and_the_wreck_screen_has_not() {
        use crate::post_race::{Return, Stage};
        let confirm = crate::pause_menu::Confirm::Restart;
        for stage in [Stage::Stats, Stage::FinishReplay, Stage::DriftScene, Stage::Results, Stage::Scoreboard] {
            assert!(after_race(stage), "{stage:?}");
        }
        assert!(after_race(Stage::Confirm(confirm, Return::Results)));
        for stage in [Stage::Hidden, Stage::Wreck, Stage::Confirm(confirm, Return::Wreck)] {
            assert!(!after_race(stage), "{stage:?}");
        }
    }

    /// The race's own path with the installation's files: a key race's song starts at 5 mph, is
    /// silent in the pause and gives way to the replay's; the option stops it.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn a_key_race_plays_its_song_and_the_replay_the_same_one() {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"));
        let table = Arc::new(Table::load(&root).unwrap());
        let group = table.group_db(audio_mix::NORMAL, audio_mix::Camera::Chase, music::RACE_GROUP, 0.);
        println!("race group {group:.1} dB, menu group {:.1} dB", menu_db(&table));
        assert!(group > audio_mix::NOISE_FLOOR && menu_db(&table) > audio_mix::NOISE_FLOOR);
        let (mut sound, source) = race(root, table, Mode::KeyEvents, Some(8));
        let mut decoder = source.decoder();
        // A loading song holds a count: the disk's speed does not decide what the test hears.
        let idle = Arc::strong_count(&sound.wanted);
        let driving = Scene { race: Race { mph: 90., place: 2, ..default() }, ..default() };
        let mut listen = |sound: &mut RaceMusic, mode, scene: Scene| {
            let mut level = 0.;
            for _ in 0..150 {
                sound.advance(1. / 30., mode, &scene, group);
                let ordered = std::time::Instant::now();
                while Arc::strong_count(&sound.wanted) > idle {
                    assert!(ordered.elapsed().as_secs() < 120, "the song does not load");
                    std::thread::sleep(Duration::from_millis(2));
                }
                level = rms(&mut decoder, 1. / 30.);
            }
            level
        };
        assert_eq!(listen(&mut sound, Mode::KeyEvents, default()), 0., "standing");
        assert!(listen(&mut sound, Mode::KeyEvents, driving) > 0.002);
        assert_eq!(sound.playing(), Some(Track::Race(8)));
        assert!(listen(&mut sound, Mode::KeyEvents, Scene { after_race: true, ..driving }) > 0.002);
        assert_eq!(sound.playing(), Some(Track::Replay(8)));
        assert!(listen(&mut sound, Mode::Off, driving) < 1e-4);
        assert_eq!(sound.playing(), None);
    }
}
