//! Spatial output of the cars' sources (FIDELITY_BACKLOG rows 71 and 142): the game
//! hands OpenAL listener-space emitter positions and OpenAL pans them to the device's
//! speakers (docs/AUDIO_RESEARCH.md §7.2, §12, §40). Each source's channel gains come from
//! the output layout (`voice_out::layout`; stereo is `grid_tools::audio_mix::pan_gains`), set
//! by the game thread and read by the audio thread every 64 frames; the gains glide over
//! about 10 ms. The pre-pan signal feeds the reverb send (4283C0 routes every car voice to
//! GlobalReverb).
use super::voice_out::{self, Gains, Out};
use bevy::audio::{ChannelCount, SampleRate, Source};
use grid_tools::speaker_pan::MAX_CHANNELS;
use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

/// Channel gains shared between the game and the audio thread, then the voice's owner and
/// distance for the GRID_AUDIO_RECORD voice rows ([`Pan::locate`]).
#[derive(Clone)]
pub(crate) struct Pan(Arc<[AtomicU32; MAX_CHANNELS + 3]>);

impl Pan {
    /// A voice at the listener (the layout's centre gains), owner and distance unknown.
    pub(crate) fn centre() -> Self {
        let pan = Self(Arc::new(std::array::from_fn(|_| AtomicU32::new(0))));
        pan.set(voice_out::centre());
        pan.locate(-1, -1., f32::INFINITY);
        pan
    }
    /// The owning car (0 the player, -1 none), the emitter's distance from its listener and
    /// the voice's maximum distance (silent beyond it, A23B70), for the voice rows.
    pub(crate) fn locate(&self, car: i32, distance: f32, max_distance: f32) {
        self.0[MAX_CHANNELS].store(car as u32, Ordering::Relaxed);
        self.0[MAX_CHANNELS + 1].store(distance.to_bits(), Ordering::Relaxed);
        self.0[MAX_CHANNELS + 2].store(max_distance.to_bits(), Ordering::Relaxed);
    }
    pub(crate) fn location(&self) -> (i32, f32, f32) {
        let load = |k: usize| self.0[MAX_CHANNELS + k].load(Ordering::Relaxed);
        (load(0) as i32, f32::from_bits(load(1)), f32::from_bits(load(2)))
    }
    pub(crate) fn set(&self, gains: Gains) {
        for (slot, gain) in self.0.iter().zip(gains) {
            slot.store(gain.to_bits(), Ordering::Relaxed);
        }
    }
    pub(crate) fn get(&self) -> Gains {
        std::array::from_fn(|k| f32::from_bits(self.0[k].load(Ordering::Relaxed)))
    }
}

/// A source's Doppler factor (`grid_tools::audio_mix::doppler`), shared like [`Pan`]: the
/// game's CMStream_Update multiplies the voice's AL_PITCH by it.
#[derive(Clone)]
pub(crate) struct Rate(Arc<AtomicU32>);

impl Rate {
    pub(crate) fn unit() -> Self {
        Self(Arc::new(AtomicU32::new(1f32.to_bits())))
    }
    pub(crate) fn set(&self, factor: f32) {
        self.0.store(factor.to_bits(), Ordering::Relaxed);
    }
    pub(crate) fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
}

/// Linear resampling of the emitters' streams by the Doppler factor (the decoder's whole mix plays at
/// clamp(f, 0.5, 2) [I: OpenAL clamps each voice's pitch·f; the mix is scaled as one]).
struct Resample<const N: usize> {
    rate: Rate,
    factor: f64,
    phase: f64,
    previous: [f32; N],
    next: [f32; N],
}

/// Channel gains of `emitter` in the output layout for a listener at `listener` facing like
/// a Bevy camera with `rotation` (looking along -Z, +X to the right).
pub(crate) fn pan_from(rotation: bevy::math::Quat, listener: bevy::math::Vec3, emitter: bevy::math::Vec3) -> Gains {
    let rel = rotation.inverse() * (emitter - listener);
    voice_out::layout().gains([rel.x, rel.y, -rel.z])
}

/// Per-frame approach of the gains to the latest pan [I: smoothing only].
pub(crate) const GLIDE: f32 = 0.002;

/// `N` mono emitters of one decoder (a car's wheels; its engine bay, exhaust, gearbox and cockpit),
/// each played with its own pan in the output layout's channels (stereo on headphones and two
/// speakers). The reverb hears their sum.
pub(crate) struct Spread<D, const N: usize> {
    /// The decoder (tests drive it directly).
    pub(crate) inner: D,
    pans: [Pan; N],
    gains: [Gains; N],
    target: [Gains; N],
    /// All pans and gains are equal, so the sum is panned once (engines in stereo).
    together: bool,
    out: Out,
    frames: usize,
    rate: u32,
    doppler: Option<Resample<N>>,
}

impl<D, const N: usize> Spread<D, N> {
    pub(crate) fn new(inner: D, pans: [Pan; N], rate: u32) -> Self {
        let gains = std::array::from_fn(|k| pans[k].get());
        let out = Out::spatial(std::any::type_name::<D>());
        Self { inner, pans, gains, target: gains, together: false, out, frames: 0, rate, doppler: None }
    }
    /// The voice in a camera filter group (`voice_out::Out::group`).
    pub(crate) fn group(mut self, group: voice_out::FilterGroup) -> Self {
        self.out = self.out.group(group);
        self
    }
    /// As `new`, resampled by the source's Doppler factor.
    pub(crate) fn with_doppler(inner: D, pans: [Pan; N], rate: u32, doppler: Rate) -> Self {
        let resample = Resample { factor: f64::from(doppler.get()), rate: doppler, phase: 0., previous: [0.; N], next: [0.; N] };
        Self { doppler: Some(resample), ..Self::new(inner, pans, rate) }
    }
}

impl<D: Iterator<Item = [f32; N]>, const N: usize> Iterator for Spread<D, N> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let Self { inner, pans, gains, target, together, out, frames, doppler, .. } = self;
        let channels = out.channels();
        if frames.is_multiple_of(64) && out.frame_due() {
            // The voice rows carry the first emitter's owner and distance.
            let (car, distance, max_distance) = pans[0].location();
            out.locate(car, distance, max_distance);
        }
        out.sample(|| {
            let read = frames.is_multiple_of(64);
            let values = match doppler {
                None => inner.next()?,
                Some(r) => {
                    if read {
                        r.factor = f64::from(grid_tools::audio_mix::doppler_pitch(1., r.rate.get()));
                    }
                    r.phase += r.factor;
                    while r.phase >= 1. {
                        r.previous = r.next;
                        r.next = inner.next()?;
                        r.phase -= 1.;
                    }
                    std::array::from_fn(|k| r.previous[k] + (r.next[k] - r.previous[k]) * r.phase as f32)
                }
            };
            if read {
                if *together {
                    *gains = [gains[0]; N];
                }
                *target = std::array::from_fn(|k| pans[k].get());
                *together = (1..N).all(|k| target[k] == target[0] && gains[k] == gains[0]);
            }
            *frames = frames.wrapping_add(1);
            let mut frame = [0.; MAX_CHANNELS];
            let mut play = |value: f32, gains: &mut Gains, target: &Gains| {
                if value == 0. {
                    // A silent emitter is where its next sound starts.
                    *gains = *target;
                    return;
                }
                for ((v, g), t) in frame[..channels].iter_mut().zip(gains.iter_mut()).zip(target) {
                    // Flushed: a gain gliding to zero would end in denormals (row 177).
                    *g = grid_tools::audio_mix::flush(*g + (t - *g) * GLIDE);
                    *v += value * *g;
                }
            };
            let sum = values.iter().sum();
            if *together {
                play(sum, &mut gains[0], &target[0]);
            } else {
                for ((value, gains), target) in values.iter().zip(gains.iter_mut()).zip(target.iter()) {
                    play(*value, gains, target);
                }
            }
            Some((frame, sum))
        })
    }
}

impl<D: Iterator<Item = [f32; N]>, const N: usize> Source for Spread<D, N> {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        self.out.channel_count()
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(self.rate).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use grid_tools::speaker_pan::Layout;

    /// The output stage of a centred voice: the centre gain, then the DC blocker.
    fn out_stage(mono: &[f32]) -> Vec<f32> {
        use grid_tools::audio_mix::{DC_BLOCK_HZ, DcBlock};
        let g = voice_out::centre()[0];
        let r = DcBlock::pole(DC_BLOCK_HZ, voice_out::RATE as f32);
        let mut b = DcBlock::default();
        mono.iter().map(|v| b.process(v * g, r)).collect()
    }
    fn close(a: &[f32], b: &[f32]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5)
    }

    /// The Doppler factor resamples the stream (from a silent first sample): 1 passes it
    /// through one sample late, and 3 is clamped to 2, two input samples per output frame.
    #[test]
    fn doppler_resamples_the_mono_stream() {
        let ramp = (0..).map(|i| [i as f32]);
        let rate = Rate::unit();
        let mut s = Spread::with_doppler(ramp.clone(), [Pan::centre()], 48_000, rate.clone());
        let left: Vec<f32> = (0..4).map(|_| (s.next().unwrap(), s.next()).0).collect();
        assert!(close(&left, &out_stage(&[0., 0., 1., 2.])), "{left:?}");
        rate.set(3.);
        let mut s = Spread::with_doppler(ramp, [Pan::centre()], 48_000, rate);
        let left: Vec<f32> = (0..4).map(|_| (s.next().unwrap(), s.next()).0).collect();
        assert!(close(&left, &out_stage(&[0., 2., 4., 6.])), "{left:?}");
    }

    #[test]
    fn mono_frames_become_panned_stereo_pairs() {
        let pan = Pan::centre();
        // A tone at half the sample rate: the DC blocker passes it (0.07 % up).
        let mut s = Spread::new([[0.5f32], [-0.5]].into_iter().cycle(), [pan.clone()], 48_000);
        // Centred: the original's −3 dB on each side.
        let first = [s.next().unwrap(), s.next().unwrap()];
        assert!(first.iter().all(|v| (v - 0.5 * std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6), "{first:?}");
        pan.set(voice_out::front([0., 2f32.sqrt()]));
        let mut last = [0.; 2];
        for _ in 0..20_000 {
            last = [s.next().unwrap(), s.next().unwrap()];
        }
        assert!(last[0].abs() < 1e-3 && (last[1].abs() - 0.5 * 2f32.sqrt()).abs() < 1e-3, "{last:?}");
        assert_eq!(s.channels().get(), 2);
        // The left gain ends at exact zero, not in denormals (row 177).
        for _ in 0..100_000 {
            s.next();
            s.next();
        }
        assert_eq!(s.gains[0][0], 0.);
    }

    /// Two emitters on opposite sides reach one ear each, as loud together as one centred voice.
    #[test]
    fn a_spread_voice_keeps_its_emitters_apart() {
        let pans = [Pan::centre(), Pan::centre()];
        pans[0].set(voice_out::front([1., 0.]));
        pans[1].set(voice_out::front([0., 1.]));
        let tones = [[0.5f32, -0.25], [-0.5, 0.25]].into_iter().cycle();
        let mut s = Spread::new(tones, pans.clone(), 48_000);
        let first = [s.next().unwrap(), s.next().unwrap()];
        assert!((first[0] - 0.5).abs() < 1e-6 && (first[1] + 0.25).abs() < 1e-6, "{first:?}");
        // The second emitter moves to the left without a step.
        pans[1].set(voice_out::front([1., 0.]));
        let run: Vec<f32> = (0..40_000).map(|_| s.next().unwrap().abs()).collect();
        assert!((run[127] - 0.25).abs() < 0.01 && run[39_999] < 1e-3 && (run[39_998] - 0.25).abs() < 1e-3);
    }

    /// Emitters that share one pan sound as one mono voice of their sum, while the pan moves too; from
    /// there each glides to its own place.
    #[test]
    fn emitters_with_one_pan_play_as_one_voice() {
        let share = [0.1f32, 0.2, 0., -0.05];
        let (one, four) = (Pan::centre(), std::array::from_fn::<_, 4, _>(|_| Pan::centre()));
        let mut a = Spread::new(std::iter::repeat([share.iter().sum::<f32>()]), [one.clone()], 48_000);
        let mut b = Spread::new(std::iter::repeat(share), four.clone(), 48_000);
        let mut same = |frames: usize| (0..frames * usize::from(a.channels().get())).all(|_| (a.next().unwrap() - b.next().unwrap()).abs() < 1e-6);
        assert!(same(1000));
        let side = |x: f32| voice_out::layout().gains([x, 0., 1.]);
        [&one].into_iter().chain(&four).for_each(|p| p.set(side(3.)));
        assert!(same(3000));
        assert!(b.together);
        four[1].set(side(-3.));
        let channels = usize::from(b.channels().get());
        b.by_ref().take(20_000 * channels).for_each(drop);
        assert!(!b.together && b.gains[1] != b.gains[0]);
        assert!(b.gains.iter().zip(&b.target).all(|(g, t)| g.iter().zip(t).all(|(g, t)| (g - t).abs() < 1e-3)));
    }

    /// Nanoseconds a frame: one mono voice against four emitters with one pan and a car's four wheels,
    /// in stereo and with HRTF.
    #[test]
    #[ignore = "a measurement: run it alone, in the release profile"]
    fn wheel_pans_cost() {
        const FRAMES: usize = 480_000;
        for layout in [Layout::Stereo, Layout::Binaural] {
            voice_out::set_layout(layout);
            let at = |k: usize| layout.gains([[-0.8f32, 0.8][k % 2], -0.6, [-1.2f32, 1.4][k / 2]]);
            let pans: [Pan; 4] = std::array::from_fn(|k| {
                let pan = Pan::centre();
                pan.set(at(k));
                pan
            });
            let time = |source: &mut dyn Iterator<Item = f32>, channels: usize| {
                let start = std::time::Instant::now();
                let sum: f32 = source.take(FRAMES * channels).sum();
                assert!(sum.is_finite());
                start.elapsed().as_secs_f64() * 1e9 / FRAMES as f64
            };
            let tone = (0..).map(|i: usize| if i.is_multiple_of(2) { 0.1f32 } else { -0.1 });
            let mut one = Spread::new(tone.clone().map(|v| [v]), [pans[0].clone()], 48_000);
            let tones = tone.map(|v| [v, -v, v * 0.5, v * 0.7]);
            let mut same = Spread::new(tones.clone(), std::array::from_fn(|_| pans[0].clone()), 48_000);
            let mut four = Spread::new(tones, pans, 48_000);
            let channels = usize::from(one.channels().get());
            // The best of five runs: other work on the machine only adds time.
            let mut best = [f64::INFINITY; 3];
            for _ in 0..5 {
                let now = [time(&mut one, channels), time(&mut same, channels), time(&mut four, channels)];
                best = std::array::from_fn(|k| best[k].min(now[k]));
            }
            let [a, s, b] = best;
            println!("wheel_pans_cost layout={} one_ns={a:.1} same_ns={s:.1} four_ns={b:.1} added_core_percent={:.3}", layout.name(), (b - a) * 48_000. / 1e7);
        }
    }

    #[test]
    fn pan_follows_the_camera_orientation() {
        use bevy::math::{Quat, Vec3};
        let hard_right = [0., 1.];
        let at = Vec3::new(10., 0., 10.);
        // Unrotated camera: +X is to the right.
        let g = pan_from(Quat::IDENTITY, at, at + Vec3::X * 5.);
        assert!((g[0] - hard_right[0]).abs() < 1e-6 && (g[1] - hard_right[1]).abs() < 1e-6, "{g:?}");
        // Turned 90 degrees left (looking along -X): -Z is to the right.
        let left_turn = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let g = pan_from(left_turn, at, at - Vec3::Z * 5.);
        assert!((g[0] - hard_right[0]).abs() < 1e-3 && (g[1] - hard_right[1]).abs() < 1e-3, "{g:?}");
        // Straight ahead and the listener's own position are centred, 3 dB down on each side.
        assert_eq!(pan_from(left_turn, at, at - Vec3::X * 5.).map(|v| (v * 1e3).round())[..2], [707., 707.]);
        let c = pan_from(Quat::IDENTITY, at, at);
        assert!(c[..2].iter().all(|v| (v - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6), "{c:?}");
    }
}
