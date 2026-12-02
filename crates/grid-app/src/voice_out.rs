//! The voices' output stage (FIDELITY_BACKLOG row 142): the speaker layout every 3D voice is
//! panned to, the reverb send and the developer recording tap.
//!
//! The original hands OpenAL a listener-space position per voice and the device pans it to
//! the speakers Windows is set to (docs/AUDIO_RESEARCH.md §40). The port opens the default
//! device's default configuration (bevy_audio → rodio `open_default_sink`), so it reads the
//! same configuration's channel count and pans the 3D voices to that layout
//! (`grid_tools::speaker_pan`); `[sound] speakers` can force stereo or another layout. HUD,
//! speech and music stay stereo (the mixer plays them from the front pair).
//!
//! Every voice adds its pre-pan signal to the reverb bus (`reverb_sound`), and with
//! GRID_AUDIO_RECORD=DIR its output frames to the recording bus written to DIR as a WAV file.
use bevy::audio::{ChannelCount, SampleRate, Source};
use grid_tools::{
    audio_bus::{Bus, Cursor},
    speaker_pan::{Layout, MAX_CHANNELS},
};
use std::{
    sync::{
        LazyLock,
        atomic::{AtomicU8, Ordering},
    },
    time::Duration,
};

pub(crate) const RATE: u32 = grid_tools::engine_audio::RATE;

pub(crate) use grid_tools::speaker_pan::Gains;
#[cfg(test)]
pub(crate) use grid_tools::speaker_pan::front;

static CHANNELS: AtomicU8 = AtomicU8::new(2);

/// The layout the 3D voices are panned to. Voices read it when they start; it is set once,
/// before the first voice, from the settings and the device.
pub(crate) fn layout() -> Layout {
    Layout::from_channels(u16::from(CHANNELS.load(Ordering::Relaxed)))
}
pub(crate) fn set_layout(layout: Layout) {
    CHANNELS.store(layout.channels() as u8, Ordering::Relaxed);
}

/// `[sound] speakers`: `auto` (the default device's layout), `stereo`, `quad`, `5.1`, `7.1`.
pub(crate) fn choose_layout(setting: &str) -> Layout {
    match setting.trim().to_ascii_lowercase().as_str() {
        "stereo" | "2" | "headphones" => Layout::Stereo,
        "quad" | "4" => Layout::Quad,
        "5.1" | "6" => Layout::Surround51,
        "7.1" | "8" => Layout::Surround71,
        _ => device_layout(),
    }
}

/// The default output device's layout, as bevy_audio opens it. Stereo without a device and
/// on the phone.
fn device_layout() -> Layout {
    #[cfg(not(target_os = "android"))]
    {
        use cpal::traits::{DeviceTrait, HostTrait};
        cpal::default_host()
            .default_output_device()
            .and_then(|d| d.default_output_config().ok())
            .map_or(Layout::Stereo, |c| Layout::from_channels(c.channels()))
    }
    #[cfg(target_os = "android")]
    Layout::Stereo
}

/// The gains of a voice at the listener's position (no direction): stereo centre, spread
/// evenly over the other layouts' speakers.
pub(crate) fn centre() -> Gains {
    layout().gains([0.; 3])
}

/// `mixer` set to mix the output layout's channels (`set` is its `set_channels`).
pub(crate) fn with_channels<M>(mut mixer: M, set: fn(&mut M, usize)) -> M {
    set(&mut mixer, layout().channels());
    mixer
}

/// The voices' summed reverb send (one channel).
pub(crate) static WET: LazyLock<Bus> = LazyLock::new(|| Bus::new(1));

/// The recording tap (developer switch GRID_AUDIO_RECORD=DIR), in the output's channels.
pub(crate) static RECORD: LazyLock<Option<Bus>> =
    LazyLock::new(|| crate::dev::var("GRID_AUDIO_RECORD").ok().map(|_| Bus::new(layout().channels())));

/// Interleaves one voice's frames in its channel count and feeds the sends.
pub(crate) struct Out {
    channels: usize,
    frame: Gains,
    next: usize,
    wet: Cursor,
    record: Cursor,
}
impl Out {
    /// A 3D voice in the output layout.
    pub(crate) fn spatial() -> Self {
        Self::with_channels(layout().channels())
    }
    /// A voice with its own channel count (stereo HUD, speech and music).
    pub(crate) fn with_channels(channels: usize) -> Self {
        let channels = channels.clamp(1, MAX_CHANNELS);
        Self { channels, frame: [0.; MAX_CHANNELS], next: channels, wet: Cursor::default(), record: Cursor::default() }
    }
    pub(crate) fn channels(&self) -> usize {
        self.channels
    }
    pub(crate) fn channel_count(&self) -> ChannelCount {
        ChannelCount::new(self.channels as u16).unwrap()
    }
    /// Whether the next sample starts a new frame.
    pub(crate) fn frame_due(&self) -> bool {
        self.next >= self.channels
    }
    /// The next interleaved sample; `frame` gives the next frame (its channel values and its
    /// reverb send) when one is due, `None` to end the voice.
    pub(crate) fn sample(&mut self, frame: impl FnOnce() -> Option<(Gains, f32)>) -> Option<f32> {
        if self.frame_due() {
            let (values, wet) = frame()?;
            self.frame = values.map(|v| if v.is_finite() { v } else { 0. });
            self.next = 0;
            if wet != 0. {
                WET.add(&mut self.wet, &[wet]);
            }
            if let Some(record) = &*RECORD {
                record.add(&mut self.record, &self.frame[..self.channels]);
            }
        }
        let value = self.frame[self.next];
        self.next += 1;
        Some(value)
    }
}

/// The Source fields every voice shares: endless, at [`RATE`].
pub(crate) fn sample_rate() -> SampleRate {
    SampleRate::new(RATE).unwrap()
}

/// A dry stereo source that only feeds the recording tap (HUD, speech).
pub(crate) struct Tapped<S> {
    inner: S,
    out: Out,
}
impl<S: Source> Tapped<S> {
    pub(crate) fn new(inner: S) -> Self {
        let out = Out::with_channels(inner.channels().get().into());
        Self { inner, out }
    }
}
impl<S: Source> Iterator for Tapped<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let Self { inner, out } = self;
        out.sample(|| {
            let mut frame = [0.; MAX_CHANNELS];
            for value in frame.iter_mut().take(out_channels(inner)) {
                *value = inner.next()?;
            }
            Some((frame, 0.))
        })
    }
}
fn out_channels<S: Source>(s: &S) -> usize {
    usize::from(s.channels().get()).min(MAX_CHANNELS)
}
impl<S: Source> Source for Tapped<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }
    fn channels(&self) -> ChannelCount {
        self.inner.channels()
    }
    fn sample_rate(&self) -> SampleRate {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
}

/// GRID_AUDIO_RECORD=DIR: the recorder voice. It plays silence, takes the recording bus and
/// hands the frames to `drain`, which writes `DIR/drig-audio.wav` (32-bit float, the
/// output's channels at [`RATE`]).
pub(crate) mod record {
    use super::*;
    use bevy::{audio::AddAudioSource, prelude::*};
    use std::{
        io::{Seek, SeekFrom, Write},
        sync::{Arc, Mutex},
    };

    #[derive(Asset, TypePath)]
    pub(crate) struct Recorder {
        frames: Arc<Mutex<Vec<f32>>>,
    }
    pub(crate) struct Decoder {
        frames: Arc<Mutex<Vec<f32>>>,
        pending: Vec<f32>,
        next: usize,
        channels: usize,
    }
    impl Iterator for Decoder {
        type Item = f32;
        fn next(&mut self) -> Option<f32> {
            if self.next == 0
                && let Some(bus) = &*RECORD
            {
                let mut frame = [0.; MAX_CHANNELS];
                bus.take(&mut frame[..self.channels]);
                self.pending.extend_from_slice(&frame[..self.channels]);
                if self.pending.len() >= 4096
                    && let Ok(mut frames) = self.frames.try_lock()
                {
                    frames.append(&mut self.pending);
                }
            }
            self.next = (self.next + 1) % self.channels;
            Some(0.)
        }
    }
    impl Source for Decoder {
        fn current_span_len(&self) -> Option<usize> {
            None
        }
        fn channels(&self) -> ChannelCount {
            ChannelCount::new(self.channels as u16).unwrap()
        }
        fn sample_rate(&self) -> SampleRate {
            sample_rate()
        }
        fn total_duration(&self) -> Option<Duration> {
            None
        }
    }
    impl Decodable for Recorder {
        type Decoder = Decoder;
        fn decoder(&self) -> Decoder {
            let channels = RECORD.as_ref().map_or(2, Bus::channels);
            Decoder { frames: self.frames.clone(), pending: Vec::new(), next: 0, channels }
        }
    }

    /// Lines for `DIR/drig-audio-geometry.tsv`, each stamped with the recording frame its
    /// sound reaches the recording at (the bus position plus the bus latency).
    static NOTES: Mutex<Vec<String>> = Mutex::new(Vec::new());

    /// Whether the recorder runs (callers skip building notes otherwise).
    pub(crate) fn active() -> bool {
        RECORD.is_some()
    }
    /// One geometry row: `kind` and its values (see docs/AUDIO_RESEARCH.md §41).
    pub(crate) fn note(kind: &str, values: &[f32]) {
        let Some(bus) = &*RECORD else { return };
        let frame = bus.position() + grid_tools::audio_bus::LATENCY;
        let mut line = format!("{frame}\t{kind}");
        for v in values {
            line.push_str(&format!("\t{v:.3}"));
        }
        if let Ok(mut notes) = NOTES.lock() {
            notes.push(line);
        }
    }

    #[derive(Resource)]
    struct Recording {
        frames: Arc<Mutex<Vec<f32>>>,
        file: std::fs::File,
        path: std::path::PathBuf,
        notes: Option<std::fs::File>,
        channels: u16,
        samples: u64,
    }

    /// Installs the recorder when GRID_AUDIO_RECORD names a directory.
    pub(crate) fn install(app: &mut App) {
        let Ok(dir) = crate::dev::var("GRID_AUDIO_RECORD") else { return };
        let Some(bus) = &*RECORD else { return };
        let path = std::path::Path::new(&dir).join("drig-audio.wav");
        let file = match std::fs::create_dir_all(&dir).and_then(|_| std::fs::File::create(&path)) {
            Ok(file) => file,
            Err(e) => {
                eprintln!("audio_record version=1 event=failed path={} error={e}", path.display());
                return;
            }
        };
        let frames = Arc::new(Mutex::new(Vec::new()));
        let channels = bus.channels() as u16;
        let mut notes = std::fs::File::create(std::path::Path::new(&dir).join("drig-audio-geometry.tsv")).ok();
        if let Some(notes) = &mut notes {
            let _ = writeln!(notes, "# frame\tkind\tvalues... (rate {RATE}, channels {channels}, layout {})", layout().name());
        }
        let mut recording = Recording { frames: frames.clone(), file, path, notes, channels, samples: 0 };
        recording.header();
        app.add_audio_source::<Recorder>()
            .insert_resource(recording)
            .add_systems(Startup, move |mut commands: Commands, mut assets: ResMut<Assets<Recorder>>| {
                commands.spawn((AudioPlayer(assets.add(Recorder { frames: frames.clone() })), PlaybackSettings::ONCE));
            })
            .add_systems(Last, drain);
        println!("audio_record version=1 event=started channels={channels} rate={RATE}");
    }

    impl Recording {
        /// The RIFF header for `samples` (rewritten as the file grows).
        fn header(&mut self) {
            let data = (self.samples * 4) as u32;
            let block = self.channels * 4;
            let mut h = Vec::with_capacity(44);
            h.extend_from_slice(b"RIFF");
            h.extend_from_slice(&(36 + data).to_le_bytes());
            h.extend_from_slice(b"WAVEfmt ");
            h.extend_from_slice(&16u32.to_le_bytes());
            h.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
            h.extend_from_slice(&self.channels.to_le_bytes());
            h.extend_from_slice(&RATE.to_le_bytes());
            h.extend_from_slice(&(RATE * u32::from(block)).to_le_bytes());
            h.extend_from_slice(&block.to_le_bytes());
            h.extend_from_slice(&32u16.to_le_bytes());
            h.extend_from_slice(b"data");
            h.extend_from_slice(&data.to_le_bytes());
            let end = 44 + self.samples * 4;
            let _ = self.file.seek(SeekFrom::Start(0)).and_then(|_| self.file.write_all(&h));
            let _ = self.file.seek(SeekFrom::Start(end));
        }
    }

    fn drain(mut recording: ResMut<Recording>, mut exit: MessageReader<AppExit>) {
        let taken = recording.frames.lock().map(|mut f| std::mem::take(&mut *f)).unwrap_or_default();
        if !taken.is_empty() {
            let bytes: Vec<u8> = taken.iter().flat_map(|v| v.to_le_bytes()).collect();
            if recording.file.write_all(&bytes).is_ok() {
                recording.samples += taken.len() as u64;
            }
            recording.header();
        }
        let lines = NOTES.lock().map(|mut n| std::mem::take(&mut *n)).unwrap_or_default();
        if let Some(notes) = &mut recording.notes {
            for line in lines {
                let _ = writeln!(notes, "{line}");
            }
        }
        if exit.read().next().is_some() {
            let seconds = recording.samples as f64 / f64::from(recording.channels) / f64::from(RATE);
            println!(
                "audio_record version=1 event=written path={} channels={} seconds={seconds:.2}",
                recording.path.display(),
                recording.channels
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_interleaves_its_frames_in_its_channels() {
        let mut out = Out::with_channels(3);
        let mut k = 0.;
        let mut frame = || {
            k += 1.;
            Some(([k, 10. * k, 100. * k, 7., 7., 7., 7., 7.], 0.))
        };
        let got: Vec<f32> = (0..6).map(|_| out.sample(&mut frame).unwrap()).collect();
        assert_eq!(got, [1., 10., 100., 2., 20., 200.]);
        let mut end = Out::with_channels(2);
        assert_eq!(end.sample(|| None), None);
    }

    #[test]
    fn settings_pick_the_layout() {
        assert_eq!(choose_layout("stereo"), Layout::Stereo);
        assert_eq!(choose_layout(" 5.1 "), Layout::Surround51);
        assert_eq!(choose_layout("7.1"), Layout::Surround71);
        assert_eq!(front([0.5, 0.25])[..3], [0.5, 0.25, 0.]);
    }
}
