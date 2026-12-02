//! Spatial output of the mono car sources (FIDELITY_BACKLOG rows 71 and 142): the game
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

/// Channel gains shared between the game and the audio thread.
#[derive(Clone)]
pub(crate) struct Pan(Arc<[AtomicU32; MAX_CHANNELS]>);

impl Pan {
    /// A voice at the listener (the layout's centre gains).
    pub(crate) fn centre() -> Self {
        let pan = Self(Arc::new(std::array::from_fn(|_| AtomicU32::new(0))));
        pan.set(voice_out::centre());
        pan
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

/// Linear resampling of a mono stream by the Doppler factor (the decoder's whole mix plays at
/// clamp(f, 0.5, 2) [I: OpenAL clamps each voice's pitch·f; the mix is scaled as one]).
struct Resample {
    rate: Rate,
    factor: f64,
    phase: f64,
    previous: f32,
    next: f32,
}

/// Channel gains of `emitter` in the output layout for a listener at `listener` facing like
/// a Bevy camera with `rotation` (looking along -Z, +X to the right).
pub(crate) fn pan_from(rotation: bevy::math::Quat, listener: bevy::math::Vec3, emitter: bevy::math::Vec3) -> Gains {
    let rel = rotation.inverse() * (emitter - listener);
    voice_out::layout().gains([rel.x, rel.y, -rel.z])
}

/// Per-frame approach of the gains to the latest pan [I: smoothing only].
pub(crate) const GLIDE: f32 = 0.002;

/// A mono decoder played in the output layout's channels with its source's pan (stereo on
/// headphones and two speakers).
pub(crate) struct Stereo<D> {
    /// The mono decoder (tests drive it directly).
    pub(crate) inner: D,
    pan: Pan,
    gains: Gains,
    target: Gains,
    out: Out,
    frames: usize,
    rate: u32,
    doppler: Option<Resample>,
}

impl<D> Stereo<D> {
    pub(crate) fn new(inner: D, pan: Pan, rate: u32) -> Self {
        let gains = pan.get();
        Self { inner, pan, gains, target: gains, out: Out::spatial(), frames: 0, rate, doppler: None }
    }
    /// As `new`, resampled by the source's Doppler factor.
    pub(crate) fn with_doppler(inner: D, pan: Pan, rate: u32, doppler: Rate) -> Self {
        let resample = Resample { factor: f64::from(doppler.get()), rate: doppler, phase: 0., previous: 0., next: 0. };
        Self { doppler: Some(resample), ..Self::new(inner, pan, rate) }
    }
}

impl<D: Iterator<Item = f32>> Iterator for Stereo<D> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let Self { inner, pan, gains, target, out, frames, doppler, .. } = self;
        let channels = out.channels();
        out.sample(|| {
            let read = frames.is_multiple_of(64);
            let value = match doppler {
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
                    r.previous + (r.next - r.previous) * r.phase as f32
                }
            };
            if read {
                *target = pan.get();
            }
            *frames = frames.wrapping_add(1);
            let mut frame = [0.; MAX_CHANNELS];
            for ((v, g), t) in frame[..channels].iter_mut().zip(gains.iter_mut()).zip(*target) {
                *g += (t - *g) * GLIDE;
                *v = value * *g;
            }
            Some((frame, value))
        })
    }
}

impl<D: Iterator<Item = f32>> Source for Stereo<D> {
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

    /// The Doppler factor resamples the stream (from a silent first sample): 1 passes it
    /// through one sample late, and 3 is clamped to 2, two input samples per output frame.
    #[test]
    fn doppler_resamples_the_mono_stream() {
        let ramp = (0..).map(|i| i as f32);
        let rate = Rate::unit();
        let mut s = Stereo::with_doppler(ramp.clone(), Pan::centre(), 48_000, rate.clone());
        let left: Vec<f32> = (0..4).map(|_| (s.next().unwrap(), s.next()).0).collect();
        assert_eq!(left, [0., 0., 1., 2.]);
        rate.set(3.);
        let mut s = Stereo::with_doppler(ramp, Pan::centre(), 48_000, rate);
        let left: Vec<f32> = (0..4).map(|_| (s.next().unwrap(), s.next()).0).collect();
        assert_eq!(left, [0., 2., 4., 6.]);
    }

    #[test]
    fn mono_frames_become_panned_stereo_pairs() {
        let pan = Pan::centre();
        let mut s = Stereo::new(std::iter::repeat(0.5f32), pan.clone(), 48_000);
        assert_eq!((s.next(), s.next()), (Some(0.5), Some(0.5)));
        pan.set(voice_out::front([0., 2f32.sqrt()]));
        let mut last = [0.; 2];
        for _ in 0..20_000 {
            last = [s.next().unwrap(), s.next().unwrap()];
        }
        assert!(last[0].abs() < 1e-3 && (last[1] - 0.5 * 2f32.sqrt()).abs() < 1e-3, "{last:?}");
        assert_eq!(s.channels().get(), 2);
    }

    #[test]
    fn pan_follows_the_camera_orientation() {
        use bevy::math::{Quat, Vec3};
        let hard_right = [0., 2f32.sqrt()];
        let at = Vec3::new(10., 0., 10.);
        // Unrotated camera: +X is to the right.
        assert_eq!(pan_from(Quat::IDENTITY, at, at + Vec3::X * 5.)[..2], hard_right);
        // Turned 90 degrees left (looking along -X): -Z is to the right.
        let left_turn = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let g = pan_from(left_turn, at, at - Vec3::Z * 5.);
        assert!((g[0] - hard_right[0]).abs() < 1e-3 && (g[1] - hard_right[1]).abs() < 1e-3, "{g:?}");
        // Straight ahead and the listener's own position are centred.
        assert_eq!(pan_from(left_turn, at, at - Vec3::X * 5.).map(|v| (v * 1e3).round())[..2], [1e3, 1e3]);
        assert_eq!(pan_from(Quat::IDENTITY, at, at)[..2], [1., 1.]);
    }
}
