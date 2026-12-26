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
//! `[sound] speakers = mono` (the Sound Setup's Speakers row, FIDELITY_BACKLOG row 398) plays
//! the stereo mix with both channels the same: the master voice folds the front pair to
//! (L + R) / 2, so a centred voice keeps its level and nothing is heard on one side only.
//!
//! Every voice adds its pre-pan signal to the reverb bus (`reverb_sound`), and with
//! GRID_AUDIO_RECORD=DIR its output frames to the recording bus written to DIR as a WAV file.
//!
//! `[sound] hrtf = on` (off by default, stereo output only) is the optional headphone mode
//! (row 142 item 5, §43): the 3D voices pan to `grid_tools::binaural`'s virtual speakers on
//! the [`BINAURAL`] bus instead of the device's channels, and one renderer voice
//! ([`binaural`]) turns that bus into the two ear signals.
//!
//! Every layout ends in the same master stage ([`master`], docs/AUDIO_RESEARCH.md §49): the
//! voices add their frames to the [`MASTER`] bus and play silence, and one master voice plays
//! the sum through a DC blocker and a look-ahead true-peak limiter (-1 dBTP), so the output
//! never passes full scale (row 177). It records what it plays.
use bevy::audio::{ChannelCount, SampleRate, Source};
pub(crate) use grid_tools::audio_mix::FilterGroup;
use grid_tools::{
    audio_bus::{Bus, Cursor},
    audio_mix::Lowpass,
    speaker_pan::{Layout, MAX_CHANNELS},
};
use std::{
    sync::{
        LazyLock,
        atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

pub(crate) const RATE: u32 = grid_tools::engine_audio::RATE;

pub(crate) use grid_tools::speaker_pan::Gains;
#[cfg(test)]
pub(crate) use grid_tools::speaker_pan::front;

static CHANNELS: AtomicU8 = AtomicU8::new(2);
/// The headphone renderer's virtual speakers still rendered (`Renderer::active`), for the
/// master voice's `audio_load` rows.
static BINAURAL_ACTIVE: AtomicU32 = AtomicU32::new(0);
static HRTF: AtomicBool = AtomicBool::new(false);
/// `[sound] speakers = mono`: the master voice folds the front pair ([`fold_mono`]).
static MONO: AtomicBool = AtomicBool::new(false);
/// The [`Speakers`] choice the race's output was set up with ([`set_output`]), as its index
/// in [`Speakers::ALL`]: the Sound Setup tells when the chosen one differs.
static APPLIED: AtomicU8 = AtomicU8::new(0);

/// `[sound] speakers`: the device's layout, mono, or a forced layout. The Sound Setup's
/// Speakers row cycles them in this order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Speakers {
    #[default]
    Auto,
    Mono,
    Stereo,
    Quad,
    Surround51,
    Surround71,
}

impl Speakers {
    pub const ALL: [Self; 6] = [Self::Auto, Self::Mono, Self::Stereo, Self::Quad, Self::Surround51, Self::Surround71];
    /// The settings value (`auto`, `mono`, `stereo`, `quad`, `5.1`, `7.1`, and the channel
    /// counts and `headphones` as aliases); `None` for anything else.
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value.trim().to_ascii_lowercase().as_str() {
            "auto" => Self::Auto,
            "mono" | "1" => Self::Mono,
            "stereo" | "headphones" | "2" => Self::Stereo,
            "quad" | "4" => Self::Quad,
            "5.1" | "6" => Self::Surround51,
            "7.1" | "8" => Self::Surround71,
            _ => return None,
        })
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Mono => "mono",
            Self::Stereo => "stereo",
            Self::Quad => "quad",
            Self::Surround51 => "5.1",
            Self::Surround71 => "7.1",
        }
    }
    /// The Speakers row's value.
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Mono => "Mono",
            Self::Stereo => "Stereo",
            Self::Quad => "Quad",
            Self::Surround51 => "5.1",
            Self::Surround71 => "7.1",
        }
    }
    /// The next choice right (`up`) or left, wrapping like the menu's combo boxes.
    pub fn step(self, up: bool) -> Self {
        let n = Self::ALL.len();
        let at = Self::ALL.iter().position(|s| *s == self).unwrap_or(0);
        Self::ALL[if up { (at + 1) % n } else { (at + n - 1) % n }]
    }
    /// The choice the race's output was set up with (Auto before the first race).
    pub fn applied() -> Self {
        Self::ALL.get(usize::from(APPLIED.load(Ordering::Relaxed))).copied().unwrap_or_default()
    }
}

/// The layout the 3D voices are panned to. Voices read it when they start; it is set once,
/// before the first voice, from the settings and the device.
pub(crate) fn layout() -> Layout {
    if HRTF.load(Ordering::Relaxed) { Layout::Binaural } else { output_layout() }
}
/// The headphone mode plays.
pub(crate) fn headphones() -> bool {
    HRTF.load(Ordering::Relaxed)
}
/// The device's layout the mix is played in: [`layout`], or stereo in the headphone mode.
pub(crate) fn output_layout() -> Layout {
    Layout::from_channels(u16::from(CHANNELS.load(Ordering::Relaxed)))
}
pub(crate) fn set_layout(layout: Layout) {
    let binaural = layout == Layout::Binaural;
    HRTF.store(binaural, Ordering::Relaxed);
    let output = if binaural { Layout::Stereo } else { layout };
    CHANNELS.store(output.channels() as u8, Ordering::Relaxed);
}

/// Sets up the race's output from the profile's `[sound] speakers` and `[sound] hrtf`
/// ([`profile_output`]; mono plays the stereo layout folded by the master voice).
pub(crate) fn set_output(speakers: Option<&str>, hrtf: Option<bool>) {
    let chosen = speakers.and_then(Speakers::parse).unwrap_or_default();
    set_layout(profile_output(speakers, hrtf));
    MONO.store(chosen == Speakers::Mono, Ordering::Relaxed);
    let at = Speakers::ALL.iter().position(|s| *s == chosen).unwrap_or(0);
    APPLIED.store(at as u8, Ordering::Relaxed);
}

/// The mono output: both front channels carry (L + R) / 2. A centred voice (equal on both)
/// keeps its level; the other channels, if any, stay.
pub(crate) fn fold_mono(frame: &mut [f32]) {
    if let [l, r, ..] = frame {
        let m = 0.5 * (*l + *r);
        (*l, *r) = (m, m);
    }
}

/// `[sound] speakers` when it is not set: `auto`, the device's layout (stereo on headphones
/// and the phone), with HRTF off (owner, 2026-12-11: "Auto, HRTF выкл.").
pub(crate) const DEFAULT_SPEAKERS: &str = "auto";

/// The layout for the profile's `[sound] speakers` and `[sound] hrtf`, unset ones at their
/// defaults ([`DEFAULT_SPEAKERS`], HRTF off).
pub(crate) fn profile_output(speakers: Option<&str>, hrtf: Option<bool>) -> Layout {
    choose_output(speakers.unwrap_or(DEFAULT_SPEAKERS), hrtf.unwrap_or(false))
}

/// The layout for `[sound] speakers` and `[sound] hrtf`: the headphone mode only on a stereo
/// output (on speakers it would place sounds wrongly), otherwise the speakers' layout.
pub(crate) fn choose_output(speakers: &str, hrtf: bool) -> Layout {
    let layout = choose_layout(speakers);
    if !hrtf {
        return layout;
    }
    if Speakers::parse(speakers) == Some(Speakers::Mono) {
        println!("audio_output version=1 hrtf=ignored reason=mono layout={}", layout.name());
        return layout;
    }
    if layout == Layout::Stereo {
        return Layout::Binaural;
    }
    println!("audio_output version=1 hrtf=ignored reason=not_stereo layout={}", layout.name());
    layout
}

/// `[sound] speakers`: `auto` (the default device's layout), `mono` (stereo, folded by the
/// master voice), `stereo`, `quad`, `5.1`, `7.1`.
pub(crate) fn choose_layout(setting: &str) -> Layout {
    match Speakers::parse(setting) {
        Some(Speakers::Mono | Speakers::Stereo) => Layout::Stereo,
        Some(Speakers::Quad) => Layout::Quad,
        Some(Speakers::Surround51) => Layout::Surround51,
        Some(Speakers::Surround71) => Layout::Surround71,
        Some(Speakers::Auto) | None => device_layout(),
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

/// `mixer` set to mix the 3D voices' layout's channels (`set` is its `set_channels`).
pub(crate) fn with_channels<M>(mut mixer: M, set: fn(&mut M, usize)) -> M {
    set(&mut mixer, layout().channels());
    mixer
}

/// The voices' summed reverb send (one channel).
pub(crate) static WET: LazyLock<Bus> = LazyLock::new(|| Bus::new(1));

/// The recording tap (developer switch GRID_AUDIO_RECORD=DIR), in the output's channels.
pub(crate) static RECORD: LazyLock<Option<Bus>> =
    LazyLock::new(|| crate::dev::var("GRID_AUDIO_RECORD").ok().map(|_| Bus::new(output_layout().channels())));

/// The master bus, in the output's channels: every voice's frames, played by [`master`].
pub(crate) static MASTER: LazyLock<Bus> = LazyLock::new(|| Bus::new(output_layout().channels()));

/// The headphone mode's virtual-speaker bus: the 3D voices' frames, rendered by [`binaural`].
pub(crate) static BINAURAL: LazyLock<Bus> = LazyLock::new(|| Bus::new(grid_tools::binaural::CHANNELS));

/// Interleaves one voice's frames in its channel count and feeds the sends.
pub(crate) struct Out {
    /// The frame's channels (the panned layout's).
    channels: usize,
    /// The samples the voice plays per frame: `channels`, or 2 (silent) when the frame goes
    /// to the [`BINAURAL`] bus instead.
    outputs: usize,
    binaural: Option<Cursor>,
    frame: Gains,
    next: usize,
    wet: Cursor,
    record: Cursor,
    master: Cursor,
    /// Whether this frame plays on the voice itself: the master voice does not run yet, or
    /// the frame does not fit the output (a mono or wider voice).
    direct: bool,
    /// The DC blocker of a 3D or bed voice ([`Dc`]); none for the stereo HUD, speech and music.
    dc: Option<Box<Dc>>,
    /// The camera filter group's low-pass on the frame ([`Out::group`]).
    filter: Option<Box<GroupFilter>>,
    /// The stall guard of a 3D voice ([`Watch`]); none for the bed and the 2D voices.
    watch: Option<Watch>,
}

/// The main thread's heartbeat (backlog row 272): [`install`] bumps it once per app update.
static BEAT: AtomicU32 = AtomicU32::new(0);
/// Frames without a heartbeat before a 3D voice fades out: 250 ms. Every voice synthesises
/// from the last parameters the main thread sent (`audio_pacing::Paced` repeats its last
/// value, the levels and `audible` flags stay as set), so a main-thread stall (a long load,
/// the career write, a minimised window that stops the updates) would loop every audible
/// voice at its last state for the stall's length. The original's voices are OpenAL sources
/// that also hold their last parameters [I]; the guard is port behaviour.
const STALE_FRAMES: u32 = RATE / 4;
/// The guard's fade either way: 50 ms.
const STALE_FADE_FRAMES: f32 = RATE as f32 / 20.;

/// One app update: the 3D voices' parameters are fresh.
fn heartbeat() {
    BEAT.fetch_add(1, Ordering::Relaxed);
}

/// A 3D voice's stall guard: full gain while the heartbeat moves, a fade to silence once it
/// stood still for [`STALE_FRAMES`], and back when it moves again. A voice that has not seen
/// the heartbeat move yet (before the first update, unit tests without the app) never fades.
struct Watch {
    beat: &'static AtomicU32,
    seen: u32,
    armed: bool,
    since: u32,
    gain: f32,
}
impl Watch {
    fn new(beat: &'static AtomicU32) -> Self {
        Self { beat, seen: beat.load(Ordering::Relaxed), armed: false, since: 0, gain: 1. }
    }
    /// The next frame's gain.
    fn gain(&mut self) -> f32 {
        let now = self.beat.load(Ordering::Relaxed);
        if now != self.seen {
            (self.seen, self.since, self.armed) = (now, 0, true);
        } else {
            self.since = self.since.saturating_add(1);
        }
        let step = 1. / STALE_FADE_FRAMES;
        self.gain = if self.armed && self.since > STALE_FRAMES {
            (self.gain - step).max(0.)
        } else {
            (self.gain + step).min(1.)
        };
        self.gain
    }
}

/// 0x43E200's filter groups' AL_LOWPASS_GAINHF (f32 bits of
/// `grid_tools::audio_mix::CameraFilter::gain_hf`), set once per frame by
/// `reverb_sound::track`; 1 (no filter) until then.
static GROUP_GAIN_HF: [AtomicU32; 2] = [AtomicU32::new(0x3F80_0000), AtomicU32::new(0x3F80_0000)];
pub(crate) fn set_group_gain_hf(group: FilterGroup, gain_hf: f32) {
    GROUP_GAIN_HF[group as usize].store(gain_hf.to_bits(), Ordering::Relaxed);
}
pub(crate) fn group_gain_hf(group: FilterGroup) -> f32 {
    f32::from_bits(GROUP_GAIN_HF[group as usize].load(Ordering::Relaxed))
}

/// A voice's camera filter: the group's Treble added to the voice's own (0 here) gives its
/// direct path's AL_LOWPASS_GAINHF (0xEBEE28 offset by the voice's filter bit, A27780;
/// docs/AUDIO_RESEARCH.md §49). The reverb send stays unfiltered [I].
struct GroupFilter {
    group: FilterGroup,
    lowpass: [Lowpass; MAX_CHANNELS],
    frames: u32,
}
impl GroupFilter {
    fn process(&mut self, frame: &mut [f32]) {
        if self.frames.is_multiple_of(64) {
            let gain_hf = group_gain_hf(self.group);
            for f in &mut self.lowpass {
                f.set(gain_hf, RATE as f32);
            }
        }
        self.frames = self.frames.wrapping_add(1);
        for (f, v) in self.lowpass.iter_mut().zip(frame.iter_mut()) {
            *v = f.process(*v);
        }
    }
}

/// A voice's per-channel DC blocker (`grid_tools::audio_mix::DcBlock`, docs/AUDIO_RESEARCH.md
/// §49; 3D and bed voices only: the original's output carries no DC, the port's voices could
/// carry a one-sided swell of a second or so) and its level monitor, on every voice.
///
/// With GRID_AUDIO_RECORD the monitor writes the voice to the geometry TSV: `voice_start ID
/// LABEL`, every half second of sound `voice ID LABEL CAR DISTANCE MAX_DISTANCE ENERGY_DB PEAK
/// DC` (ENERGY_DB the mean square summed over the voice's channels after its filters, so the
/// rows of one window add up to about the recording's energy; CAR 0 the player, -1 no car;
/// DISTANCE -1 unknown; rows only while the voice is above -100 dB, so a culled or silent voice
/// has none) and `voice_stop ID`. Without a recording, GRID_AUDIO_TRACE=1 prints the same
/// values every five seconds as `audio_voice version=2 ...` lines.
struct Dc {
    blocks: [grid_tools::audio_mix::DcBlock; MAX_CHANNELS],
    r: f32,
    block: bool,
    label: &'static str,
    id: u32,
    car: i32,
    distance: f32,
    max_distance: f32,
    started: bool,
    /// The removed part's slow mean (a 2 Hz one-pole) and its largest size in this window.
    mean: f32,
    peak: f32,
    /// The window's output energy (summed over channels) and peak.
    energy: f64,
    level: f32,
    frames: u32,
}
static VOICE_IDS: AtomicU32 = AtomicU32::new(0);
/// `Stereo<grid_app::engine_sound::Decoder>` and the like: the module names the voice.
fn short_label(label: &'static str) -> &'static str {
    if label.contains("::") { label.trim_end_matches('>').rsplit("::").nth(1).unwrap_or(label) } else { label }
}
impl Dc {
    fn new(label: &'static str, block: bool) -> Box<Self> {
        Box::new(Self {
            blocks: [grid_tools::audio_mix::DcBlock::default(); MAX_CHANNELS],
            r: grid_tools::audio_mix::DcBlock::pole(grid_tools::audio_mix::DC_BLOCK_HZ, RATE as f32),
            block,
            label: short_label(label),
            id: VOICE_IDS.fetch_add(1, Ordering::Relaxed),
            car: -1,
            distance: -1.,
            max_distance: f32::INFINITY,
            started: false,
            mean: 0.,
            peak: 0.,
            energy: 0.,
            level: 0.,
            frames: 0,
        })
    }
    /// The DC blocker, before the voice's filters.
    fn process(&mut self, frame: &mut [f32]) {
        if !self.block {
            return;
        }
        let mut removed = 0f32;
        for (block, v) in self.blocks.iter_mut().zip(frame.iter_mut()) {
            let y = block.process(*v, self.r);
            removed += *v - y;
            *v = y;
        }
        let k = std::f32::consts::TAU * 2. / RATE as f32;
        self.mean = grid_tools::audio_mix::flush(self.mean + k * (removed - self.mean));
        self.peak = self.peak.max(self.mean.abs());
    }
    /// The level monitor, on the voice's final frame.
    fn measure(&mut self, frame: &[f32]) {
        let recording = record::active();
        if !recording && !crate::engine_sound::ListenerTrace::enabled() {
            return;
        }
        if recording && !self.started {
            self.started = true;
            record::note_text("voice_start", &format!("{}\t{}", self.id, self.label));
        }
        for v in frame {
            self.energy += f64::from(*v * *v);
            self.level = self.level.max(v.abs());
        }
        self.frames += 1;
        let window = if recording { RATE / 2 } else { 5 * RATE };
        if self.frames < window {
            return;
        }
        let energy = self.energy / f64::from(self.frames);
        if energy > 1e-10 {
            let values = format!(
                "{}\t{}\t{}\t{:.1}\t{:.0}\t{:.1}\t{:.3}\t{:.3}",
                self.id,
                self.label,
                self.car,
                self.distance,
                self.max_distance.min(1e6),
                10. * energy.log10(),
                self.level,
                self.peak
            );
            if recording {
                record::note_text("voice", &values);
            } else {
                println!("audio_voice version=2 {}", values.replace('\t', " "));
            }
        }
        self.peak = 0.;
        self.energy = 0.;
        self.level = 0.;
        self.frames = 0;
    }
}
impl Drop for Dc {
    fn drop(&mut self) {
        if self.started {
            record::note_text("voice_stop", &self.id.to_string());
        }
    }
}

impl Out {
    /// A 3D voice in the panned layout; `label` names it in the GRID_AUDIO_TRACE DC report.
    pub(crate) fn spatial(label: &'static str) -> Self {
        let layout = layout();
        let mut out = Self::with_channels(layout.channels());
        out.dc = Some(Dc::new(label, true));
        out.watch = Some(Watch::new(&BEAT));
        if layout == Layout::Binaural {
            out.outputs = output_layout().channels();
            out.next = out.outputs;
            out.binaural = Some(Cursor::default());
        }
        out
    }
    /// The voice in a camera filter group (0x43E200): its frames take the group's low-pass.
    pub(crate) fn group(mut self, group: FilterGroup) -> Self {
        self.filter = Some(Box::new(GroupFilter { group, lowpass: [Lowpass::default(); MAX_CHANNELS], frames: 0 }));
        self
    }
    /// A voice played in the device's layout, not panned to the headphone mode's virtual
    /// speakers (the reverb's return).
    pub(crate) fn bed() -> Self {
        let mut out = Self::with_channels(output_layout().channels());
        out.dc = Some(Dc::new("reverb", true));
        out
    }
    /// A voice with its own channel count (stereo HUD, speech and music).
    pub(crate) fn with_channels(channels: usize) -> Self {
        let channels = channels.clamp(1, MAX_CHANNELS);
        Self {
            channels,
            outputs: channels,
            binaural: None,
            frame: [0.; MAX_CHANNELS],
            next: channels,
            wet: Cursor::default(),
            record: Cursor::default(),
            master: Cursor::default(),
            direct: true,
            dc: Some(Dc::new("2d", false)),
            filter: None,
            watch: None,
        }
    }
    /// The stall guard on a heartbeat of the test's own.
    #[cfg(test)]
    fn watched_by(mut self, beat: &'static AtomicU32) -> Self {
        self.watch = Some(Watch::new(beat));
        self
    }
    /// Names the voice in the voice rows (`Dc`).
    pub(crate) fn named(mut self, label: &'static str) -> Self {
        if let Some(dc) = &mut self.dc {
            dc.label = short_label(label);
        }
        self
    }
    /// The voice's owner and distance for the voice rows (`stereo::Pan::locate`).
    pub(crate) fn locate(&mut self, car: i32, distance: f32, max_distance: f32) {
        if let Some(dc) = &mut self.dc {
            (dc.car, dc.distance, dc.max_distance) = (car, distance, max_distance);
        }
    }
    /// The frame's channels.
    pub(crate) fn channels(&self) -> usize {
        self.channels
    }
    /// The channels the voice plays.
    pub(crate) fn channel_count(&self) -> ChannelCount {
        ChannelCount::new(self.outputs as u16).unwrap()
    }
    /// Whether the next sample starts a new frame.
    pub(crate) fn frame_due(&self) -> bool {
        self.next >= self.outputs
    }
    /// The next interleaved sample; `frame` gives the next frame (its channel values and its
    /// reverb send) when one is due, `None` to end the voice.
    pub(crate) fn sample(&mut self, frame: impl FnOnce() -> Option<(Gains, f32)>) -> Option<f32> {
        if self.frame_due() {
            let (values, mut wet) = frame()?;
            self.frame = values.map(|v| if v.is_finite() { v } else { 0. });
            if let Some(watch) = &mut self.watch {
                let gain = watch.gain();
                if gain < 1. {
                    self.frame[..self.channels].iter_mut().for_each(|v| *v *= gain);
                    wet *= gain;
                }
            }
            self.next = 0;
            if let Some(dc) = &mut self.dc {
                dc.process(&mut self.frame[..self.channels]);
            }
            if let Some(filter) = &mut self.filter {
                filter.process(&mut self.frame[..self.channels]);
            }
            if let Some(dc) = &mut self.dc {
                dc.measure(&self.frame[..self.channels]);
            }
            if wet != 0. {
                WET.add(&mut self.wet, &[wet]);
            }
            self.direct = false;
            if let Some(cursor) = &mut self.binaural {
                // The renderer voice plays it, through the master voice.
                BINAURAL.add(cursor, &self.frame[..self.channels]);
            } else if MASTER.reading() && (2..=MASTER.channels()).contains(&self.channels) {
                // The master voice plays (and records) it.
                MASTER.add(&mut self.master, &self.frame[..self.channels]);
            } else {
                self.direct = true;
                if let Some(record) = &*RECORD {
                    record.add(&mut self.record, &self.frame[..self.channels]);
                }
            }
        }
        let value = if self.direct { self.frame[self.next] } else { 0. };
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
        let out = Out::with_channels(inner.channels().get().into()).named(std::any::type_name::<S>());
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

    /// Frames from a voice's frame to the recording: the recording bus's latency, plus the
    /// master bus's while the master voice runs, plus the virtual-speaker bus's for a 3D
    /// voice in the headphone mode.
    fn delay() -> u64 {
        let buses = 1 + u64::from(MASTER.reading()) + u64::from(layout() == Layout::Binaural);
        buses * grid_tools::audio_bus::LATENCY
    }
    /// Whether the recorder runs (callers skip building notes otherwise).
    pub(crate) fn active() -> bool {
        RECORD.is_some()
    }
    /// One geometry row: `kind` and its values (see docs/AUDIO_RESEARCH.md §41).
    pub(crate) fn note(kind: &str, values: &[f32]) {
        let Some(bus) = &*RECORD else { return };
        let frame = bus.position() + delay();
        let mut line = format!("{frame}\t{kind}");
        for v in values {
            line.push_str(&format!("\t{v:.3}"));
        }
        if let Ok(mut notes) = NOTES.lock() {
            notes.push(line);
        }
    }
    /// A geometry row with text fields (the voice rows, `Dc`); the audio thread stamps it like
    /// [`note`], within the bus latency (21 ms) of its sound.
    pub(crate) fn note_text(kind: &str, fields: &str) {
        let Some(bus) = &*RECORD else { return };
        let frame = bus.position() + delay();
        if let Ok(mut notes) = NOTES.lock() {
            notes.push(format!("{frame}\t{kind}\t{fields}"));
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
            let mut gains = [7.; MAX_CHANNELS];
            gains[..3].copy_from_slice(&[k, 10. * k, 100. * k]);
            Some((gains, 0.))
        };
        let got: Vec<f32> = (0..6).map(|_| out.sample(&mut frame).unwrap()).collect();
        assert_eq!(got, [1., 10., 100., 2., 20., 200.]);
        let mut end = Out::with_channels(2);
        assert_eq!(end.sample(|| None), None);
    }

    #[test]
    fn a_voice_fades_while_the_main_thread_stalls_and_returns_after() {
        static TEST_BEAT: AtomicU32 = AtomicU32::new(0);
        let beat = || TEST_BEAT.fetch_add(1, Ordering::Relaxed);
        // `frames` frames of a constant 1 with an update every 16 ms (and on the last frame)
        // or none; the last frame.
        let play = |out: &mut Out, frames: u32, updates: bool| {
            let mut last = 0.;
            for k in 0..frames {
                if updates && (k % (RATE / 60) == 0 || k + 1 == frames) {
                    beat();
                }
                last = out.sample(|| Some(([1.; MAX_CHANNELS], 1.))).unwrap();
                out.sample(|| unreachable!()).unwrap();
            }
            last
        };
        let mut out = Out::with_channels(2).watched_by(&TEST_BEAT);
        assert_eq!(play(&mut out, RATE, false), 1., "no update seen yet (tests, start): never fades");
        assert_eq!(play(&mut out, RATE, true), 1., "updates arrive: full gain");
        assert_eq!(play(&mut out, STALE_FRAMES, false), 1., "a hitch under 250 ms keeps playing");
        let fading = play(&mut out, (STALE_FADE_FRAMES / 2.) as u32, false);
        assert!(fading > 0.2 && fading < 0.8, "the stall fades the voice: {fading}");
        assert_eq!(play(&mut out, RATE, false), 0., "a long stall: silent");
        assert_eq!(play(&mut out, (STALE_FADE_FRAMES as u32) + 1, true), 1., "updates again: back within 50 ms");
    }

    #[test]
    fn settings_pick_the_layout() {
        assert_eq!(choose_layout("stereo"), Layout::Stereo);
        assert_eq!(choose_layout(" 5.1 "), Layout::Surround51);
        assert_eq!(choose_layout("7.1"), Layout::Surround71);
        assert_eq!(front([0.5, 0.25])[..3], [0.5, 0.25, 0.]);
    }

    #[test]
    fn the_default_output_is_auto_without_hrtf() {
        // Owner, 2026-12-11: the device's layout, HRTF only when chosen.
        assert_eq!(profile_output(None, None), choose_layout("auto"));
        assert_ne!(profile_output(None, None), Layout::Binaural);
        assert_eq!(profile_output(Some("stereo"), Some(true)), Layout::Binaural);
        assert_eq!(profile_output(Some("5.1"), None), Layout::Surround51);
        assert_eq!(profile_output(Some("headphones"), Some(false)), Layout::Stereo);
    }

    #[test]
    fn mono_folds_the_front_pair_and_cycles_in_the_menu_order() {
        // Mono plays the stereo layout, without the headphone mode.
        assert_eq!(profile_output(Some("mono"), None), Layout::Stereo);
        assert_eq!(profile_output(Some("mono"), Some(true)), Layout::Stereo);
        // A voice on the left is heard on both sides; a centred one keeps its level.
        let mut frame = [0.8, 0.0, 0.3];
        fold_mono(&mut frame);
        assert_eq!(frame, [0.4, 0.4, 0.3]);
        let c = std::f32::consts::FRAC_1_SQRT_2;
        let mut centre = [c, c];
        fold_mono(&mut centre);
        assert_eq!(centre, [c, c]);
        // Every choice saves and reads back; right wraps from 7.1 to Auto.
        for s in Speakers::ALL {
            assert_eq!(Speakers::parse(s.key()), Some(s));
        }
        assert_eq!(Speakers::parse(" Headphones "), Some(Speakers::Stereo));
        assert_eq!(Speakers::parse("surround"), None);
        assert_eq!(Speakers::Auto.step(true), Speakers::Mono);
        assert_eq!(Speakers::Surround71.step(true), Speakers::Auto);
        assert_eq!(Speakers::Auto.step(false), Speakers::Surround71);
    }
}

/// Installs the output stage's own voices: the master voice, the recorder (GRID_AUDIO_RECORD)
/// and, in the headphone mode, the binaural renderer;
/// and the main thread's heartbeat for the 3D voices' stall guard (backlog row 272).
pub(crate) fn install(app: &mut bevy::prelude::App) {
    app.add_systems(bevy::prelude::Last, heartbeat);
    master::install(app);
    record::install(app);
    binaural::install(app);
}

/// The master voice, the last stage of every layout: takes the [`MASTER`] bus, blocks DC on
/// each channel and limits the frame to -1 dBTP (`grid_tools::audio_mix::Limiter`, a linked
/// look-ahead true-peak limiter, docs/AUDIO_RESEARCH.md §49), plays it and records it. The
/// voices sum without a master gain, so a loud moment (a grid of identical engines in phase
/// at the start) would otherwise pass full scale and clip on the device (row 177).
/// With GRID_AUDIO_RECORD it writes `master GAIN_DB PEAK_IN` rows every half second: the
/// deepest gain reduction and the highest input peak of that half second, and `audio_load
/// LOAD_PERCENT WORST_FRAME_US SPEAKERS`: the share of that half second the audio thread spent
/// making frames (the time between two of the master's frames inside one device callback; a
/// gap of [`CALLBACK_GAP`] or more is the wait for the next callback), the slowest frame, and
/// the headphone renderer's virtual speakers still rendered. A load near 100 % means the
/// device runs dry: stutter and hiss on the device that the recording does not hold (owner
/// listen test 3, row 177).
pub(crate) mod master {
    use super::*;
    use bevy::{audio::AddAudioSource, prelude::*};
    use grid_tools::audio_mix::{DC_BLOCK_HZ, DcBlock, LIMIT_CHANNELS, Limiter};

    #[derive(Asset, TypePath)]
    pub(crate) struct Master;
    pub(crate) struct Decoder {
        channels: usize,
        dc: [DcBlock; LIMIT_CHANNELS],
        limiter: Limiter,
        frame: [f32; LIMIT_CHANNELS],
        next: usize,
        record: Cursor,
        frames: u32,
        peak: f32,
        last: Option<Instant>,
        window: Option<Instant>,
        busy: Duration,
        worst: Duration,
    }
    /// A gap between two master frames at least this long is the wait between device
    /// callbacks, not work.
    pub(crate) const CALLBACK_GAP: Duration = Duration::from_millis(2);
    impl Iterator for Decoder {
        type Item = f32;
        fn next(&mut self) -> Option<f32> {
            if self.next == self.channels {
                self.next = 0;
                let n = self.channels;
                let mut frame = [0.; LIMIT_CHANNELS];
                MASTER.take(&mut frame[..n]);
                let pole = DcBlock::pole(DC_BLOCK_HZ, RATE as f32);
                if MONO.load(Ordering::Relaxed) {
                    fold_mono(&mut frame[..n]);
                }
                for (dc, v) in self.dc.iter_mut().zip(frame.iter_mut()).take(n) {
                    *v = dc.process(*v, pole);
                    self.peak = self.peak.max(v.abs());
                }
                self.limiter.process(&mut frame[..n]);
                self.frame = frame;
                if let Some(record) = &*RECORD {
                    record.add(&mut self.record, &self.frame[..n]);
                    let now = Instant::now();
                    if let Some(gap) = self.last.replace(now).map(|last| now - last)
                        && gap < CALLBACK_GAP
                    {
                        self.busy += gap;
                        self.worst = self.worst.max(gap);
                    }
                }
                self.frames += 1;
                if self.frames >= RATE / 2 {
                    self.frames = 0;
                    let gain = self.limiter.take_least_gain();
                    let peak = std::mem::take(&mut self.peak);
                    if record::active() {
                        record::note_text("master", &format!("{:.2}\t{peak:.3}", 20. * gain.max(1e-6).log10()));
                        let now = Instant::now();
                        if let Some(wall) = self.window.replace(now).map(|start| now - start) {
                            let load = 100. * self.busy.as_secs_f64() / wall.as_secs_f64().max(1e-6);
                            let worst_us = self.worst.as_secs_f64() * 1e6;
                            let speakers = BINAURAL_ACTIVE.load(Ordering::Relaxed);
                            record::note_text("audio_load", &format!("{load:.1}\t{worst_us:.0}\t{speakers}"));
                        }
                        (self.busy, self.worst) = (Duration::ZERO, Duration::ZERO);
                    }
                }
            }
            let value = self.frame[self.next];
            self.next += 1;
            Some(value)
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
    impl Drop for Decoder {
        fn drop(&mut self) {
            MASTER.stop();
        }
    }
    impl Decodable for Master {
        type Decoder = Decoder;
        fn decoder(&self) -> Decoder {
            let channels = MASTER.channels().min(LIMIT_CHANNELS);
            Decoder {
                channels,
                dc: [DcBlock::default(); LIMIT_CHANNELS],
                limiter: Limiter::new(RATE as f32, channels),
                frame: [0.; LIMIT_CHANNELS],
                next: channels,
                record: Cursor::default(),
                frames: 0,
                peak: 0.,
                last: None,
                window: None,
                busy: Duration::ZERO,
                worst: Duration::ZERO,
            }
        }
    }

    /// Starts the master voice (every layout).
    pub(crate) fn install(app: &mut App) {
        app.add_audio_source::<Master>().add_systems(Startup, |mut commands: Commands, mut assets: ResMut<Assets<Master>>| {
            commands.spawn((AudioPlayer(assets.add(Master)), PlaybackSettings::ONCE));
        });
        println!("audio_output version=1 master=on channels={} ceiling_dbtp=-1 rate={RATE}", MASTER.channels());
    }
}

/// The headphone mode's renderer voice: takes the [`BINAURAL`] bus and plays
/// `grid_tools::binaural::Renderer`'s two ear signals (and records them).
pub(crate) mod binaural {
    use super::*;
    // bevy's prelude also has an `Out`.
    use super::Out;
    use bevy::{audio::AddAudioSource, prelude::*};
    use grid_tools::binaural::{CHANNELS as SPEAKERS, Renderer};

    #[derive(Asset, TypePath)]
    pub(crate) struct Headphones;
    /// The renderer; its two ears go to the [`MASTER`] bus like any stereo voice, where the
    /// master voice blocks DC and limits the sum with the 2D voices and the reverb return.
    pub(crate) struct Decoder {
        renderer: Renderer,
        out: Out,
    }
    impl Decoder {
        fn new() -> Self {
            Self { renderer: Renderer::new(RATE as f32), out: Out::with_channels(2).named("binaural") }
        }
        /// One frame of virtual-speaker values to the two ears.
        fn ears(&mut self, speakers: &[f32]) -> [f32; 2] {
            self.renderer.process(speakers)
        }
    }
    impl Iterator for Decoder {
        type Item = f32;
        fn next(&mut self) -> Option<f32> {
            if !self.out.frame_due() {
                return self.out.sample(|| None);
            }
            let mut speakers = [0.; SPEAKERS];
            BINAURAL.take(&mut speakers);
            let ears = self.ears(&speakers);
            if record::active() && BINAURAL.position().is_multiple_of(1024) {
                BINAURAL_ACTIVE.store(self.renderer.active() as u32, Ordering::Relaxed);
            }
            self.out.sample(|| Some((grid_tools::speaker_pan::front(ears), 0.)))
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
            sample_rate()
        }
        fn total_duration(&self) -> Option<Duration> {
            None
        }
    }
    impl Drop for Decoder {
        fn drop(&mut self) {
            BINAURAL.stop();
        }
    }
    impl Decodable for Headphones {
        type Decoder = Decoder;
        fn decoder(&self) -> Decoder {
            Decoder::new()
        }
    }

    /// Starts the renderer voice in the headphone mode.
    pub(crate) fn install(app: &mut App) {
        if layout() != Layout::Binaural {
            return;
        }
        app.add_audio_source::<Headphones>().add_systems(
            Startup,
            |mut commands: Commands, mut assets: ResMut<Assets<Headphones>>| {
                commands.spawn((AudioPlayer(assets.add(Headphones)), PlaybackSettings::ONCE));
            },
        );
        println!("audio_output version=1 hrtf=on speakers={SPEAKERS} rate={RATE}");
    }
}
