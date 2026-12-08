//! Speaker layouts and the general panner (FIDELITY_BACKLOG row 142 item 2,
//! docs/AUDIO_RESEARCH.md §40). The game hands OpenAL a listener-space position per voice
//! and the device pans it to whatever speakers Windows is set to; the port does the same
//! for stereo, quad, 5.1 and 7.1 output. Stereo keeps `audio_mix::pan_gains` (headphones
//! and two speakers sound as before); the other layouts pan pairwise at equal power between
//! the two speakers around the voice's azimuth [I: the device's own multichannel pan law
//! is not in the game; this is the usual one]. The LFE channel stays silent, as OpenAL's
//! 3D voices leave it. Every layout keeps a voice's total power at 1: the original's
//! Generic Software device plays a centred 3D voice at [`CENTRE_GAIN`] (−3 dB) on each
//! front speaker [O: §44, §49], and switching layouts does not change the loudness.
//!
//! [`Layout::Binaural`] is not a device layout: the optional headphone mode (row 142 item 5,
//! §43) pans the voices to `binaural`'s virtual speakers and renders those to two ears.

/// The output's speaker arrangement, in the WAVEFORMATEXTENSIBLE channel order Windows
/// and cpal use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// FL FR.
    Stereo,
    /// FL FR BL BR.
    Quad,
    /// FL FR FC LFE BL BR (Windows' 5.1; also 5.1 with side speakers).
    Surround51,
    /// FL FR FC LFE BL BR SL SR.
    Surround71,
    /// The headphone mode's virtual speakers (`binaural::SPEAKERS`), rendered to stereo.
    Binaural,
}

/// Channels at most (the binaural virtual speakers).
pub const MAX_CHANNELS: usize = crate::binaural::CHANNELS;
const _: () = assert!(MAX_CHANNELS >= 8);

/// A voice's gain per output channel (the first `Layout::channels` are used).
pub type Gains = [f32; MAX_CHANNELS];

/// The gain of a centred 3D voice on each front speaker: the original measured −3.03 dB
/// per channel at its Generic Software device (docs/AUDIO_RESEARCH.md §44, §49 [O]).
/// `audio_mix::pan_gains` and `binaural::gains` keep unit gain at the centre; every layout
/// scales them by this.
pub const CENTRE_GAIN: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// Stereo gains as [`Gains`] (the front pair).
pub fn front(stereo: [f32; 2]) -> Gains {
    let mut out = [0.; MAX_CHANNELS];
    out[..2].copy_from_slice(&stereo);
    out
}

impl Layout {
    /// The layout of a device with `channels` outputs. Mono and unusual counts fall back to
    /// stereo (the output stage converts it as before).
    pub fn from_channels(channels: u16) -> Self {
        match channels {
            4 => Self::Quad,
            6 => Self::Surround51,
            8 => Self::Surround71,
            _ => Self::Stereo,
        }
    }
    pub fn channels(self) -> usize {
        self.azimuths().len()
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Stereo => "stereo",
            Self::Quad => "quad",
            Self::Surround51 => "5.1",
            Self::Surround71 => "7.1",
            Self::Binaural => "binaural",
        }
    }
    /// Each channel's speaker azimuth in degrees, clockwise from straight ahead (right
    /// positive), `None` for the LFE. ITU-R BS.775 placement; quad at ±45°/±135°.
    pub fn azimuths(self) -> &'static [Option<f32>] {
        match self {
            Self::Stereo => &[Some(-30.), Some(30.)],
            Self::Quad => &[Some(-45.), Some(45.), Some(-135.), Some(135.)],
            Self::Surround51 => &[Some(-30.), Some(30.), Some(0.), None, Some(-110.), Some(110.)],
            Self::Surround71 => {
                &[Some(-30.), Some(30.), Some(0.), None, Some(-150.), Some(150.), Some(-90.), Some(90.)]
            }
            Self::Binaural => &crate::binaural::AZIMUTHS,
        }
    }
    /// The channel gains of a voice at `listener` (listener space: x right, y up, z ahead;
    /// the same space as `audio_mix::pan_gains`). Unused channels are 0. A voice at the
    /// listener (no horizontal direction) is spread evenly. Total power 1 ([`CENTRE_GAIN`]).
    pub fn gains(self, listener: [f32; 3]) -> [f32; MAX_CHANNELS] {
        self.unit_gains(listener).map(|g| g * CENTRE_GAIN)
    }
    /// [`Self::gains`] at total power 2 (the stereo centre at gain 1 on each speaker).
    fn unit_gains(self, listener: [f32; 3]) -> [f32; MAX_CHANNELS] {
        let mut out = [0.; MAX_CHANNELS];
        if self == Self::Stereo {
            let [l, r] = crate::audio_mix::pan_gains(listener);
            out[..2].copy_from_slice(&[l, r]);
            return out;
        }
        if self == Self::Binaural {
            return crate::binaural::gains(listener);
        }
        let speakers = self.azimuths();
        let horizontal = listener[0].hypot(listener[2]);
        if !(horizontal > 1e-3 && horizontal.is_finite()) {
            let n = speakers.iter().filter(|a| a.is_some()).count() as f32;
            for (gain, azimuth) in out.iter_mut().zip(speakers) {
                if azimuth.is_some() {
                    *gain = (2. / n).sqrt();
                }
            }
            return out;
        }
        let azimuth = listener[0].atan2(listener[2]).to_degrees();
        // The pair of neighbouring speakers that encloses the azimuth (around the circle).
        let mut ring: Vec<(usize, f32)> =
            speakers.iter().enumerate().filter_map(|(i, a)| a.map(|a| (i, a))).collect();
        ring.sort_by(|a, b| a.1.total_cmp(&b.1));
        let wrap = |d: f32| (d + 360.) % 360.;
        for k in 0..ring.len() {
            let (a, from) = ring[k];
            let (b, to) = ring[(k + 1) % ring.len()];
            let span = wrap(to - from);
            let into = wrap(azimuth - from);
            if into <= span {
                let t = if span > 0. { into / span } else { 0. };
                let angle = t * std::f32::consts::FRAC_PI_2;
                out[a] += std::f32::consts::SQRT_2 * angle.cos();
                out[b] += std::f32::consts::SQRT_2 * angle.sin();
                return out;
            }
        }
        out
    }
}

/// The gains of one voice that mixes several emitters (the player's engine voice: EngineBay
/// and Exhaust): each channel's power is the emitters' powers weighted by their levels in dB.
/// `None` when every level is silent.
pub fn power_mix(gains: &[Gains], db: &[f32]) -> Option<Gains> {
    let top = db.iter().copied().filter(|d| d.is_finite()).fold(f32::NEG_INFINITY, f32::max);
    if !top.is_finite() {
        return None;
    }
    let weights: Vec<f32> =
        db.iter().map(|&d| if d.is_finite() { 10f32.powf((d - top) / 10.) } else { 0. }).collect();
    let total: f32 = weights.iter().sum();
    Some(std::array::from_fn(|k| {
        (gains.iter().zip(&weights).map(|(g, w)| w * g[k] * g[k]).sum::<f32>() / total).sqrt()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mixed_voice_leans_to_its_louder_emitter() {
        let left = front([2f32.sqrt(), 0.]);
        let right = front([0., 2f32.sqrt()]);
        let even = power_mix(&[left, right], &[-6., -6.]).unwrap();
        assert!((even[0] - 1.).abs() < 1e-6 && (even[1] - 1.).abs() < 1e-6, "{even:?}");
        let louder_left = power_mix(&[left, right], &[0., -10.]).unwrap();
        assert!(louder_left[0] > louder_left[1]);
        assert!((power(&louder_left) - 2.).abs() < 1e-5);
        let only_right = power_mix(&[left, right], &[f32::NEG_INFINITY, -3.]).unwrap();
        assert!(only_right.iter().zip(right).all(|(a, b)| (a - b).abs() < 1e-6), "{only_right:?}");
        assert_eq!(power_mix(&[left, right], &[f32::NEG_INFINITY; 2]), None);
    }

    fn power(g: &[f32]) -> f32 {
        g.iter().map(|g| g * g).sum()
    }
    fn at(azimuth_degrees: f32) -> [f32; 3] {
        let a = azimuth_degrees.to_radians();
        [5. * a.sin(), 0.3, 5. * a.cos()]
    }
    #[test]
    fn stereo_is_the_existing_pan_law() {
        for p in [[3., 0., 4.], [-2., 1., -1.], [0., 0., 0.]] {
            let g = Layout::Stereo.gains(p);
            assert_eq!(g[..2], crate::audio_mix::pan_gains(p).map(|v| v * CENTRE_GAIN));
            assert!(g[2..].iter().all(|&g| g == 0.));
        }
    }
    #[test]
    fn every_layout_keeps_the_power_and_silences_the_lfe() {
        for layout in [Layout::Quad, Layout::Surround51, Layout::Surround71] {
            for degrees in (-180..=180).step_by(7) {
                let g = layout.gains(at(degrees as f32));
                assert!((power(&g) - 1.).abs() < 1e-4, "{layout:?} {degrees}: {g:?}");
                for (gain, azimuth) in g.iter().zip(layout.azimuths()) {
                    assert!(azimuth.is_some() || *gain == 0.);
                }
                assert!(g[layout.channels()..].iter().all(|&g| g == 0.));
            }
            assert!((power(&layout.gains([0.; 3])) - 1.).abs() < 1e-4);
        }
    }
    #[test]
    fn a_voice_on_a_speaker_plays_from_that_speaker_only() {
        for layout in [Layout::Quad, Layout::Surround51, Layout::Surround71] {
            for (channel, azimuth) in layout.azimuths().iter().enumerate() {
                let Some(azimuth) = azimuth else { continue };
                let g = layout.gains(at(*azimuth));
                assert!((g[channel] - 1.).abs() < 1e-3, "{layout:?} {azimuth}: {g:?}");
            }
        }
        // 5.1: straight behind is between the two surrounds; hard left between FL and BL.
        let g = Layout::Surround51.gains(at(180.));
        assert!((g[4] - g[5]).abs() < 1e-4 && g[4] > 0.65);
        let g = Layout::Surround51.gains(at(-90.));
        assert!(g[0] > 0. && g[4] > 0. && g[1] == 0. && g[5] == 0. && g[2] == 0.);
    }
    #[test]
    fn a_centred_voice_is_3_db_down_on_each_front_speaker_as_in_the_original() {
        // §44: the original's Generic Software device, a relative source straight ahead.
        let g = Layout::Stereo.gains([0., 0., 1.]);
        for v in &g[..2] {
            assert!((20. * v.log10() + 3.01).abs() < 0.02, "{g:?}");
        }
        // Power 1 on the centre speaker; the headphone mode's renderer halves the power of
        // its front speaker into the two ears (binaural.rs), so each ear is 3 dB down too.
        let g = Layout::Surround51.gains([0., 0., 1.]);
        assert!((g[2] - 1.).abs() < 1e-4, "{g:?}");
        let g = Layout::Binaural.gains([0., 0., 1.]);
        assert!((g[crate::binaural::FRONT] - 1.).abs() < 1e-4, "{g:?}");
    }
    #[test]
    fn device_channel_counts_pick_a_layout() {
        assert_eq!(Layout::from_channels(1), Layout::Stereo);
        assert_eq!(Layout::from_channels(2).channels(), 2);
        assert_eq!(Layout::from_channels(4).channels(), 4);
        assert_eq!(Layout::from_channels(6).channels(), 6);
        assert_eq!(Layout::from_channels(8).channels(), 8);
    }
}
