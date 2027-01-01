//! Bink sound with a cosine transform, the kind every film of the game has.
//!
//! Ported from FFmpeg `libavcodec/binkaudio.c` (af0e760d, 28 December 2026), Copyright (c) 2007-2011
//! Peter Ross, (c) 2009 Daniel Verkamp, LGPL-2.1-or-later. Changed: Rust, one track per decoder, the
//! cosine transform written out here, no Fourier variant and no version b.
//! Notice: LICENSES/FFmpeg-Bink-LGPL-2.1-NOTICE.txt.
use super::{Error, Result, Track, bits::Bits};
use std::f64::consts::PI;

/// Upper edges of the bands, Hz (FFmpeg `libavcodec/wma_freqs.c`).
const BANDS: [u32; 25] = [
    100, 200, 300, 400, 510, 630, 770, 920, 1080, 1270, 1480, 1720, 2000, 2320, 2700, 3150, 3700, 4400, 5300, 6400,
    7700, 9500, 12000, 15500, 24500,
];
/// Lengths of the runs of coefficients with one width, in eights.
const RUNS: [usize; 16] = [2, 3, 4, 5, 6, 8, 9, 10, 11, 12, 13, 14, 15, 16, 32, 64];

pub struct Audio {
    channels: usize,
    /// Samples of a block, and how many of them fade into the next one.
    len: usize,
    overlap: usize,
    root: f32,
    quant: [f32; 96],
    bands: Vec<usize>,
    first: bool,
    /// Per channel: the block, then the end of the one before.
    blocks: Vec<Vec<f32>>,
    previous: Vec<Vec<f32>>,
    transform: Cosine,
}

impl Audio {
    pub fn new(track: &Track) -> Result<Self> {
        if !track.cosine {
            return Err(Error("sound with a Fourier transform is not supported"));
        }
        let len = match track.rate {
            0 => return Err(Error("sound without a rate")),
            1..22050 => 512,
            22050..44100 => 1024,
            _ => 2048,
        };
        let half = track.rate.div_ceil(2);
        let count = 1 + BANDS[..24].iter().take_while(|&&f| f < half).count();
        let mut bands = vec![2];
        bands.extend(BANDS[..count - 1].iter().map(|&f| (f as usize * len / half as usize) & !1));
        bands.push(len);
        let root = (len as f64).sqrt() as f32 / 32768.;
        let channels = usize::from(track.channels);
        Ok(Self {
            channels,
            len,
            overlap: len / 16,
            root,
            quant: std::array::from_fn(|i| (i as f32 * 0.152_891_65).exp() * root),
            bands,
            first: true,
            blocks: vec![vec![0.; len]; channels],
            previous: vec![vec![0.; len / 16]; channels],
            transform: Cosine::new(len),
        })
    }

    /// Appends the sound of one packet to `out`, the channels interleaved.
    pub fn decode(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<()> {
        // The first word is the length of the sound.
        let mut bits = Bits::new(packet);
        bits.skip(32);
        while bits.left() > 0 {
            self.block(&mut bits)?;
            bits.align();
            for i in 0..self.len - self.overlap {
                out.extend(self.blocks.iter().map(|b| b[i]));
            }
        }
        Ok(())
    }

    fn block(&mut self, bits: &mut Bits) -> Result<()> {
        bits.skip(2);
        for block in &mut self.blocks {
            if bits.left() < 58 {
                return Err(Error("a sound block is cut short"));
            }
            block[0] = float(bits) * self.root;
            block[1] = float(bits) * self.root;
            let bands = &self.bands;
            if bits.left() < (bands.len() as isize - 1) * 8 {
                return Err(Error("a sound block is cut short"));
            }
            let mut quant = [0.; 25];
            for q in &mut quant[..bands.len() - 1] {
                *q = self.quant[(bits.get(8) as usize).min(95)];
            }
            let (mut k, mut q, mut i) = (0, quant[0], 2);
            while i < self.len {
                let run = if bits.bit() { RUNS[bits.get(4) as usize] } else { 1 };
                let end = (i + run * 8).min(self.len);
                let width = bits.get(4);
                if width == 0 {
                    block[i..end].fill(0.);
                    i = end;
                    while bands[k] < i {
                        q = quant[k];
                        k += 1;
                    }
                    continue;
                }
                for (i, value) in block.iter_mut().enumerate().take(end).skip(i) {
                    if bands[k] == i {
                        q = quant[k];
                        k += 1;
                    }
                    let level = bits.get(width);
                    *value = match level {
                        0 => 0.,
                        _ if bits.bit() => -q * level as f32,
                        _ => q * level as f32,
                    };
                }
                i = end;
            }
            self.transform.run(block);
        }
        // The start of a block fades in over the end of the one before.
        let count = self.overlap * self.channels;
        for (channel, (block, previous)) in self.blocks.iter_mut().zip(&mut self.previous).enumerate() {
            if !self.first {
                for (i, (new, old)) in block.iter_mut().zip(previous.iter()).enumerate() {
                    let j = channel + i * self.channels;
                    *new = (old * (count - j) as f32 + *new * j as f32) / count as f32;
                }
            }
            previous.copy_from_slice(&block[self.len - self.overlap..]);
        }
        self.first = false;
        Ok(())
    }
}

fn float(bits: &mut Bits) -> f32 {
    let power = bits.get(5) as i32;
    let value = (f64::from(bits.get(23)) * f64::from(power - 23).exp2()) as f32;
    if bits.bit() { -value } else { value }
}

/// `x[n] = (2 c[0] / 2 + sum of c[k] cos(pi k (2 n + 1) / 2 N)) * 2 / N`, by a complex transform of
/// twice the length. That is far more than needed and still a thousandth of a core.
struct Cosine {
    twiddle: Vec<[f32; 2]>,
    shift: Vec<[f32; 2]>,
    order: Vec<u32>,
    work: Vec<[f32; 2]>,
}

fn mul(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]]
}

impl Cosine {
    fn new(n: usize) -> Self {
        let size = 2 * n;
        let turn = |x: f64| [x.cos() as f32, x.sin() as f32];
        let bits = size.trailing_zeros();
        Self {
            twiddle: (0..n).map(|k| turn(PI * k as f64 / n as f64)).collect(),
            shift: (0..n).map(|k| turn(PI * k as f64 / size as f64)).collect(),
            order: (0..size as u32).map(|i| i.reverse_bits() >> (32 - bits)).collect(),
            work: vec![[0.; 2]; size],
        }
    }

    fn run(&mut self, values: &mut [f32]) {
        let (n, size) = (values.len(), self.work.len());
        let scale = 2. / n as f32;
        self.work.fill([0.; 2]);
        for (k, &value) in values.iter().enumerate() {
            let value = value * scale;
            self.work[self.order[k] as usize] = self.shift[k].map(|x| x * value);
        }
        let mut half = 1;
        while half < size {
            let step = n / half;
            for part in self.work.chunks_exact_mut(2 * half) {
                let (a, b) = part.split_at_mut(half);
                for (k, (a, b)) in a.iter_mut().zip(b).enumerate() {
                    let t = mul(*b, self.twiddle[k * step]);
                    *b = [a[0] - t[0], a[1] - t[1]];
                    *a = [a[0] + t[0], a[1] + t[1]];
                }
            }
            half *= 2;
        }
        for (value, work) in values.iter_mut().zip(&self.work) {
            *value = work[0];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fast_cosine_transform_is_the_plain_sum() {
        let n = 64;
        let input: Vec<f32> = (0..n).map(|i| ((i * 37 + 11) % 29) as f32 - 14.).collect();
        let mut fast = input.clone();
        Cosine::new(n).run(&mut fast);
        for (i, fast) in fast.iter().enumerate() {
            let sum: f64 = (input.iter().enumerate())
                .map(|(k, &c)| f64::from(c) * (PI * k as f64 * (2 * i + 1) as f64 / (2 * n) as f64).cos())
                .sum();
            assert!((f64::from(*fast) - sum * 2. / n as f64).abs() < 1e-4, "{i}");
        }
    }

    #[test]
    fn cut_and_random_packets_end_without_a_panic() {
        let track = Track { rate: 48000, channels: 2, cosine: true, id: 0 };
        let mut audio = Audio::new(&track).unwrap();
        assert_eq!((audio.len, audio.bands.len(), audio.bands[25]), (2048, 26, 2048));
        let mut out = Vec::new();
        let mut seed = 1u32;
        for len in 0..400 {
            let packet: Vec<u8> = (0..len)
                .map(|_| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (seed >> 24) as u8
                })
                .collect();
            let _ = audio.decode(&packet, &mut out);
        }
        assert!(Audio::new(&Track { cosine: false, ..track }).is_err());
    }
}
