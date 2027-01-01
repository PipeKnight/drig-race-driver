//! The original's music (`cmr6_audio_music_manager`, docs/MUSIC_RESEARCH.md): eight race songs
//! recorded as layers, the same songs as plain stereo for the replays, a song for the end of
//! Le Mans and three songs for the menus. Everything is read from the player's installation.
//!
//! A race song is a WIM file of eight G.711 mu-law channels at 32 kHz that play together; the
//! race moves their levels ([`Layers`], 0x4414E0). Which song plays when is [`Director`]'s part.
use crate::audio_mix;
use std::{
    path::Path,
    sync::{Arc, LazyLock},
};

/// Race Music, the group of the race's and the replay's voices (0x5D4).
pub const RACE_GROUP: usize = 10;
/// Music, the group of the menu's voice (0x5F4).
pub const MENU_GROUP: usize = 18;
/// Channels of a WIM file.
pub const CHANNELS: usize = 8;
/// Sample rate of every music file.
pub const RATE: u32 = 32_000;
/// The race songs `music01` to `music08`, numbered from 1 as the database does (`audio_index`).
pub const SONGS: u32 = 8;
/// The manager runs once per audio update; the crossfade counts updates [I: 60 a second].
pub const DELTA: f32 = 1. / 60.;
const FLOOR: f32 = audio_mix::NOISE_FLOOR;

/// `race_music_option` (0x4A9E80, 0x47B040). The finished game stores 1 and has no switch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// No music in the race, nor in the replay after it (0x420DF0).
    Off,
    /// Only the career's key races have music, each its own song (0x420E40, 0x434440).
    #[default]
    KeyEvents,
    /// A random song in every race (0x412980).
    On,
}
impl Mode {
    pub const ALL: [Self; 3] = [Self::Off, Self::KeyEvents, Self::On];
    pub fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::KeyEvents => "key_events",
            Self::On => "on",
        }
    }
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.key() == text)
    }
}

/// A file of `audio/Music`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Track {
    /// A race song in layers.
    Race(u32),
    /// The same song in the stereo version for replays.
    Replay(u32),
    /// `raceend`: the last two minutes of the 24 Hours of Le Mans.
    LeMans,
}
impl Track {
    /// 0x4127C0. The two replay files hold four songs each.
    pub fn file(self) -> String {
        match self {
            Self::Race(song) => format!("audio/Music/music0{song}.WIM"),
            Self::Replay(song) => format!("audio/Music/replay{}.WIM", (song.max(1) - 1) / 4 + 1),
            Self::LeMans => "audio/Music/raceend.WIM".into(),
        }
    }
    /// The channel pair of a stereo track (0x4127C0 +0x138, 0x4349E0); a race song has none.
    pub fn pair(self) -> Option<usize> {
        match self {
            Self::Race(_) => None,
            Self::Replay(song) => Some((song as usize & 3) * 2),
            Self::LeMans => Some(0),
        }
    }
    /// Where the channels play from: x runs from left to right (constructor 0x4208A0; 0x434860
    /// and 0x4349E0 for the stereo tracks).
    pub fn positions(self) -> [[f32; 3]; CHANNELS] {
        const LEFT: [f32; 3] = [-1., 0., -0.5];
        const RIGHT: [f32; 3] = [1., 0., -0.5];
        const AHEAD: [f32; 3] = [0., 0., -1.];
        match self {
            Self::Race(_) => [LEFT, LEFT, AHEAD, AHEAD, RIGHT, RIGHT, [-0.25, 0., -1.], [0.25, 0., -1.]],
            _ => std::array::from_fn(|c| if c % 2 == 0 { LEFT } else { RIGHT }),
        }
    }
    /// The file's bytes: whole frames of [`CHANNELS`].
    pub fn load(self, root: &Path) -> Result<Arc<[u8]>, String> {
        let path = root.join(self.file());
        let mut data = grid_formats::game_fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        data.truncate(data.len() / CHANNELS * CHANNELS);
        if data.is_empty() {
            return Err(format!("{}: empty", path.display()));
        }
        Ok(data.into())
    }
}

/// G.711 mu-law, the table at 0xE50938 (all 256 values checked against the program).
static MU_LAW: LazyLock<[f32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|byte| {
        let u = !(byte as u8);
        let magnitude = ((i32::from(u & 15) << 3) + 0x84) << ((u >> 4) & 7);
        let value = magnitude - 0x84;
        (if u & 0x80 != 0 { -value } else { value }) as f32 / 32768.
    })
});

/// What the race tells the layers in one update.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Race {
    /// The player's speed in miles per hour.
    pub mph: f32,
    /// The player's place, from 1.
    pub place: u32,
    /// The player is on the last lap: laps completed + 1 = laps of the race.
    pub last_lap: bool,
    /// A replay or a flashback runs.
    pub replay: bool,
}

/// The levels of a race song's eight channels (0x4414E0).
#[derive(Clone, Debug, PartialEq)]
pub struct Layers {
    /// The five last speeds, taken every 0.033 s, and their ages.
    speeds: [f32; 5],
    ages: [f32; 5],
    at: usize,
    place: u32,
    /// Seconds in the lead without a change (+0x5C).
    lead: f32,
    /// Seconds since the last crash was over (+0x68).
    calm: f32,
    /// 0 plays the channels 1 and 5, 1 the last lap's 0 and 4 (+0x64).
    finale: f32,
    /// Three quarters of the speed at the crash, falling (+0x16C).
    crash_mph: f32,
}
impl Default for Layers {
    fn default() -> Self {
        Self { speeds: [0.; 5], ages: [0.; 5], at: 0, place: 0, lead: 0., calm: 120., finale: 0., crash_mph: 0. }
    }
}

fn db(linear: f32) -> f32 {
    if linear > 0. { 20. * linear.log10() } else { audio_mix::SILENT }
}

impl Layers {
    /// The average of the last five speeds: the music waits for 5 mph.
    pub fn speed(&self) -> f32 {
        self.speeds.iter().sum::<f32>() * 0.2
    }
    /// One update before the song plays: only the speeds are kept.
    pub fn listen(&mut self, seconds: f32, mph: f32) {
        for age in &mut self.ages {
            *age += seconds;
        }
        if self.ages[self.at] >= 0.033 {
            self.at = (self.at + 1) % 5;
            self.speeds[self.at] = mph;
            self.ages[self.at] = 0.;
        }
    }
    /// One update of the playing song: each channel's level in dB, [-48, 0].
    pub fn tick(&mut self, seconds: f32, race: &Race) -> [f32; CHANNELS] {
        self.lead += seconds;
        self.calm += seconds;
        let mph = race.mph;
        // The hardest braking over the kept speeds, in mph per second.
        let braking = self.speeds.iter().zip(&self.ages);
        let braking = braking.map(|(s, age)| if *age > 1e-5 { (s - mph) / age } else { 0. }).fold(-1., f32::max);
        let average = self.speed();
        self.listen(seconds, mph);
        if braking > 300. {
            self.calm = 0.;
            self.lead = 0.;
            self.crash_mph = mph * 0.75;
        }
        // Quiet until the car is fast again; what it must reach falls by 6 mph a second.
        if self.calm < 0.1 {
            if mph < self.crash_mph + 30. {
                self.calm = 0.;
            }
            if self.crash_mph > 0. {
                self.crash_mph -= 0.1;
            }
        }
        if self.place != race.place {
            self.lead = 0.;
        }
        if race.replay {
            self.calm = 120.;
            self.lead = 0.;
        }
        self.place = race.place;
        if race.last_lap {
            self.lead *= 0.98;
            if self.finale < 1. {
                self.finale += 0.025;
            }
        } else if self.finale > 0. {
            self.finale -= 0.025;
        }
        let fast = ((mph - 80.) / 70.).clamp(0., 1.);
        let mut levels = [FLOOR; CHANNELS];
        for channel in [0, 4] {
            levels[channel] = db(self.finale);
        }
        for channel in [1, 5] {
            levels[channel] = db(1. - self.finale);
        }
        levels[2] = 0.;
        levels[3] = db(fast).min(-2.);
        if race.place <= 3 {
            levels[6] = (1. - fast) * -2. - race.place.saturating_sub(1) as f32 * 12.;
        }
        if race.place == 1 {
            levels[7] = (db(fast) + 4.).min(0.);
        } else {
            self.lead = 0.;
        }
        // A long lead slowly quiets the song, a crash at once.
        let duck = (self.lead - 25.).clamp(0., 36.) + (48. - self.calm * 15.).max(0.);
        let rolling = db((average * 0.02).min(1.));
        for (channel, level) in levels.iter_mut().enumerate() {
            *level -= duck
                * match channel {
                    2 => 0.0625,
                    0 | 1 | 4 | 5 => 0.25,
                    _ => 0.5,
                };
            if channel != 2 {
                *level += rolling;
            }
            *level = level.clamp(FLOOR, 0.);
        }
        levels
    }
}

/// What the race flow tells the music in one update.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scene {
    pub race: Race,
    /// The race is over and its results, replays and stages run (`StatePostRace`, 0x583B00).
    pub after_race: bool,
    /// The last two minutes of the 24 Hours of Le Mans (0x434440).
    pub le_mans_end: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    Play(Track),
    Stop,
}

/// Which music a race plays (0x4127C0, 0x420CC0, 0x420D20, 0x420D90, 0x434440).
#[derive(Clone, Debug)]
pub struct Director {
    mode: Mode,
    /// The song the career gives this race (`career::music`).
    key: Option<u32>,
    song: Option<u32>,
    /// The next race song of [`Mode::On`] is drawn anew; a restart keeps it (+0x120).
    draw: bool,
    playing: Option<Track>,
    pub layers: Layers,
    random: crate::series::Mt,
}
impl Director {
    pub fn new(mode: Mode, key: Option<u32>, seed: u32) -> Self {
        let key = key.filter(|k| (1..=SONGS).contains(k));
        Self { mode, key, song: None, draw: true, playing: None, layers: Layers::default(), random: crate::series::Mt::new(seed) }
    }
    pub fn playing(&self) -> Option<Track> {
        self.playing
    }
    fn any(&mut self) -> u32 {
        self.random.range(0, SONGS) + 1
    }
    /// The race starts again (0x454870): the same song from its beginning.
    pub fn restart(&mut self) -> Option<Order> {
        self.layers = Layers::default();
        self.draw |= matches!(self.playing, Some(Track::Replay(_)));
        self.playing.take().map(|_| Order::Stop)
    }
    fn wanted(&self, scene: &Scene) -> Option<Track> {
        if self.mode == Mode::Off {
            return None;
        }
        let race = self.mode == Mode::On || self.key.is_some();
        if scene.after_race {
            return Some(Track::Replay(self.song.unwrap_or(0)));
        }
        if scene.le_mans_end {
            return Some(Track::LeMans);
        }
        let started = matches!(self.playing, Some(Track::Race(_))) || self.layers.speed() >= 5.;
        (race && started).then(|| Track::Race(self.song.unwrap_or(0)))
    }
    /// One update: an order when the music changes, and the channels' levels.
    pub fn tick(&mut self, seconds: f32, scene: &Scene) -> (Option<Order>, [f32; CHANNELS]) {
        let kind = |track: Option<Track>| track.map(|t| std::mem::discriminant(&t));
        let wanted = self.wanted(scene);
        let mut order = None;
        if kind(wanted) != kind(self.playing) {
            self.draw |= matches!(self.playing, Some(Track::Replay(_)));
            let song = match (self.mode, self.key, wanted) {
                (Mode::KeyEvents, Some(key), _) => key,
                // A race after a replay draws again; the replay keeps the race's song.
                (Mode::On, _, Some(Track::Race(_))) if self.draw => {
                    self.draw = false;
                    self.any()
                }
                _ => self.song.unwrap_or_else(|| self.any()),
            };
            if wanted.is_some() {
                self.song = Some(song);
            }
            self.playing = wanted.map(|track| match track {
                Track::Race(_) => Track::Race(song),
                Track::Replay(_) => Track::Replay(song),
                Track::LeMans => Track::LeMans,
            });
            order = Some(self.playing.map_or(Order::Stop, Order::Play));
        }
        let levels = match self.playing {
            Some(Track::Race(_)) => self.layers.tick(seconds, &scene.race),
            Some(track) => std::array::from_fn(|c| if track.pair() == Some(c & !1) { 0. } else { FLOOR }),
            None => {
                self.layers.listen(seconds, scene.race.mph);
                [FLOOR; CHANNELS]
            }
        };
        (order, levels)
    }
}

/// A place's share of the two speakers, as the original's device spreads it: equal power, all of
/// it on one side from 45 degrees outward (measured, docs/MUSIC_RESEARCH.md §7).
fn place(position: [f32; 3]) -> [f32; 2] {
    use std::f32::consts::FRAC_PI_4;
    let angle = position[0].atan2(position[2].abs()).clamp(-FRAC_PI_4, FRAC_PI_4) + FRAC_PI_4;
    [angle.cos().max(0.), angle.sin()]
}

/// Left and right gains of a track's channels at their levels and the group's.
pub fn gains(track: Track, levels: &[f32; CHANNELS], group_db: f32) -> [[f32; 2]; CHANNELS] {
    let positions = track.positions();
    std::array::from_fn(|c| {
        let gain = audio_mix::backend_gain(levels[c], group_db, Some(0.));
        place(positions[c]).map(|side| side * gain)
    })
}

/// 32 to 48 kHz: every third output sample falls on an input sample, the others are read
/// through a windowed-sinc low-pass [I: the original leaves this to the sound card's driver].
#[derive(Clone)]
struct Upsampler {
    past: [[f32; 2]; TAPS],
    at: usize,
    phase: usize,
}
const TAPS: usize = 24;
static FILTER: LazyLock<[[f32; TAPS]; 3]> = LazyLock::new(|| {
    let mut filter = [[0.; TAPS]; 3];
    for (phase, taps) in filter.iter_mut().enumerate() {
        for (k, tap) in taps.iter_mut().enumerate() {
            // The distance to the tap's sample in input samples; tap 0 is the newest.
            let x = k as f64 - TAPS as f64 / 2. + phase as f64 / 3.;
            let sinc = |x: f64| if x == 0. { 1. } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) };
            let w = x / (TAPS as f64 / 2.);
            let window = if w.abs() < 1. { (std::f64::consts::FRAC_PI_2 * w).cos().powi(2) } else { 0. };
            *tap = (0.95 * sinc(0.95 * x) * window) as f32;
        }
        let sum: f32 = taps.iter().sum();
        taps.iter_mut().for_each(|t| *t /= sum);
    }
    filter
});
impl Default for Upsampler {
    fn default() -> Self {
        Self { past: [[0.; 2]; TAPS], at: 0, phase: 0 }
    }
}
impl Upsampler {
    fn next(&mut self, mut pull: impl FnMut() -> [f32; 2]) -> [f32; 2] {
        // Two input samples for three output samples.
        self.phase += 2;
        while self.phase >= 3 {
            self.phase -= 3;
            self.at = (self.at + 1) % TAPS;
            self.past[self.at] = pull();
        }
        let mut out = [0.; 2];
        for (k, tap) in FILTER[self.phase].iter().enumerate() {
            let sample = self.past[(self.at + TAPS - k) % TAPS];
            out[0] += sample[0] * tap;
            out[1] += sample[1] * tap;
        }
        out
    }
}

/// Seconds a level takes to reach its new value, so that no step is heard.
const SMOOTH: f32 = 0.01;

/// Plays one looped WIM track in stereo at 48 kHz.
pub struct Player {
    song: Option<Arc<[u8]>>,
    frame: usize,
    gains: [[f32; 2]; CHANNELS],
    targets: [[f32; 2]; CHANNELS],
    next: Option<Arc<[u8]>>,
    stopping: bool,
    up: Upsampler,
}
impl Default for Player {
    fn default() -> Self {
        Self {
            song: None,
            frame: 0,
            gains: [[0.; 2]; CHANNELS],
            targets: [[0.; 2]; CHANNELS],
            next: None,
            stopping: false,
            up: Upsampler::default(),
        }
    }
}
impl Player {
    /// Starts a track from its beginning, silent until [`Player::level`].
    pub fn play(&mut self, song: Arc<[u8]>) {
        self.next = Some(song);
        self.stopping = self.song.is_some();
    }
    pub fn stop(&mut self) {
        self.next = None;
        self.stopping = true;
    }
    pub fn level(&mut self, gains: [[f32; 2]; CHANNELS]) {
        self.targets = gains;
    }
    pub fn active(&self) -> bool {
        self.song.is_some() || self.next.is_some()
    }
    pub fn frame(&mut self) -> [f32; 2] {
        if self.stopping && self.gains.as_flattened().iter().all(|g| *g < 1e-4) {
            self.song = None;
            self.stopping = false;
        }
        if self.song.is_none()
            && let Some(song) = self.next.take()
        {
            (self.song, self.frame, self.gains) = (Some(song), 0, [[0.; 2]; CHANNELS]);
        }
        let Self { song, frame, gains, targets, up, stopping, .. } = self;
        up.next(|| {
            let Some(song) = song else { return [0.; 2] };
            let samples = &song[*frame * CHANNELS..][..CHANNELS];
            *frame = (*frame + 1) % (song.len() / CHANNELS);
            let step = 1. / (SMOOTH * RATE as f32);
            let mut out = [0.; 2];
            for ((sample, gain), target) in samples.iter().zip(gains.iter_mut()).zip(targets.iter()) {
                let value = MU_LAW[usize::from(*sample)];
                for ((out, gain), target) in out.iter_mut().zip(gain).zip(target) {
                    let target = if *stopping { 0. } else { *target };
                    *gain += (target - *gain).clamp(-step, step);
                    *out += value * *gain;
                }
            }
            out
        })
    }
}

/// The menu's song by the garage's level (0x420AB0): `femusic` in the first two garages,
/// `femusic1` in the third, `femusic2` in the last two.
pub fn menu_song(garage: i32) -> &'static str {
    match garage {
        3 => "femusic1",
        4 | 5 => "femusic2",
        _ => "femusic",
    }
}

/// Which music an installation holds: a phone's import copies none (docs/MUSIC_RESEARCH.md §6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Installed {
    pub menu: bool,
    pub race: bool,
}
/// The files whose presence stands for the menu's songs and the race's.
pub fn signs() -> [String; 2] {
    [format!("audio/{}.WIO", menu_song(1)), Track::Race(1).file()]
}
pub fn installed(root: &Path) -> Installed {
    let [menu, race] = signs().map(|name| grid_formats::game_fs::is_file(root.join(name)));
    Installed { menu, race }
}

/// The menu song's fade (0x44AD80): in over 2.5 s, out over 3 s, along a straight line of 24 dB.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MenuFade {
    progress: f32,
    leaving: bool,
}
impl MenuFade {
    /// The level in dB, `None` once the song has faded out.
    pub fn tick(&mut self, seconds: f32, leave: bool) -> Option<f32> {
        if leave != self.leaving {
            self.leaving = leave;
            self.progress = 0.;
        }
        self.progress = (self.progress + seconds / if leave { 3. } else { 2.5 }).min(1.);
        match (leave, self.progress >= 1.) {
            (true, true) => None,
            (true, false) => Some(-24. * self.progress),
            (false, _) => Some(-24. * (1. - self.progress)),
        }
    }
}

/// A menu song, decoded: stereo at 32 kHz.
pub struct MenuSong {
    pub pcm: Arc<[i16]>,
}
impl MenuSong {
    /// The bank's first sample (0x4412A0); the seven after it are fillers of 0.85 s.
    pub fn load(root: &Path, garage: i32) -> Result<Self, String> {
        let read = |name: &str| {
            let path = root.join(name);
            grid_formats::game_fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
        };
        let name = menu_song(garage);
        let dictionary = read("audio/CMSamples.dic")?;
        let dictionary = grid_formats::audio_dictionary::read(&dictionary).map_err(|e| e.to_string())?;
        let bank = dictionary.banks.iter().find(|b| b.name == name).ok_or(format!("{name} is not in the sound list"))?;
        let sample = bank.samples.first().ok_or(format!("{name} is empty"))?;
        let data = read(&format!("audio/{name}.{}", bank.extension))?;
        let song = data.get(sample.offset..sample.end).ok_or(format!("{name}: bad extent"))?;
        Self::decode(song).map_err(|e| format!("{name}: {e}"))
    }
    fn decode(ogg: &[u8]) -> Result<Self, String> {
        let mut reader =
            lewton::inside_ogg::OggStreamReader::new(std::io::Cursor::new(ogg)).map_err(|e| e.to_string())?;
        if reader.ident_hdr.audio_channels != 2 || reader.ident_hdr.audio_sample_rate != RATE {
            return Err("not stereo at 32 kHz".into());
        }
        let mut pcm = Vec::new();
        while let Some(packet) = reader.read_dec_packet_itl().map_err(|e| e.to_string())? {
            pcm.extend(packet);
        }
        if pcm.len() < 2 {
            return Err("empty song".into());
        }
        Ok(Self { pcm: pcm.into() })
    }
}

/// Plays a menu song in a loop at 48 kHz.
pub struct MenuPlayer {
    song: Arc<[i16]>,
    frame: usize,
    gain: f32,
    pub target: f32,
    up: Upsampler,
}
impl MenuPlayer {
    pub fn new(song: Arc<[i16]>) -> Self {
        Self { song, frame: 0, gain: 0., target: 0., up: Upsampler::default() }
    }
    /// The song from its beginning.
    pub fn rewind(&mut self) {
        self.frame = 0;
    }
    pub fn frame(&mut self) -> [f32; 2] {
        let Self { song, frame, gain, target, up } = self;
        up.next(|| {
            let at = *frame * 2;
            *frame = (*frame + 1) % (song.len() / 2);
            let step = 1. / (SMOOTH * RATE as f32);
            *gain += (*target - *gain).clamp(-step, step);
            [song[at], song[at + 1]].map(|v| f32::from(v) / 32768. * *gain)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(layers: &mut Layers, seconds: f32, race: Race) -> [f32; CHANNELS] {
        let mut levels = [0.; CHANNELS];
        for _ in 0..(seconds / DELTA).round() as usize {
            levels = layers.tick(DELTA, &race);
        }
        levels
    }
    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.05
    }

    #[test]
    fn mu_law_has_the_standard_values() {
        // G.711: 0xFF and 0x7F are zero, 0x80 and 0x00 the largest values.
        assert_eq!((MU_LAW[0xff], MU_LAW[0x7f]), (0., 0.));
        assert_eq!((MU_LAW[0x80] * 32768., MU_LAW[0x00] * 32768.), (32124., -32124.));
        assert_eq!(MU_LAW[0xf0] * 32768., 120.);
    }

    #[test]
    fn the_files_follow_the_song() {
        assert_eq!(Track::Race(5).file(), "audio/Music/music05.WIM");
        let replays: Vec<_> = (1..=8).map(|n| (Track::Replay(n).file().as_bytes()[18], Track::Replay(n).pair())).collect();
        let (one, two) = (b'1', b'2');
        assert_eq!(replays, [
            (one, Some(2)), (one, Some(4)), (one, Some(6)), (one, Some(0)),
            (two, Some(2)), (two, Some(4)), (two, Some(6)), (two, Some(0)),
        ]);
    }

    #[test]
    fn speed_place_and_the_last_lap_move_the_layers() {
        let race = Race { mph: 60., place: 2, ..Default::default() };
        let mut layers = Layers::default();
        let slow = run(&mut layers, 5., race);
        // The ordinary pair and the base play; the speed and the lead layer are silent.
        assert!(near(slow[1], 0.) && near(slow[5], 0.) && near(slow[2], 0.), "{slow:?}");
        assert_eq!([slow[0], slow[4], slow[3], slow[7]], [FLOOR; 4]);
        assert!(near(slow[6], -14.), "{slow:?}");
        let fast = run(&mut layers, 5., Race { mph: 150., ..race });
        assert!(near(fast[3], -2.) && near(fast[6], -12.), "{fast:?}");
        let fourth = run(&mut layers, 1., Race { mph: 150., place: 4, ..race });
        assert_eq!(fourth[6], FLOOR);
        let leader = run(&mut layers, 5., Race { mph: 150., place: 1, ..race });
        assert!(near(leader[7], 0.) && near(leader[6], 0.), "{leader:?}");
        // 40 updates change over to the last lap's pair.
        let last = run(&mut layers, 1., Race { mph: 150., place: 1, last_lap: true, ..race });
        assert!(near(last[0], 0.) && near(last[4], 0.) && last[1] < -30. && last[5] < -30., "{last:?}");
    }

    #[test]
    fn a_crash_quiets_the_song_until_the_car_is_fast_again() {
        let mut layers = Layers::default();
        let race = Race { mph: 100., place: 2, ..Default::default() };
        run(&mut layers, 5., race);
        let hit = run(&mut layers, 0.05, Race { mph: 20., ..race });
        assert!(near(hit[2], -3.) && hit[1] < -11.5, "{hit:?}");
        // Braking alone does nothing.
        let mut calm = Layers::default();
        run(&mut calm, 5., race);
        let mut levels = [0.; CHANNELS];
        for k in 0..60 {
            levels = calm.tick(DELTA, &Race { mph: 100. - k as f32, ..race });
        }
        assert!(near(levels[2], 0.), "{levels:?}");
        // The kept 100 mph still count as braking at 80: 90 mph are needed, falling to 80 in
        // 1.7 s. The song is back 3.2 s later.
        assert!(near(run(&mut layers, 1.5, Race { mph: 80., ..race })[2], -3.));
        let back = run(&mut layers, 3.6, Race { mph: 80., ..race });
        assert!(near(back[2], 0.) && near(back[1], 0.), "{back:?}");
    }

    #[test]
    fn a_long_lead_slowly_quiets_the_song() {
        let mut layers = Layers::default();
        let race = Race { mph: 150., place: 1, ..Default::default() };
        assert!(near(run(&mut layers, 24., race)[1], 0.));
        assert!((run(&mut layers, 60., race)[1] + 9.).abs() < 0.1);
        assert!(near(run(&mut layers, 0.1, Race { place: 2, ..race })[1], 0.));
    }

    fn drive(d: &mut Director, seconds: f32, scene: Scene) -> Vec<Order> {
        (0..(seconds / DELTA) as usize).filter_map(|_| d.tick(DELTA, &scene).0).collect()
    }
    const DRIVING: Scene =
        Scene { race: Race { mph: 60., place: 3, last_lap: false, replay: false }, after_race: false, le_mans_end: false };
    const OVER: Scene = Scene { after_race: true, ..DRIVING };

    #[test]
    fn only_key_races_have_music_by_default() {
        let mut key = Director::new(Mode::default(), Some(8), 1);
        let still = Scene { race: Race { mph: 0., ..DRIVING.race }, ..DRIVING };
        assert!(drive(&mut key, 5., still).is_empty());
        assert_eq!(drive(&mut key, 5., DRIVING), [Order::Play(Track::Race(8))]);
        // A stop on the track does not end it.
        assert!(drive(&mut key, 5., still).is_empty());
        assert_eq!(drive(&mut key, 5., OVER), [Order::Play(Track::Replay(8))]);
        let mut plain = Director::new(Mode::KeyEvents, None, 1);
        assert!(drive(&mut plain, 5., DRIVING).is_empty());
        assert!(matches!(drive(&mut plain, 5., OVER)[..], [Order::Play(Track::Replay(1..=8))]));
        let mut off = Director::new(Mode::Off, Some(8), 1);
        assert!(drive(&mut off, 5., DRIVING).is_empty() && drive(&mut off, 5., OVER).is_empty());
    }

    #[test]
    fn on_draws_a_song_and_a_restart_begins_again() {
        let mut heard = std::collections::BTreeSet::new();
        for seed in 0..64 {
            let mut d = Director::new(Mode::On, Some(8), seed);
            let [Order::Play(Track::Race(song))] = drive(&mut d, 5., DRIVING)[..] else { panic!() };
            heard.insert(song);
            assert_eq!(drive(&mut d, 1., OVER), [Order::Play(Track::Replay(song))]);
        }
        assert_eq!(heard.into_iter().collect::<Vec<_>>(), (1..=8).collect::<Vec<_>>());
        let mut d = Director::new(Mode::KeyEvents, Some(2), 1);
        assert_eq!(drive(&mut d, 2., DRIVING), [Order::Play(Track::Race(2))]);
        assert_eq!(d.restart(), Some(Order::Stop));
        assert_eq!(drive(&mut d, 2., DRIVING), [Order::Play(Track::Race(2))]);
        // The end of Le Mans has its own song at any speed.
        let end = Scene { le_mans_end: true, race: Race::default(), ..DRIVING };
        assert_eq!(drive(&mut d, 1., end), [Order::Play(Track::LeMans)]);
    }

    #[test]
    fn a_track_plays_at_its_pitch_and_level_and_loops() {
        // A 1 kHz square wave of one second on channel 2, in the middle.
        let song: Arc<[u8]> = (0..RATE as usize * CHANNELS)
            .map(|i| if i % CHANNELS == 2 { if i / CHANNELS % 32 < 16 { 0x90 } else { 0x10 } } else { 0xff })
            .collect();
        let mut player = Player::default();
        assert_eq!(player.frame(), [0.; 2]);
        player.play(song);
        player.level(gains(Track::Race(1), &[0.; CHANNELS], 0.));
        let out: Vec<[f32; 2]> = (0..48_000 * 5 / 2).map(|_| player.frame()).collect();
        let tail = &out[48_000 * 3 / 2..];
        let crossings = tail.windows(2).filter(|w| w[0][0] < 0. && w[1][0] >= 0.).count();
        assert!((999..=1001).contains(&crossings), "{crossings}");
        let level = MU_LAW[0x90].abs() * std::f32::consts::FRAC_1_SQRT_2;
        let rms = (tail.iter().map(|f| f[0] * f[0]).sum::<f32>() / tail.len() as f32).sqrt();
        assert!((rms / level - 1.).abs() < 0.05, "{rms} {level}");
        assert!(tail.iter().all(|f| f[0] == f[1]));
        player.stop();
        for _ in 0..2_000 {
            player.frame();
        }
        assert!(!player.active() && player.frame() == [0.; 2]);
    }

    /// The recorded head-to-head and replay of the original (docs/MUSIC_RESEARCH.md §7), at the
    /// PC's group level of -4.5 dB.
    #[test]
    fn the_layers_sit_where_the_original_plays_them() {
        let levels = [0., 0., 0., -2., 0., 0., -12.1, 0.];
        let db = |gain: f32| 20. * gain.max(1e-6).log10();
        let race = gains(Track::Race(8), &levels, -4.5).map(|sides| sides.map(db));
        for (channel, left, right) in [(1, -4.5, -120.), (2, -7.5, -7.5), (3, -9.5, -9.5), (5, -120., -4.5), (6, -18.3, -22.6)] {
            assert!((race[channel][0] - left).abs() < 0.6 && (race[channel][1] - right).abs() < 0.6, "{channel} {race:?}");
        }
        let replay = gains(Track::Replay(8), &[0.; CHANNELS], -4.5).map(|sides| sides.map(db));
        assert!((replay[0][0] + 4.5).abs() < 0.1 && replay[0][1] < -100. && (replay[1][1] + 4.5).abs() < 0.1, "{replay:?}");
    }

    #[test]
    fn a_folder_without_songs_has_no_music() {
        assert_eq!(installed(Path::new("no such folder")), Installed { menu: false, race: false });
    }

    #[test]
    fn the_menu_song_fades() {
        let mut fade = MenuFade::default();
        assert!(fade.tick(0.01, false).unwrap() < -23.);
        assert_eq!(fade.tick(2.5, false), Some(0.));
        assert!((fade.tick(1.5, true).unwrap() + 12.).abs() < 1e-3);
        assert_eq!(fade.tick(1.6, true), None);
        assert_eq!([1, 2, 3, 4, 5].map(menu_song), ["femusic", "femusic", "femusic1", "femusic2", "femusic2"]);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_song_of_the_installation_loads() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"));
        for track in (1..=SONGS).map(Track::Race).chain([Track::Replay(1), Track::Replay(8), Track::LeMans]) {
            let song = track.load(&root).unwrap();
            let seconds = song.len() / CHANNELS / RATE as usize;
            assert!((110..=122).contains(&seconds), "{track:?}: {seconds} s");
            let mut player = Player::default();
            player.play(song);
            player.level(gains(track, &[0.; CHANNELS], -12.));
            let peak = (0..48_000 * 40).map(|_| player.frame()[0].abs()).fold(0., f32::max);
            assert!(peak > 0.02, "{track:?}: silent");
        }
        for (garage, seconds) in [(1, 192), (3, 142), (5, 168)] {
            let song = MenuSong::load(&root, garage).unwrap();
            assert_eq!(song.pcm.len() / 2 / RATE as usize, seconds, "garage {garage}");
        }
    }
}
