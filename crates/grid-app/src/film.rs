//! The original's films (`video/*.bik`, docs/FILMS.md), played over the whole window of any
//! front-end screen: [`install`] once per app, then [`queue`]; [`playing`] until it is over.
//!
//! - A thread decodes (`grid_formats::bink`) into finished RGBA pictures a little ahead. The sound has
//!   a thread and a voice of its own, so it goes on while a frame takes long; the pictures follow it
//!   (without an audio device, the clock).
//! - While a film plays, the screen under it gets no input: [`hold_input`] takes the presses, for
//!   which a skippable film ends. The film leaves only once the key is up, so the same press does
//!   not choose something on the page.
//! - A missing or damaged file is a line in the log, never an error for the player.
use bevy::{
    asset::RenderAssetUsages,
    audio::{AddAudioSource, ChannelCount, SampleRate, Source},
    input::{InputSystems, keyboard::KeyboardInput, mouse::MouseWheel, touch::Touches},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    ui::FocusPolicy,
};
use grid_formats::bink::{Audio, Film as File, Packet, Plane};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{Receiver, Sender, SyncSender, TryRecvError, TrySendError, channel, sync_channel},
    },
    time::Duration,
};

const RATE: u32 = crate::voice_out::RATE;
/// Pictures decoded ahead.
const AHEAD: usize = 8;
/// The sound leads the pictures by at most this much before the clock jumps to it, seconds.
const DRIFT: f64 = 0.06;
/// Sound decoded ahead, in pictures: about three seconds.
const SOUND_AHEAD: usize = 90;
/// Sound that stands still this long no longer holds the pictures, seconds (AUTHORED).
const STALL: f64 = 0.5;
/// Fade out of a film, seconds (AUTHORED).
const FADE: f32 = 0.25;
/// A key that stays down holds a skipped film no longer than this, seconds (AUTHORED).
const RELEASE_MAX: f32 = 1.5;

/// A film and how the original plays it (states.bin `StateVideo*`) [D].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Film {
    pub(crate) file: &'static str,
    pub(crate) skippable: bool,
    pub(crate) volume: f32,
}

/// `intro_video`: at the start of the game.
#[cfg(not(target_os = "android"))]
pub(crate) const OPENING: Film = Film { file: "intro.bik", skippable: true, volume: 1. };
/// `first_race_intro`: before the first race of a career.
#[cfg(not(target_os = "android"))]
pub(crate) const FIRST_RACE: Film = Film { file: "GRID_career_intro_01.bik", skippable: false, volume: 1. };
/// `credits`: after the career's final.
pub(crate) const CREDITS: Film = Film { file: "credits.bik", skippable: true, volume: 0.75 };

/// The film that explains a discipline (`discipline.name_string_id`; 0x5801E0) [V].
pub(crate) fn discipline(name: &str) -> Option<Film> {
    let file = match name {
        "Stock_Car" => "stockcar_e.bik",
        "Drift_Battle" => "driftbattle_e.bik",
        "Drift_GP" | "Downhill_Drift" => "driftgp_e.bik",
        "Free_Drift" => "driftfree_e.bik",
        "Midnight_Touge" => "nighttouge_e.bik",
        "Pro_Touge" => "protouge_e.bik",
        _ => return None,
    };
    Some(Film { file, skippable: true, volume: 0.75 })
}

/// What the decoding thread sends; pictures are RGBA.
enum Shot {
    Open { size: UVec2, rate: f64 },
    Picture(usize, Vec<u8>),
    End(usize),
    Failed(String),
}

/// Between the player, its thread and its voice.
#[derive(Default)]
struct Link {
    /// The first picture is up: the sound may start.
    go: AtomicBool,
    stop: AtomicBool,
    /// Sound frames played.
    played: AtomicU64,
    /// The voice has played everything.
    silent: AtomicBool,
}

#[derive(Resource)]
struct Cinema {
    dir: PathBuf,
    /// The Effects slider, linear.
    gain: f32,
    sound: bool,
}

/// Plays from the next frame on.
#[derive(Resource)]
pub(crate) struct Queued(pub(crate) Film);

#[derive(Resource)]
struct Show {
    film: Film,
    shots: Mutex<Receiver<Shot>>,
    spare: Sender<Vec<u8>>,
    link: Arc<Link>,
    next: Option<(usize, Vec<u8>)>,
    size: Vec2,
    rate: f64,
    clock: f64,
    /// Sound frames played at the last change, and the seconds since.
    heard: (u64, f64),
    end: Option<f64>,
    root: Entity,
    camera: Entity,
    picture: Entity,
    image: Handle<Image>,
    /// Seconds since the film was skipped or over.
    leaving: Option<f32>,
}

impl Drop for Show {
    fn drop(&mut self) {
        self.link.stop.store(true, Ordering::Relaxed);
    }
}

pub(crate) fn install(app: &mut App, root: &Path, effects: u8) {
    let sound = !crate::frame_pacing::audio_off() && app.is_plugin_added::<bevy::audio::AudioPlugin>();
    if sound {
        app.add_audio_source::<FilmSound>();
    }
    let gain = 10f32.powf(grid_tools::audio_mix::slider_db(f32::from(effects) / 100.) / 20.);
    app.insert_resource(Cinema { dir: root.join("video"), gain: if effects == 0 { 0. } else { gain }, sound })
        .add_systems(PreUpdate, hold_input.after(InputSystems).before(crate::input::sample).run_if(resource_exists::<Show>))
        .add_systems(First, open.run_if(resource_exists::<Queued>))
        .add_systems(Update, show.run_if(resource_exists::<Show>));
}

/// Plays `film` from the next frame on.
pub(crate) fn queue(app: &mut App, film: Film) {
    app.insert_resource(Queued(film));
}

pub(crate) fn playing(app: &App) -> bool {
    app.world().contains_resource::<Queued>() || app.world().contains_resource::<Show>()
}

/// Whether films play in this run: not in scripted ones, which wait for a page
/// (`GRID_FILMS=on|off` decides for those).
pub(crate) fn wanted() -> bool {
    let scripted = || {
        let set = |name: &str| name.starts_with("GRID_") && name != "GRID_GAME_ROOT" && crate::dev::var_os(name).is_some();
        !crate::settings::diagnostics().window_shots.is_empty()
            || std::env::vars_os().any(|(name, _)| name.to_str().is_some_and(set))
    };
    match crate::dev::var("GRID_FILMS").as_deref() {
        Ok("on") => true,
        Ok("off") => false,
        _ => !scripted(),
    }
}

/// The film of the game's start; `[game] opening_film = off` leaves it out.
#[cfg(not(target_os = "android"))]
pub(crate) fn opening(profile: &crate::settings::Settings) -> Option<Film> {
    (profile.opening_film != Some(false) && wanted()).then_some(OPENING)
}

/// A film is up and takes the player's input.
#[derive(Resource)]
pub(crate) struct HoldsInput;

/// Run condition: no film is up, and none was ordered this frame. What a page says as it opens
/// waits for the end of the film over it.
pub(crate) fn none(queued: Option<Res<Queued>>, up: Option<Res<HoldsInput>>) -> bool {
    queued.is_none() && up.is_none()
}

fn open(
    mut commands: Commands,
    queued: Res<Queued>,
    cinema: Res<Cinema>,
    mut images: ResMut<Assets<Image>>,
    voices: Option<ResMut<Assets<FilmSound>>>,
) {
    let film = queued.0;
    commands.remove_resource::<Queued>();
    let link = Arc::new(Link::default());
    let (shots_in, shots) = sync_channel(AHEAD);
    let (spare, spare_out) = channel();
    let path = cinema.dir.join(film.file);
    let sound_path = path.clone();
    let thread = {
        let link = link.clone();
        std::thread::Builder::new().name("film".into()).spawn(move || {
            if let Err(error) = decode(&path, &shots_in, &spare_out, &link) {
                let _ = shots_in.send(Shot::Failed(error));
            }
        })
    };
    if let Err(error) = thread {
        warn!("film {}: {error}", film.file);
        return;
    }
    if let (true, Some(mut voices)) = (cinema.sound, voices) {
        let (sound_in, sound) = sync_channel(SOUND_AHEAD);
        let (link_in, file) = (link.clone(), film.file);
        // Without its thread the channel closes, and the film plays silently.
        let thread = std::thread::Builder::new().name("film sound".into()).spawn(move || {
            if let Err(error) = decode_sound(&sound_path, &sound_in, &link_in) {
                warn!("film {file}, sound: {error}");
            }
        });
        if let Err(error) = thread {
            warn!("film {file}, sound: {error}");
        }
        let source = FilmSound { link: link.clone(), sound: Mutex::new(Some(sound)), gain: film.volume * cinema.gain };
        commands.spawn((AudioPlayer(voices.add(source)), PlaybackSettings::DESPAWN));
    } else {
        link.silent.store(true, Ordering::Relaxed);
    }
    // A camera of its own: the screen's may draw smaller, or into a picture.
    let camera = commands
        .spawn((Camera2d, Camera { order: 1000, clear_color: ClearColorConfig::Custom(Color::BLACK), ..default() }, Msaa::Off))
        .id();
    let image = images.add(blank(UVec2::ONE));
    let picture = commands.spawn((Node::default(), ImageNode::new(image.clone()), Visibility::Hidden)).id();
    let root = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.),
                height: percent(100.),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::BLACK),
            GlobalZIndex(i32::MAX),
            crate::text_layers::TextLayer::Over,
            UiTargetCamera(camera),
            Interaction::None,
            FocusPolicy::Block,
        ))
        .add_child(picture)
        .id();
    commands.insert_resource(HoldsInput);
    commands.insert_resource(Show {
        film,
        shots: Mutex::new(shots),
        spare,
        link,
        next: None,
        size: Vec2::ONE,
        rate: 30.,
        clock: 0.,
        heard: (0, 0.),
        end: None,
        root,
        camera,
        picture,
        image,
        leaving: None,
    });
}

fn blank(size: UVec2) -> Image {
    let bytes = vec![0; 4 * (size.x * size.y) as usize];
    let size = Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 };
    Image::new(size, TextureDimension::D2, bytes, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default())
}

impl Show {
    /// The clock after a frame of `dt`, held to the sound while it plays.
    fn tick(&mut self, dt: f64) {
        if !self.link.go.load(Ordering::Relaxed) {
            return;
        }
        let played = self.link.played.load(Ordering::Relaxed);
        self.heard = if played == self.heard.0 { (played, self.heard.1 + dt) } else { (played, 0.) };
        // An output device takes a moment to start: the first picture waits for it.
        if played == 0 && !self.link.silent.load(Ordering::Relaxed) && self.heard.1 <= STALL {
            return;
        }
        self.clock += dt;
        // An output device that went away must not stop the film.
        if self.heard.1 > STALL {
            return;
        }
        if played > 0 && !self.link.silent.load(Ordering::Relaxed) {
            let ahead = played as f64 / f64::from(RATE) - self.clock;
            self.clock += if ahead.abs() > DRIFT { ahead } else { 0.1 * ahead };
        }
    }

    /// The newest picture due, if a new one is.
    fn due(&mut self) -> Option<Vec<u8>> {
        let mut due = None;
        loop {
            if self.next.is_none() {
                let shot = self.shots.get_mut().map_or(Err(TryRecvError::Disconnected), |s| s.try_recv());
                match shot {
                    Ok(Shot::Open { size, rate }) => (self.size, self.rate) = (size.as_vec2(), rate),
                    Ok(Shot::Picture(n, picture)) => self.next = Some((n, picture)),
                    Ok(Shot::End(n)) => self.end = Some(n as f64 / self.rate),
                    Ok(Shot::Failed(error)) => {
                        warn!("film {}: {error}", self.film.file);
                        self.leaving = Some(FADE);
                    }
                    Err(TryRecvError::Empty) => return due,
                    Err(TryRecvError::Disconnected) => {
                        self.end.get_or_insert(self.clock);
                        return due;
                    }
                }
                continue;
            }
            // Half a millisecond for a clock that lands just before a picture.
            if self.next.as_ref().is_some_and(|(n, _)| *n as f64 / self.rate > self.clock + 5e-4) {
                return due;
            }
            self.link.go.store(true, Ordering::Relaxed);
            if let Some(old) = std::mem::replace(&mut due, self.next.take().map(|(_, picture)| picture)) {
                let _ = self.spare.send(old);
            }
        }
    }
}

/// The largest picture of `size`'s shape in `window`.
fn fit(size: Vec2, window: Vec2) -> Vec2 {
    size * (window / size).min_element()
}

fn show(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut show: ResMut<Show>,
    mut images: ResMut<Assets<Image>>,
    roots: Query<&ComputedNode>,
    mut nodes: Query<(&mut Node, &mut ImageNode, &mut Visibility)>,
) {
    let show = &mut *show;
    show.tick(time.delta_secs_f64());
    let picture = if show.leaving.is_none() { show.due() } else { None };
    let Ok((mut node, mut tint, mut visibility)) = nodes.get_mut(show.picture) else { return };
    if let Some(picture) = picture
        && let Some(mut image) = images.get_mut(&show.image)
    {
        let size = show.size.as_uvec2();
        if image.size() != size {
            *image = blank(size);
            info!("film event=start file={} size={size}", show.film.file);
        }
        if let Some(old) = image.data.replace(picture) {
            let _ = show.spare.send(old);
        }
        visibility.set_if_neq(Visibility::Inherited);
    }
    if let Ok(root) = roots.get(show.root) {
        let window = root.size() * root.inverse_scale_factor();
        if window.min_element() > 0. {
            let size = fit(show.size, window);
            let (width, height) = (px(size.x), px(size.y));
            if (node.width, node.height) != (width, height) {
                (node.width, node.height) = (width, height);
            }
        }
    }
    if show.leaving.is_none() && show.end.is_some_and(|end| show.clock >= end) {
        info!("film event=end file={}", show.film.file);
        show.leaving = Some(0.);
    }
    if let Some(t) = &mut show.leaving {
        *t += time.delta_secs();
        tint.color = Color::BLACK.mix(&Color::WHITE, (1. - *t / FADE).clamp(0., 1.));
    }
    if let Some(t) = show.leaving
        && t >= FADE
    {
        show.link.stop.store(true, Ordering::Relaxed);
        commands.insert_resource(Leaving);
    }
}

/// The film's last picture is dark; it goes when no key is down.
#[derive(Resource)]
struct Leaving;

/// Keys that belong to the system, not to the film.
fn skips(key: &KeyCode) -> bool {
    use KeyCode::*;
    !matches!(
        key,
        AltLeft | AltRight | ControlLeft | ControlRight | ShiftLeft | ShiftRight | SuperLeft | SuperRight | Tab
            | PrintScreen | CapsLock | NumLock | ScrollLock | AudioVolumeUp | AudioVolumeDown | AudioVolumeMute
            | F1 | F2 | F3 | F4 | F5 | F6 | F7 | F8 | F9 | F10 | F11 | F12
    )
}

#[allow(clippy::too_many_arguments)]
fn hold_input(
    mut commands: Commands,
    mut show: ResMut<Show>,
    leaving: Option<Res<Leaving>>,
    keys: Option<ResMut<ButtonInput<KeyCode>>>,
    mouse: Option<ResMut<ButtonInput<MouseButton>>>,
    touches: Option<ResMut<Touches>>,
    mut pads: Query<&mut Gamepad>,
    typed: Option<ResMut<Messages<KeyboardInput>>>,
    wheel: Option<ResMut<Messages<MouseWheel>>>,
) {
    let (mut pressed, mut down) = (false, false);
    if let Some(mut keys) = keys {
        pressed |= keys.get_just_pressed().any(skips);
        down |= keys.get_pressed().any(skips);
        keys.clear();
    }
    if let Some(mut mouse) = mouse {
        pressed |= mouse.just_pressed(MouseButton::Left);
        down |= mouse.pressed(MouseButton::Left);
        mouse.clear();
    }
    if let Some(mut touches) = touches {
        pressed |= touches.any_just_pressed();
        down |= touches.iter().next().is_some();
        touches.clear();
    }
    for mut pad in &mut pads {
        let digital = pad.bypass_change_detection().digital_mut();
        pressed |= digital.get_just_pressed().next().is_some();
        down |= digital.get_pressed().next().is_some();
        digital.clear();
    }
    if let Some(mut typed) = typed {
        typed.clear();
    }
    if let Some(mut wheel) = wheel {
        wheel.clear();
    }
    if pressed && show.film.skippable && show.leaving.is_none() {
        info!("film event=skip file={} at={:.1}", show.film.file, show.clock);
        show.leaving = Some(0.);
    }
    if leaving.is_some() && (!down || show.leaving.is_some_and(|t| t > RELEASE_MAX)) {
        commands.entity(show.root).despawn();
        commands.entity(show.camera).despawn();
        commands.remove_resource::<Leaving>();
        commands.remove_resource::<HoldsInput>();
        commands.remove_resource::<Show>();
    }
}

type Reader = std::io::BufReader<std::fs::File>;

fn film_file(path: &Path) -> Result<File<Reader>, String> {
    let file = grid_formats::game_fs::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    File::open(std::io::BufReader::with_capacity(1 << 18, file)).map_err(|e| e.to_string())
}

/// The picture thread: until the end or until nobody listens.
fn decode(path: &Path, shots: &SyncSender<Shot>, spare: &Receiver<Vec<u8>>, link: &Link) -> Result<(), String> {
    let text = |e: grid_formats::bink::Error| e.to_string();
    let mut film = film_file(path)?;
    let (width, height) = (film.width, film.height);
    let rate = f64::from(film.rate.0) / f64::from(film.rate.1);
    if shots.send(Shot::Open { size: UVec2::new(width as u32, height as u32), rate }).is_err() {
        return Ok(());
    }
    let (mut video, mut packet) = (film.video(), Packet::default());
    for n in 0..film.frames() {
        if link.stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        film.read(n, &mut packet).map_err(text)?;
        let planes = video.decode(packet.picture()).map_err(text)?;
        let mut picture = spare.try_recv().unwrap_or_default();
        picture.resize(4 * width * height, 255);
        colours(planes, width, &mut picture);
        if shots.send(Shot::Picture(n, picture)).is_err() {
            return Ok(());
        }
    }
    let _ = shots.send(Shot::End(film.frames()));
    Ok(())
}

/// The sound thread: stereo samples, one piece for each picture's packet.
fn decode_sound(path: &Path, sound: &SyncSender<Vec<f32>>, link: &Link) -> Result<(), String> {
    let text = |e: grid_formats::bink::Error| e.to_string();
    let mut film = film_file(path)?;
    // Track 0 is English; the others hold the other languages (0x4E8A15) [D].
    let Some(track) = film.tracks.first().filter(|t| t.rate == RATE).cloned() else { return Ok(()) };
    let mut audio = Audio::new(&track).map_err(text)?;
    let mut packet = Packet::default();
    for n in 0..film.frames() {
        film.read(n, &mut packet).map_err(text)?;
        let Some(data) = packet.sound(0) else { continue };
        let mut samples = Vec::new();
        audio.decode(data, &mut samples).map_err(text)?;
        if track.channels == 1 {
            samples = samples.iter().flat_map(|&s| [s, s]).collect();
        }
        // Not a plain `send`: a voice that no device ever plays must not hold the thread.
        loop {
            match sound.try_send(samples) {
                Ok(()) => break,
                Err(TrySendError::Full(back)) => samples = back,
                Err(TrySendError::Disconnected(_)) => return Ok(()),
            }
            if link.stop.load(Ordering::Relaxed) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    Ok(())
}

/// One line of a small plane, stretched to the picture's height: values times 4.
fn stretch(plane: &Plane, y: usize, out: &mut [i32]) {
    let last = plane.data.len() / plane.stride - 1;
    let near = (y / 2).min(last);
    let far = if y % 2 == 1 { (near + 1).min(last) } else { near.saturating_sub(1) };
    let line = |y: usize| &plane.data[y * plane.stride..][..plane.stride];
    for ((o, &a), &b) in out.iter_mut().zip(line(near)).zip(line(far)) {
        *o = 3 * i32::from(a) + i32::from(b);
    }
}

/// Planes to RGBA: video levels, the matrix of standard television (as RAD's own shaders use).
fn colours(planes: &[Plane; 3], width: usize, out: &mut [u8]) {
    const ONE: f32 = (1 << 16) as f32;
    // The small planes come times 16 (4 down, 4 across).
    const Y: i32 = (1.164_123 * ONE) as i32;
    const RV: i32 = (1.595_794 * ONE / 16.) as i32;
    const GV: i32 = (0.813_476 * ONE / 16.) as i32;
    const GU: i32 = (0.391_448 * ONE / 16.) as i32;
    const BU: i32 = (2.017_822 * ONE / 16.) as i32;
    let small = planes[1].stride;
    let (mut u, mut v) = (vec![0; small], vec![0; small]);
    for (y, out) in out.chunks_exact_mut(4 * width).enumerate() {
        stretch(&planes[1], y, &mut u);
        stretch(&planes[2], y, &mut v);
        let light = &planes[0].data[y * planes[0].stride..][..width];
        for (x, (out, &l)) in out.as_chunks_mut::<4>().0.iter_mut().zip(light).enumerate() {
            let near = x / 2;
            let far = if x % 2 == 1 { (near + 1).min(small - 1) } else { near.saturating_sub(1) };
            let [u, v] = [&u, &v].map(|c| 3 * c[near] + c[far] - 128 * 16);
            let l = (i32::from(l) - 16) * Y + (1 << 15);
            let byte = |c: i32| (c >> 16).clamp(0, 255) as u8;
            *out = [byte(l + v * RV), byte(l - v * GV - u * GU), byte(l + u * BU), 255];
        }
    }
}

#[derive(Asset, TypePath)]
struct FilmSound {
    link: Arc<Link>,
    sound: Mutex<Option<Receiver<Vec<f32>>>>,
    gain: f32,
}

struct Voice {
    link: Arc<Link>,
    sound: Option<Receiver<Vec<f32>>>,
    gain: f32,
    chunk: Vec<f32>,
    at: usize,
    /// The frame's second sample.
    right: Option<f32>,
}

impl Voice {
    /// The next pair of samples; `None` when there is none now.
    fn pair(&mut self) -> Option<[f32; 2]> {
        while self.at + 1 >= self.chunk.len() {
            match self.sound.as_ref().map_or(Err(TryRecvError::Disconnected), Receiver::try_recv) {
                Ok(chunk) => (self.chunk, self.at) = (chunk, 0),
                Err(error) => {
                    if error == TryRecvError::Disconnected {
                        self.link.silent.store(true, Ordering::Relaxed);
                    }
                    return None;
                }
            }
        }
        let pair = [self.chunk[self.at], self.chunk[self.at + 1]].map(|s| s * self.gain);
        self.at += 2;
        self.link.played.fetch_add(1, Ordering::Relaxed);
        Some(pair)
    }
}

impl Iterator for Voice {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if let Some(right) = self.right.take() {
            return Some(right);
        }
        if self.link.stop.load(Ordering::Relaxed) || self.link.silent.load(Ordering::Relaxed) {
            return None;
        }
        let pair = if self.link.go.load(Ordering::Relaxed) { self.pair() } else { None };
        let [left, right] = pair.unwrap_or_default();
        self.right = Some(right);
        Some(left)
    }
}
impl Source for Voice {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::new(2).unwrap()
    }
    fn sample_rate(&self) -> SampleRate {
        crate::voice_out::sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
impl Decodable for FilmSound {
    type Decoder = crate::voice_out::Tapped<Voice>;
    fn decoder(&self) -> Self::Decoder {
        crate::voice_out::Tapped::new(Voice {
            link: self.link.clone(),
            sound: self.sound.lock().ok().and_then(|mut s| s.take()),
            gain: self.gain,
            chunk: Vec::new(),
            at: 0,
            right: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn planes(y: u8, u: u8, v: u8) -> [Plane; 3] {
        [Plane { data: vec![y; 256], stride: 16 }, Plane { data: vec![u; 64], stride: 8 }, Plane { data: vec![v; 64], stride: 8 }]
    }

    #[test]
    fn video_levels_become_full_colours() {
        for (yuv, rgb) in [
            ([16, 128, 128], [0, 0, 0]),
            ([235, 128, 128], [255, 255, 255]),
            ([81, 90, 240], [255, 0, 0]),
            ([145, 54, 34], [0, 255, 0]),
            ([41, 240, 110], [0, 0, 255]),
        ] {
            let mut out = vec![0; 4 * 16 * 16];
            colours(&planes(yuv[0], yuv[1], yuv[2]), 16, &mut out);
            for pixel in out.as_chunks::<4>().0 {
                assert!((0..3).all(|i| pixel[i].abs_diff(rgb[i]) <= 2) && pixel[3] == 255, "{yuv:?} {pixel:?}");
            }
        }
    }

    #[test]
    fn a_film_keeps_its_shape_in_the_window() {
        let film = Vec2::new(1280., 720.);
        assert_eq!(fit(film, Vec2::new(1920., 1080.)), Vec2::new(1920., 1080.));
        assert_eq!(fit(film, Vec2::new(1280., 800.)), film);
        assert_eq!(fit(film, Vec2::new(3440., 1440.)), Vec2::new(2560., 1440.));
    }

    fn app(film: Film) -> (App, SyncSender<Shot>, Arc<Link>) {
        let mut app = App::new();
        // No InputPlugin: it would clear the presses the tests make.
        app.add_plugins((MinimalPlugins, AssetPlugin::default())).init_asset::<Image>().init_resource::<ButtonInput<KeyCode>>();
        install(&mut app, Path::new("no such folder"), 100);
        let (send, shots) = sync_channel(64);
        let (spare, _) = channel();
        let link = Arc::new(Link::default());
        let image = app.world_mut().resource_mut::<Assets<Image>>().add(blank(UVec2::ONE));
        let world = app.world_mut();
        let [root, camera] = [world.spawn_empty().id(), world.spawn_empty().id()];
        let picture = world.spawn((Node::default(), ImageNode::new(image.clone()), Visibility::Hidden)).id();
        world.insert_resource(HoldsInput);
        world.insert_resource(Show {
            film, shots: Mutex::new(shots), spare, link: link.clone(), next: None, size: Vec2::ONE, rate: 30., clock: 0.,
            heard: (0, 0.), end: None, root, camera, picture, image, leaving: None,
        });
        (app, send, link)
    }

    #[test]
    fn pictures_follow_the_sound_and_the_film_ends() {
        let (mut app, send, link) = app(FIRST_RACE);
        send.send(Shot::Open { size: UVec2::new(2, 1), rate: 10. }).unwrap();
        for n in 0..4 {
            send.send(Shot::Picture(n, vec![n as u8; 8])).unwrap();
        }
        send.send(Shot::End(4)).unwrap();
        let shown = |app: &App| {
            let image = &app.world().resource::<Show>().image;
            app.world().resource::<Assets<Image>>().get(image).unwrap().data.as_ref().unwrap()[0]
        };
        app.update();
        assert_eq!(shown(&app), 0);
        assert!(link.go.load(Ordering::Relaxed));
        // A slow computer: the sound is at 0.25 s, so picture 2 is due and 1 is left out.
        link.played.store(u64::from(RATE) / 4, Ordering::Relaxed);
        app.update();
        assert_eq!(shown(&app), 2);
        // No skipping here.
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Enter);
        app.update();
        assert!(app.world().resource::<Show>().leaving.is_none());
        link.played.store(u64::from(RATE), Ordering::Relaxed);
        app.update();
        assert!(app.world().resource::<Show>().leaving.is_some());
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::Enter);
        app.world_mut().resource_mut::<Show>().leaving = Some(FADE);
        app.update();
        app.update();
        assert!(!playing(&app));
        assert!(link.stop.load(Ordering::Relaxed));
    }

    #[test]
    fn a_page_waits_for_the_film_ordered_in_its_frame() {
        #[derive(Resource, Default)]
        struct Said(usize);
        fn open(mut commands: Commands) {
            commands.insert_resource(Queued(FIRST_RACE));
        }
        let mut app = App::new();
        app.init_resource::<Said>()
            .add_systems(Update, open.run_if(run_once))
            .add_systems(Update, (|mut said: ResMut<Said>| said.0 += 1).after(open).run_if(none));
        app.update();
        assert_eq!(app.world().resource::<Said>().0, 0);
        app.world_mut().remove_resource::<Queued>();
        app.update();
        assert_eq!(app.world().resource::<Said>().0, 1);
    }

    #[test]
    fn the_first_picture_waits_for_the_sound_but_not_for_ever() {
        let (mut app, _send, link) = app(FIRST_RACE);
        let mut show = app.world_mut().remove_resource::<Show>().unwrap();
        link.go.store(true, Ordering::Relaxed);
        show.tick(0.3);
        assert_eq!(show.clock, 0.);
        link.played.store(u64::from(RATE) / 10, Ordering::Relaxed);
        show.tick(0.1);
        assert!((show.clock - 0.1).abs() < 1e-6, "{}", show.clock);
        // No sound at all: half a second, then the pictures go on alone.
        (show.clock, show.heard) = (0., (0, 0.));
        link.played.store(0, Ordering::Relaxed);
        (0..10).for_each(|_| show.tick(0.1));
        assert!((0.3..0.7).contains(&show.clock), "{}", show.clock);
        // A film without sound never waits.
        (show.clock, show.heard) = (0., (0, 0.));
        link.silent.store(true, Ordering::Relaxed);
        show.tick(0.1);
        assert!((show.clock - 0.1).abs() < 1e-6, "{}", show.clock);
    }

    #[test]
    fn a_dead_sound_device_does_not_stop_the_film() {
        let (mut app, _send, link) = app(FIRST_RACE);
        let mut show = app.world_mut().remove_resource::<Show>().unwrap();
        link.go.store(true, Ordering::Relaxed);
        link.played.store(u64::from(RATE) / 10, Ordering::Relaxed);
        for _ in 0..20 {
            show.tick(0.1);
        }
        assert!(show.clock > 1.2, "{}", show.clock);
        // The device is back: the pictures wait for the sound again.
        link.played.store(u64::from(RATE) / 5, Ordering::Relaxed);
        show.tick(0.1);
        assert!((show.clock - 0.2).abs() < 1e-6, "{}", show.clock);
    }

    #[test]
    fn a_press_skips_the_film_and_never_reaches_the_page() {
        let (mut app, _send, _) = app(OPENING);
        let keys = |app: &mut App, f: &dyn Fn(&mut ButtonInput<KeyCode>)| f(&mut app.world_mut().resource_mut::<ButtonInput<KeyCode>>());
        app.update();
        keys(&mut app, &|k| k.press(KeyCode::AltLeft));
        app.update();
        assert!(app.world().resource::<Show>().leaving.is_none());
        keys(&mut app, &|k| k.press(KeyCode::Enter));
        app.update();
        assert!(app.world().resource::<Show>().leaving.is_some());
        assert!(!app.world().resource::<ButtonInput<KeyCode>>().just_pressed(KeyCode::Enter));
        // Held down: the film waits in the dark.
        app.world_mut().resource_mut::<Show>().leaving = Some(FADE);
        app.update();
        app.update();
        assert!(playing(&app));
        keys(&mut app, &|k| k.release(KeyCode::Enter));
        app.update();
        assert!(!playing(&app) && !app.world().contains_resource::<HoldsInput>());
    }

    #[test]
    fn a_missing_file_ends_at_once() {
        let (shots, seen) = sync_channel(4);
        let link = Link::default();
        assert!(decode(Path::new("no such film.bik"), &shots, &channel().1, &link).is_err());
        assert!(decode_sound(Path::new("no such film.bik"), &sync_channel(1).0, &link).is_err());
        drop(shots);
        assert!(seen.try_recv().is_err());
    }

    /// The sound goes on while no picture is taken, as long as the film, and stops with it.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_sound_does_not_wait_for_the_pictures() {
        let path = Path::new(&std::env::var_os("GRID_GAME_ROOT").unwrap()).join("video/stockcar_e.bik");
        let film = film_file(&path).unwrap();
        let length = film.frames() as f64 * f64::from(film.rate.1) / f64::from(film.rate.0);
        let link = Arc::new(Link::default());
        let start = || {
            let ((send, sound), link, path) = (sync_channel(SOUND_AHEAD), link.clone(), path.clone());
            (std::thread::spawn(move || decode_sound(&path, &send, &link)), sound)
        };
        let (thread, sound) = start();
        let frames = sound.iter().map(|piece| piece.len() / 2).sum::<usize>();
        thread.join().unwrap().unwrap();
        let played = frames as f64 / f64::from(RATE);
        assert!((played - length).abs() < 0.5, "{played} s of {length} s");
        // Nobody plays it: the stop ends the thread.
        let (thread, _sound) = start();
        link.stop.store(true, Ordering::Relaxed);
        thread.join().unwrap().unwrap();
    }

    #[test]
    fn the_voice_waits_for_the_first_picture_and_counts_what_it_plays() {
        let link = Arc::new(Link::default());
        let (send, sound) = sync_channel(4);
        let mut voice = Voice { link: link.clone(), sound: Some(sound), gain: 0.5, chunk: Vec::new(), at: 0, right: None };
        send.send(vec![1., -1., 0.5, 0.25]).unwrap();
        assert_eq!([voice.next(), voice.next()], [Some(0.), Some(0.)]);
        link.go.store(true, Ordering::Relaxed);
        assert_eq!([voice.next(), voice.next(), voice.next(), voice.next()], [Some(0.5), Some(-0.5), Some(0.25), Some(0.125)]);
        assert_eq!(link.played.load(Ordering::Relaxed), 2);
        // Late data is silence, the end of the data ends the voice.
        assert_eq!([voice.next(), voice.next()], [Some(0.), Some(0.)]);
        drop(send);
        assert_eq!([voice.next(), voice.next(), voice.next()], [Some(0.), Some(0.), None]);
    }
}
