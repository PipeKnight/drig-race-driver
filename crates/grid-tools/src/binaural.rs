//! Optional binaural headphone rendering, "3D headphones (HRTF)" (FIDELITY_BACKLOG row 142
//! item 5, docs/AUDIO_RESEARCH.md §43). Off by default: the original's Generic Software
//! device pans to plain stereo and the default mix stays that way.
//!
//! The 3D voices pan to 24 fixed virtual speakers in three rings ([`gains`]): 12 at ear
//! height every 30°, 6 at +45° and 6 at −45° (every 60°, from straight ahead). [`Renderer`] turns those channels into two
//! ear signals, once for the whole mix, so its cost does not grow with the voice count.
//! Each virtual speaker has a fixed head model, built from the structural-model literature
//! with own constants, no measured HRIR data [I]:
//! - interaural time difference, Woodworth's spherical head (radius 8.75 cm), on the far ear;
//! - head shadow per ear, a first-order shelf from +6 dB facing the speaker to −20 dB at 150°
//!   from the ear axis (the Brown–Duda form);
//! - pinna notch, −10 dB, from 5.5 kHz below to 10.5 kHz above ear height;
//! - directional bands (Blauert): +3 dB around 3.5 kHz in front, a −6 dB treble shelf behind,
//!   +5 dB around 8 kHz above and a −4 dB treble shelf below.
//!
//! A voice at its virtual speaker sounds as that speaker; between two speakers it is panned
//! linearly (the gains sum to a constant), so a source between two speakers of different delay
//! is slightly coloured (the usual virtual-speaker trade-off). Linear, not equal-power: two
//! neighbouring speakers' chains are nearly identical below about 1 kHz (the interaural delays
//! differ by a fraction of a period), so their outputs add as amplitudes there, and an
//! equal-power pan lifted the bass of a voice between speakers by up to 3 dB and made a moving
//! voice swell and dip (docs/AUDIO_RESEARCH.md §49). A voice straight ahead is as loud at each
//! ear as the stereo centre.
use crate::audio_mix::flush;
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, SQRT_2, TAU};

/// Virtual speakers.
pub const CHANNELS: usize = 24;

/// A virtual speaker's direction in degrees: azimuth clockwise from straight ahead (right
/// positive), elevation up positive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speaker {
    pub azimuth: f32,
    pub elevation: f32,
}
const fn sp(azimuth: f32, elevation: f32) -> Speaker {
    Speaker { azimuth, elevation }
}

/// The rings' elevation, degrees.
pub const RING_ELEVATION: f32 = 45.;

/// Ear height every 30° (left/right pairs, then front and back), the upper and the lower ring.
pub const SPEAKERS: [Speaker; CHANNELS] = [
    sp(-30., 0.),
    sp(30., 0.),
    sp(-60., 0.),
    sp(60., 0.),
    sp(-90., 0.),
    sp(90., 0.),
    sp(-120., 0.),
    sp(120., 0.),
    sp(-150., 0.),
    sp(150., 0.),
    sp(0., 0.),
    sp(180., 0.),
    sp(0., RING_ELEVATION),
    sp(60., RING_ELEVATION),
    sp(120., RING_ELEVATION),
    sp(180., RING_ELEVATION),
    sp(-120., RING_ELEVATION),
    sp(-60., RING_ELEVATION),
    sp(0., -RING_ELEVATION),
    sp(60., -RING_ELEVATION),
    sp(120., -RING_ELEVATION),
    sp(180., -RING_ELEVATION),
    sp(-120., -RING_ELEVATION),
    sp(-60., -RING_ELEVATION),
];
/// Straight ahead.
pub const FRONT: usize = 10;
// Each ring's speakers in increasing azimuth from 0° (clockwise).
const MIDDLE: [usize; 12] = [10, 1, 3, 5, 7, 9, 11, 8, 6, 4, 2, 0];
const UPPER: [usize; 6] = [12, 13, 14, 15, 16, 17];
const LOWER: [usize; 6] = [18, 19, 20, 21, 22, 23];

/// Each virtual speaker's horizontal azimuth (the `speaker_pan::Layout` form).
pub const AZIMUTHS: [Option<f32>; CHANNELS] = {
    let mut out = [None; CHANNELS];
    let mut i = 0;
    while i < CHANNELS {
        out[i] = Some(SPEAKERS[i].azimuth);
        i += 1;
    }
    out
};

/// Pans linearly between the two neighbours of `azimuth` on `ring`, the two gains summing to
/// `weight`.
fn ring(out: &mut [f32; CHANNELS], ring: &[usize], azimuth: f32, weight: f32) {
    let wrap = |d: f32| d.rem_euclid(360.);
    for k in 0..ring.len() {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        let from = wrap(SPEAKERS[a].azimuth);
        let span = wrap(SPEAKERS[b].azimuth - SPEAKERS[a].azimuth);
        let into = wrap(azimuth - from);
        if into <= span {
            let u = into / span;
            out[a] += weight * (1. - u);
            out[b] += weight * u;
            return;
        }
    }
}

/// The virtual-speaker gains of a voice at `listener` (listener space: x right, y up, z
/// ahead). The voice pans on the ear-height ring and, by its elevation, linearly towards the
/// upper or lower ring (fully on it from ±45°). The gains sum to √2: on a single speaker that
/// is the stereo centre's total power 2. A voice at the listener plays from straight ahead.
pub fn gains(listener: [f32; 3]) -> [f32; CHANNELS] {
    let mut out = [0.; CHANNELS];
    let [x, y, z] = listener;
    let horizontal = x.hypot(z);
    if !listener.iter().all(|v| v.is_finite()) || horizontal.hypot(y) < 1e-3 {
        out[FRONT] = SQRT_2;
        return out;
    }
    let azimuth = x.atan2(z).to_degrees();
    let elevation = y.atan2(horizontal).to_degrees();
    let s = (elevation.abs() / RING_ELEVATION).min(1.);
    if s < 1. {
        ring(&mut out, &MIDDLE, azimuth, SQRT_2 * (1. - s));
    }
    if s > 0. {
        ring(&mut out, if elevation > 0. { &UPPER } else { &LOWER }, azimuth, SQRT_2 * s);
    }
    // A rounding residue would wake a whole speaker chain for nothing.
    out.map(|g| if g.abs() < 1e-6 { 0. } else { g })
}

/// Head radius (m) and speed of sound (m/s) of the spherical head.
pub const HEAD_RADIUS: f32 = 0.0875;
pub const SPEED_OF_SOUND: f32 = 343.;

/// Woodworth's interaural time difference (s) of a direction `lateral` radians off the
/// median plane.
pub fn itd(lateral: f32) -> f32 {
    let lateral = lateral.abs().min(FRAC_PI_2);
    HEAD_RADIUS / SPEED_OF_SOUND * (lateral + lateral.sin())
}

/// The head shadow's high-frequency gain at an ear `incidence` degrees from its axis (0:
/// the ear faces the source): 2 (+6 dB) facing, 0.1 (−20 dB) at 150°, rising again to 0.28
/// directly opposite (the bright spot).
pub fn shadow_gain(incidence: f32) -> f32 {
    const MIN: f32 = 0.1;
    const MIN_ANGLE: f32 = 150.;
    (1. + MIN / 2.) + (1. - MIN / 2.) * (incidence.clamp(0., 180.) / MIN_ANGLE * 180.).to_radians().cos()
}

/// A biquad (transposed direct form II).
#[derive(Clone, Copy, Debug)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    s: [f32; 2],
}
impl Biquad {
    fn new(b: [f32; 3], a: [f32; 3]) -> Self {
        Self { b: b.map(|v| v / a[0]), a: [a[1] / a[0], a[2] / a[0]], s: [0.; 2] }
    }
    /// Audio EQ Cookbook peaking filter.
    fn peaking(rate: f32, hz: f32, q: f32, db: f32) -> Self {
        let w = TAU * (hz / rate).min(0.49);
        let (sin, cos) = w.sin_cos();
        let a = 10f32.powf(db / 40.);
        let alpha = sin / (2. * q);
        Self::new([1. + alpha * a, -2. * cos, 1. - alpha * a], [1. + alpha / a, -2. * cos, 1. - alpha / a])
    }
    /// Audio EQ Cookbook high shelf, slope 1.
    fn high_shelf(rate: f32, hz: f32, db: f32) -> Self {
        let w = TAU * (hz / rate).min(0.49);
        let (sin, cos) = w.sin_cos();
        let a = 10f32.powf(db / 40.);
        let s = 2. * a.sqrt() * sin / 2. * SQRT_2;
        Self::new(
            [a * ((a + 1.) + (a - 1.) * cos + s), -2. * a * ((a - 1.) + (a + 1.) * cos), a * ((a + 1.) + (a - 1.) * cos - s)],
            [(a + 1.) - (a - 1.) * cos + s, 2. * ((a - 1.) - (a + 1.) * cos), (a + 1.) - (a - 1.) * cos - s],
        )
    }
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.s[0];
        self.s[0] = flush(self.b[1] * x - self.a[0] * y + self.s[1]);
        self.s[1] = flush(self.b[2] * x - self.a[1] * y);
        y
    }
}

/// The head shadow: (1 + α·τ·s)/(1 + τ·s) with τ = a/(2c) (corner about 1.25 kHz), by the
/// bilinear transform. Gain 1 at low frequencies, α at high ones.
#[derive(Clone, Copy, Debug)]
struct Shadow {
    b: [f32; 2],
    a: f32,
    s: f32,
}
impl Shadow {
    fn new(rate: f32, alpha: f32) -> Self {
        let k = 2. * rate * HEAD_RADIUS / (2. * SPEED_OF_SOUND);
        let a0 = 1. + k;
        Self { b: [(1. + alpha * k) / a0, (1. - alpha * k) / a0], a: (1. - k) / a0, s: 0. }
    }
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.s;
        self.s = self.b[1] * x - self.a * y;
        y
    }
}

/// Delay line length (frames); the largest interaural delay is 0.66 ms (32 frames at 48 kHz).
const DELAY: usize = 128;
/// Silent frames after which a virtual speaker's filters have rung out and it is skipped.
const IDLE: u32 = 1024;

#[derive(Clone, Debug)]
struct Chain {
    /// The direction's spectral cues (shared by both ears).
    bands: Vec<Biquad>,
    /// Per ear (left, right): the head shadow and the delay in frames.
    shadow: [Shadow; 2],
    delay: [f32; 2],
    line: [f32; DELAY],
    at: usize,
    silent: u32,
}
impl Chain {
    fn new(speaker: Speaker, rate: f32) -> Self {
        let (az, el) = (speaker.azimuth.to_radians(), speaker.elevation.to_radians());
        let u = [az.sin() * el.cos(), el.sin(), az.cos() * el.cos()];
        let front = u[2].max(0.);
        let back = (-u[2]).max(0.);
        let up = u[1].max(0.);
        let down = (-u[1]).max(0.);
        let mut bands = Vec::new();
        if front > 0.01 {
            bands.push(Biquad::peaking(rate, 3500., 1., 3. * front));
        }
        if back > 0.01 {
            bands.push(Biquad::high_shelf(rate, 5000., -6. * back));
        }
        let notch = 8000. + 2500. * (speaker.elevation / RING_ELEVATION).clamp(-1., 1.);
        bands.push(Biquad::peaking(rate, notch, 2.5, -10.));
        if up > 0.01 {
            bands.push(Biquad::peaking(rate, 8000., 2., 5. * up));
        }
        if down > 0.01 {
            bands.push(Biquad::high_shelf(rate, 6000., -4. * down));
        }
        let incidence = |axis: f32| (u[0] * axis).clamp(-1., 1.).acos().to_degrees();
        let shadow = [Shadow::new(rate, shadow_gain(incidence(-1.))), Shadow::new(rate, shadow_gain(incidence(1.)))];
        let lag = itd(u[0].clamp(-1., 1.).asin()) * rate;
        // The far ear hears it later: the left one for a source on the right.
        let delay = if u[0] > 0. { [lag, 0.] } else { [0., lag] };
        Self { bands, shadow, delay, line: [0.; DELAY], at: 0, silent: IDLE }
    }
    fn tap(&self, delay: f32) -> f32 {
        let whole = delay.floor();
        let frac = delay - whole;
        let i = (self.at + DELAY - whole as usize) % DELAY;
        let j = (i + DELAY - 1) % DELAY;
        self.line[i] * (1. - frac) + self.line[j] * frac
    }
}

/// Renders the virtual speakers' channels to the two ears.
#[derive(Clone, Debug)]
pub struct Renderer {
    chains: Vec<Chain>,
}
impl Renderer {
    pub fn new(rate: f32) -> Self {
        Self { chains: SPEAKERS.iter().map(|&s| Chain::new(s, rate)).collect() }
    }
    /// One frame of virtual-speaker values (the first [`CHANNELS`]) to (left, right).
    pub fn process(&mut self, frame: &[f32]) -> [f32; 2] {
        let mut out = [0.; 2];
        for (chain, &x) in self.chains.iter_mut().zip(frame) {
            // A tail under −200 dBFS counts as silence, so a speaker rings out.
            let x = if x.is_finite() { flush(x) } else { 0. };
            if x == 0. {
                if chain.silent >= IDLE {
                    continue;
                }
                chain.silent += 1;
                if chain.silent == IDLE {
                    // Rung out: clear the state so a later start is clean.
                    chain.line = [0.; DELAY];
                    for band in &mut chain.bands {
                        band.s = [0.; 2];
                    }
                    for shadow in &mut chain.shadow {
                        shadow.s = 0.;
                    }
                    continue;
                }
            } else {
                chain.silent = 0;
            }
            let mut v = x;
            for band in &mut chain.bands {
                v = band.process(v);
            }
            chain.at = (chain.at + 1) % DELAY;
            chain.line[chain.at] = v;
            for (ear, value) in out.iter_mut().enumerate() {
                let tapped = chain.tap(chain.delay[ear]);
                *value += chain.shadow[ear].process(tapped);
            }
        }
        out.map(|v| v * FRAC_1_SQRT_2)
    }
    /// Virtual speakers currently rendered (not rung out).
    pub fn active(&self) -> usize {
        self.chains.iter().filter(|c| c.silent < IDLE).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48000.;

    #[test]
    fn a_filtered_tail_lets_the_speakers_ring_out() {
        // Owner listen test 3 (row 177): a voice's low-pass tail on every virtual speaker
        // kept them all rendered, on subnormal floats, long after the voice was silent.
        let mut filters = [crate::audio_mix::Lowpass::default(); CHANNELS];
        filters.iter_mut().for_each(|f| f.set(0.22, RATE));
        let mut renderer = Renderer::new(RATE);
        let mut out = [1f32; 2];
        for n in 0..48_000 {
            let x = if n == 0 { 1. } else { 0. };
            let frame: Vec<f32> = filters.iter_mut().map(|f| f.process(x)).collect();
            out = renderer.process(&frame);
        }
        assert_eq!((renderer.active(), out), (0, [0.; 2]));
        // Input under -200 dBFS is silence too.
        renderer.process(&[0.5; CHANNELS]);
        for _ in 0..2 * IDLE {
            out = renderer.process(&[1e-40; CHANNELS]);
        }
        assert_eq!((renderer.active(), out), (0, [0.; 2]));
    }

    /// Each ear's impulse response to a voice in `direction`.
    fn response(direction: [f32; 3]) -> [Vec<f32>; 2] {
        let g = gains(direction);
        let mut renderer = Renderer::new(RATE);
        let mut ears = [Vec::new(), Vec::new()];
        for n in 0..1024 {
            let frame: Vec<f32> = g.iter().map(|v| if n == 0 { *v } else { 0. }).collect();
            let [l, r] = renderer.process(&frame);
            ears[0].push(l);
            ears[1].push(r);
        }
        ears
    }
    /// Magnitude (dB) of an impulse response at `hz`.
    fn db(h: &[f32], hz: f32) -> f32 {
        let w = TAU * hz / RATE;
        let (re, im) = h.iter().enumerate().fold((0., 0.), |(re, im), (n, v)| {
            (re + v * (w * n as f32).cos(), im - v * (w * n as f32).sin())
        });
        20. * f32::hypot(re, im).log10()
    }
    /// Mean level (dB) over a band, from a few points.
    fn band(h: &[f32], from: f32, to: f32) -> f32 {
        let points: Vec<f32> = (0..16).map(|k| db(h, from * (to / from).powf(k as f32 / 15.))).collect();
        points.iter().sum::<f32>() / points.len() as f32
    }
    fn dir(azimuth: f32, elevation: f32) -> [f32; 3] {
        let (a, e) = (azimuth.to_radians(), elevation.to_radians());
        [a.sin() * e.cos(), e.sin(), a.cos() * e.cos()]
    }
    fn first(h: &[f32]) -> usize {
        let peak = h.iter().fold(0f32, |m, v| m.max(v.abs()));
        h.iter().position(|v| v.abs() > 0.3 * peak).unwrap()
    }

    #[test]
    fn gains_sum_to_root_two_and_use_the_rings() {
        for azimuth in (0..360).step_by(7) {
            for elevation in [-80., -45., -20., 0., 10., 30., 45., 70.] {
                let g = gains(dir(azimuth as f32, elevation));
                let sum: f32 = g.iter().sum();
                assert!((sum - SQRT_2).abs() < 1e-4, "{azimuth} {elevation}: {sum}");
                assert!(g.iter().all(|v| *v >= 0.));
            }
        }
        // On a speaker: that speaker only.
        let g = gains(dir(90., 0.));
        assert!((g[5] - SQRT_2).abs() < 1e-5 && g.iter().filter(|v| v.abs() > 1e-5).count() == 1);
        // Above the ring: the upper ring only; ear height: the middle ring only.
        assert!(gains(dir(45., 60.))[12..18].iter().any(|v| *v > 1.));
        assert!(gains(dir(20., 0.))[12..].iter().all(|v| *v == 0.));
        assert!((gains(dir(-120., -45.))[22] - SQRT_2).abs() < 1e-5);
        // At the listener: straight ahead.
        assert_eq!(gains([0.; 3])[FRONT], SQRT_2);
    }

    #[test]
    fn a_voice_on_the_right_reaches_the_right_ear_first_and_brighter() {
        let [l, r] = response(dir(90., 0.));
        let lag = first(&l) as f32 - first(&r) as f32;
        let expected = itd(FRAC_PI_2) * RATE;
        assert!((lag - expected).abs() <= 2., "lag {lag} expected {expected}");
        // Bass about equal, treble much louder at the near ear.
        assert!((band(&r, 100., 300.) - band(&l, 100., 300.)).abs() < 1.5);
        assert!(band(&r, 4000., 12000.) - band(&l, 4000., 12000.) > 12.);
        // Mirror image.
        let [l2, r2] = response(dir(-90., 0.));
        assert!(first(&r2) > first(&l2) && band(&l2, 4000., 12000.) > band(&r2, 4000., 12000.) + 12.);
    }

    #[test]
    fn front_and_back_differ_in_the_treble_not_in_the_bass() {
        for azimuth in [0., 30., -30.] {
            let front = response(dir(azimuth, 0.));
            let back = response(dir(180. - azimuth, 0.));
            for ear in 0..2 {
                let bass = band(&front[ear], 100., 400.) - band(&back[ear], 100., 400.);
                let treble = band(&front[ear], 3000., 9000.) - band(&back[ear], 3000., 9000.);
                println!("front/back {azimuth} ear {ear}: bass {bass:.2} treble {treble:.2}");
                assert!(bass.abs() < 1., "{azimuth} ear {ear}: bass {bass}");
                assert!(treble > 4., "{azimuth} ear {ear}: treble {treble}");
            }
        }
    }

    #[test]
    fn elevation_moves_the_pinna_notch_and_lifts_the_8k_band() {
        let notch = |h: &[f32]| {
            let mut best = (0., f32::INFINITY);
            let mut hz = 4000.;
            while hz < 13000. {
                let d = db(h, hz);
                if d < best.1 {
                    best = (hz, d);
                }
                hz *= 1.02;
            }
            best.0
        };
        let level = response(dir(0., 0.));
        let up = response(dir(0., 60.));
        let down = response(dir(0., -60.));
        let (n_level, n_up, n_down) = (notch(&level[0]), notch(&up[0]), notch(&down[0]));
        assert!(n_down < n_level - 1000. && n_up > n_level + 1000., "{n_down} {n_level} {n_up}");
        assert!(band(&up[0], 7000., 9000.) - band(&level[0], 7000., 9000.) > 2.);
        // Symmetric head: both ears equal straight ahead and overhead.
        assert!((band(&up[0], 200., 10000.) - band(&up[1], 200., 10000.)).abs() < 0.1);
    }

    #[test]
    fn a_frontal_voice_is_as_loud_as_the_stereo_centre() {
        // The stereo centre puts gain 1 on each ear; the binaural front voice keeps the bass
        // and mid range at 1 (within the cue bands' ±3 dB).
        let [l, r] = response(dir(0., 0.));
        for h in [&l, &r] {
            assert!(db(h, 200.).abs() < 0.5, "{}", db(h, 200.));
            assert!(band(h, 100., 2000.).abs() < 1.5);
        }
    }

    #[test]
    fn idle_speakers_are_skipped_and_restart_clean() {
        let mut renderer = Renderer::new(RATE);
        let g = gains(dir(90., 0.));
        renderer.process(&g);
        assert_eq!(renderer.active(), 1);
        for _ in 0..IDLE {
            renderer.process(&[0.; CHANNELS]);
        }
        assert_eq!(renderer.active(), 0);
        let again = renderer.process(&g);
        let mut fresh = Renderer::new(RATE);
        assert_eq!(again, fresh.process(&g));
    }

    /// CPU cost of the renderer, printed as `binaural_cost` lines (docs/AUDIO_RESEARCH.md
    /// §43): one voice ahead (two speakers rendered) and every speaker busy (a pack all
    /// around). Timing needs the release profile; the bound only catches gross regressions.
    /// Owner listen test 3 (row 177): a cockpit-filtered voice that went silent. Its
    /// `audio_mix::Lowpass` tail, fed to the virtual speakers, against true silence.
    #[test]
    #[ignore = "timing: run in release with --ignored --nocapture"]
    fn subnormal_tail_cost() {
        let mut lp = crate::audio_mix::Lowpass::default();
        lp.set(0.22, RATE);
        lp.process(1.);
        let tail = (0..48_000).map(|_| lp.process(0.)).last().unwrap();
        println!("subnormal_tail version=1 lowpass_tail={tail:e} subnormal={}", tail != 0. && !tail.is_normal());
        let frames = 96_000;
        for (name, x) in [("silence", 0f32), ("lowpass_tail", tail), ("tiny_normal", 1e-30)] {
            let g = gains(dir(15., 0.));
            let mut renderer = Renderer::new(RATE);
            let mut frame = [0f32; CHANNELS];
            for (v, w) in frame.iter_mut().zip(g) {
                *v = x * w;
            }
            // Wake every chain once, as a pack all around does, then the tail.
            renderer.process(&[0.2; CHANNELS]);
            let mut sum = 0f32;
            let start = std::time::Instant::now();
            for _ in 0..frames {
                let [l, r] = renderer.process(std::hint::black_box(&frame));
                sum += l + r;
            }
            let ns = start.elapsed().as_nanos() as f64 / frames as f64;
            println!(
                "subnormal_tail version=1 case={name} rendered={} ns_per_frame={ns:.1} core_percent_at_48k={:.2} sum={sum:e}",
                renderer.active(),
                ns * 48_000. / 1e7
            );
        }
    }

    #[test]
    #[ignore = "timing: run in release, e.g. `cargo test --release -p grid-tools binaural_cost -- --ignored --nocapture`"]
    fn binaural_cost() {
        let frames = 480_000;
        let mut worst = 0f64;
        // A voice 15 degrees right of ahead feeds two speakers; a pack all around feeds all.
        for (name, weights) in [("one_voice", gains(dir(15., 0.))), ("all_speakers", [0.2; CHANNELS])] {
            let mut renderer = Renderer::new(RATE);
            let mut frame = [0f32; CHANNELS];
            let mut sum = 0f32;
            let start = std::time::Instant::now();
            for i in 0..frames {
                let x = ((i % 97) as f32 / 97. - 0.5) * 0.5;
                for (v, w) in frame.iter_mut().zip(weights) {
                    *v = x * w;
                }
                let [l, r] = renderer.process(std::hint::black_box(&frame));
                sum += l + r;
            }
            let ns = start.elapsed().as_nanos() as f64 / frames as f64;
            assert!(sum.is_finite());
            println!(
                "binaural_cost version=1 case={name} rendered={} ns_per_frame={ns:.1} core_percent_at_48k={:.2}",
                renderer.active(),
                ns * 48_000. / 1e7
            );
            worst = worst.max(ns);
        }
        assert!(worst < 20_000., "{worst} ns per frame");
    }

    /// The recorded check (docs/AUDIO_RESEARCH.md §43): an engine-like voice (a 110 Hz saw
    /// plus noise) circles the listener once at ear height, clockwise from straight ahead.
    /// Per 30° sector the louder ear follows the side, and the treble share is higher in
    /// front than behind. `GRID_BINAURAL_CIRCLE=FILE.wav` also writes the render (16-bit
    /// stereo, 48 kHz) to listen to.
    #[test]
    fn a_voice_circling_the_listener_turns_through_both_ears() {
        let n = (RATE * 6.) as usize;
        let mut renderer = Renderer::new(RATE);
        let mut out = Vec::with_capacity(n * 2);
        let (mut noise, mut phase) = (0x1234_5678u32, 0f32);
        for i in 0..n {
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            phase = (phase + 110. / RATE).fract();
            let x = 0.3 * (phase - 0.5) + 0.1 * (noise as f32 / u32::MAX as f32 - 0.5);
            let g = gains(dir(360. * i as f32 / n as f32, 0.));
            out.extend(renderer.process(&g.map(|g| g * x)));
        }
        // Per sector: the right-minus-left treble level (dB; the bass of a 110 Hz saw is
        // hardly shadowed, as on a real head) and the treble share in the total (dB). Treble is
        // the second difference (a +12 dB/octave tilt).
        let per = n / 12;
        let mut rows = Vec::new();
        for sector in 0..12 {
            let frames = &out[sector * per * 2..(sector + 1) * per * 2];
            let (mut e, mut t) = ([0f64; 2], [0f64; 2]);
            for ear in 0..2 {
                let x: Vec<f32> = frames.iter().skip(ear).step_by(2).copied().collect();
                for w in x.windows(3) {
                    e[ear] += f64::from(w[1] * w[1]);
                    let d = w[2] - 2. * w[1] + w[0];
                    t[ear] += f64::from(d * d);
                }
            }
            let ild = 10. * (t[1] / t[0]).log10();
            let treble = 10. * ((t[0] + t[1]) / (e[0] + e[1])).log10();
            let azimuth = 30. * sector as f32 + 15.;
            println!("binaural_circle version=1 azimuth={azimuth} ild_db={ild:.2} treble_db={treble:.2}");
            rows.push((azimuth, ild, treble));
        }
        for &(azimuth, ild, _) in &rows {
            let side = azimuth.to_radians().sin();
            if side.abs() > 0.4 {
                assert!(ild * f64::from(side) > 3., "azimuth {azimuth}: {ild} dB");
            }
        }
        // Front: sectors at 15 and 345 degrees; back: 165 and 195.
        let front = (rows[0].2 + rows[11].2) / 2.;
        let back = (rows[5].2 + rows[6].2) / 2.;
        assert!(front - back > 2., "front {front} dB, back {back} dB");
        if let Ok(path) = std::env::var("GRID_BINAURAL_CIRCLE") {
            let samples: Vec<u8> = out
                .iter()
                .flat_map(|v| ((v.clamp(-1., 1.) * 32767.).round() as i16).to_le_bytes())
                .collect();
            let mut wav = Vec::with_capacity(44 + samples.len());
            wav.extend_from_slice(b"RIFF");
            wav.extend_from_slice(&(36 + samples.len() as u32).to_le_bytes());
            wav.extend_from_slice(b"WAVEfmt ");
            for v in [16u32, 1 | 2 << 16, RATE as u32, RATE as u32 * 4, 4 | 16 << 16] {
                wav.extend_from_slice(&v.to_le_bytes());
            }
            wav.extend_from_slice(b"data");
            wav.extend_from_slice(&(samples.len() as u32).to_le_bytes());
            wav.extend_from_slice(&samples);
            std::fs::write(&path, wav).unwrap();
            println!("binaural_circle version=1 written={path}");
        }
    }
}
