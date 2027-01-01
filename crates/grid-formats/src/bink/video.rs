//! Bink 1 pictures, revisions f to k (the game's films are all `BIKi`).
//!
//! Ported from FFmpeg `libavcodec/bink.c` and `binkdsp.c` (af0e760d, 28 December 2026), Copyright (c)
//! 2009 Konstantin Shishkov, (C) 2011 Peter Ross, LGPL-2.1-or-later. Changed: Rust, reads and copies
//! checked against their planes, no version b, a transparency plane is decoded and dropped.
//! Notice: LICENSES/FFmpeg-Bink-LGPL-2.1-NOTICE.txt.
use super::{
    Error, Result,
    bits::Bits,
    tables::{INTER_QUANT, INTRA_QUANT, PATTERNS, SCAN, TREE_BITS, TREE_LENS},
};
use std::sync::LazyLock;

const ALPHA: u32 = 0x0010_0000;

/// One plane of a picture, in whole blocks of 8 x 8 pixels.
#[derive(Clone, Default)]
pub struct Plane {
    pub data: Vec<u8>,
    /// Bytes from one line to the next, at least the plane's width.
    pub stride: usize,
}

impl Plane {
    fn new(width: usize, height: usize) -> Self {
        let stride = width.next_multiple_of(8);
        Self { data: vec![0; stride * height.next_multiple_of(8)], stride }
    }
}

/// Four-bit values: which fixed code, and what its leaves mean.
#[derive(Clone, Copy, Default)]
struct Tree {
    code: usize,
    symbols: [u8; 16],
}

/// Per fixed code and next seven bits: the leaf and the length of its code.
static LEAVES: LazyLock<[[(u8, u8); 128]; 16]> = LazyLock::new(|| {
    std::array::from_fn(|tree| {
        std::array::from_fn(|bits| {
            (0..16)
                .find(|&leaf| bits & ((1 << TREE_LENS[tree][leaf]) - 1) == usize::from(TREE_BITS[tree][leaf]))
                .map_or((0, 1), |leaf| (leaf as u8, TREE_LENS[tree][leaf]))
        })
    })
});

impl Tree {
    fn read(bits: &mut Bits) -> Self {
        let code = bits.get(4) as usize;
        let mut symbols = std::array::from_fn(|i| i as u8);
        if code == 0 {
        } else if bits.bit() {
            // Some symbols by name, the others in order.
            let named = bits.get(3) as usize + 1;
            let mut seen = [false; 16];
            for symbol in &mut symbols[..named] {
                *symbol = bits.get(4) as u8;
                seen[usize::from(*symbol)] = true;
            }
            let rest = (0..16).filter(|&i| !seen[usize::from(i)]);
            symbols[named..].iter_mut().zip(rest).for_each(|(symbol, i)| *symbol = i);
        } else {
            // A merge sort, played back.
            for step in 0..=bits.get(2) {
                let size = 1 << step;
                let from = symbols;
                for (from, to) in from.chunks_exact(2 * size).zip(symbols.chunks_exact_mut(2 * size)) {
                    let (mut a, mut b) = (0, size);
                    for to in to {
                        let second = a == size || (b < 2 * size && bits.bit());
                        let next = if second { &mut b } else { &mut a };
                        *to = from[*next];
                        *next += 1;
                    }
                }
            }
        }
        Self { code, symbols }
    }

    #[inline]
    fn get(&self, bits: &mut Bits) -> u8 {
        let (leaf, len) = LEAVES[self.code][(bits.peek() & 127) as usize];
        bits.skip(u32::from(len));
        self.symbols[usize::from(leaf)]
    }
}

/// Values of one kind, sent ahead of the blocks a few lines at a time.
#[derive(Default)]
struct Bundle<T> {
    /// Bits of a count.
    len: u32,
    tree: Tree,
    data: Vec<T>,
    /// Values read, values used, and no more to come in this plane.
    read: usize,
    used: usize,
    done: bool,
}

impl<T: Copy + Default> Bundle<T> {
    fn start(&mut self, most: usize, tree: Tree) {
        self.len = (most + 511).ilog2() + 1;
        self.tree = tree;
        (self.read, self.used, self.done) = (0, 0, false);
    }

    /// Room for the next values, if any come before this line of blocks.
    fn more(&mut self, bits: &mut Bits, flip: u32) -> Result<Option<&mut [T]>> {
        if self.done || self.read > self.used {
            return Ok(None);
        }
        let mut count = bits.get(self.len) as usize;
        if count != 0 {
            count ^= flip as usize;
        }
        if count == 0 {
            self.done = true;
            return Ok(None);
        }
        let from = self.read;
        self.read += count;
        if bits.left() < 1 {
            return Err(Error("a picture is cut short"));
        }
        self.data.get_mut(from..from + count).map(Some).ok_or(Error("too many values for a picture"))
    }

    #[inline]
    fn next(&mut self) -> Result<T> {
        let value = self.data.get(self.used).copied().ok_or(Error("a picture uses more values than it has"))?;
        self.used += 1;
        Ok(value)
    }

    #[inline]
    fn take<const N: usize>(&mut self) -> Result<[T; N]> {
        let values = self.data.get(self.used..self.used + N).ok_or(Error("a picture uses more values than it has"))?;
        self.used += N;
        Ok(values.try_into().unwrap())
    }
}

#[derive(Default)]
struct Bundles {
    kinds: Bundle<u8>,
    large: Bundle<u8>,
    colours: Bundle<u8>,
    patterns: Bundle<u8>,
    /// Motion, x and y.
    motion: [Bundle<i8>; 2],
    /// First coefficients of blocks that stand alone and of changes.
    intra: Bundle<i16>,
    inter: Bundle<i16>,
    runs: Bundle<u8>,
    /// The high half of a colour depends on the one before.
    high: [Tree; 16],
    last: u8,
}

impl Bundles {
    fn new(blocks: usize) -> Self {
        let mut all = Self::default();
        for b in [&mut all.kinds, &mut all.large, &mut all.colours, &mut all.patterns, &mut all.runs] {
            b.data = vec![0; blocks * 64];
        }
        all.motion.iter_mut().for_each(|b| b.data = vec![0; blocks * 64]);
        all.intra.data = vec![0; blocks * 32];
        all.inter.data = vec![0; blocks * 32];
        all
    }

    fn start(&mut self, bits: &mut Bits, width: usize, blocks: usize) {
        let width = width.max(8).next_multiple_of(8);
        self.kinds.start(width >> 3, Tree::read(bits));
        self.large.start(width >> 4, Tree::read(bits));
        self.high = std::array::from_fn(|_| Tree::read(bits));
        self.last = 0;
        self.colours.start(blocks * 64, Tree::read(bits));
        self.patterns.start(blocks << 3, Tree::read(bits));
        self.motion.iter_mut().for_each(|b| b.start(width >> 3, Tree::read(bits)));
        self.intra.start(width >> 3, Tree::default());
        self.inter.start(width >> 3, Tree::default());
        self.runs.start(blocks * 48, Tree::read(bits));
    }

    /// The values for the next line of blocks.
    fn line(&mut self, bits: &mut Bits, version: u8) -> Result<()> {
        kinds(&mut self.kinds, bits, version)?;
        kinds(&mut self.large, bits, version)?;
        self.colours(bits, version)?;
        let tree = self.patterns.tree;
        if let Some(out) = self.patterns.more(bits, 0)? {
            out.iter_mut().for_each(|v| *v = tree.get(bits) | tree.get(bits) << 4);
        }
        for motion in &mut self.motion {
            let tree = motion.tree;
            let Some(out) = motion.more(bits, 0)? else { continue };
            if bits.bit() {
                let value = bits.get(4) as i32;
                out.fill(bits.signed(value) as i8);
            } else {
                for v in out {
                    let value = i32::from(tree.get(bits));
                    *v = bits.signed(value) as i8;
                }
            }
        }
        firsts(&mut self.intra, bits, false)?;
        firsts(&mut self.inter, bits, true)?;
        let tree = self.runs.tree;
        if let Some(out) = self.runs.more(bits, 0)? {
            if bits.bit() {
                out.fill(bits.get(4) as u8);
            } else {
                out.iter_mut().for_each(|v| *v = tree.get(bits));
            }
        }
        Ok(())
    }

    fn colours(&mut self, bits: &mut Bits, version: u8) -> Result<()> {
        let (tree, high) = (self.colours.tree, &self.high);
        let last = &mut self.last;
        let Some(out) = self.colours.more(bits, 0)? else { return Ok(()) };
        let mut next = |bits: &mut Bits| {
            *last = high[usize::from(*last)].get(bits);
            let v = *last << 4 | tree.get(bits);
            // Before revision i: sign and size.
            match v {
                _ if version >= b'i' => v,
                0x80.. => 0x80u8.wrapping_sub(v & 0x7f),
                _ => v + 0x80,
            }
        };
        if bits.bit() {
            let v = next(bits);
            out.fill(v);
        } else {
            out.iter_mut().for_each(|v| *v = next(bits));
        }
        Ok(())
    }
}

fn kinds(bundle: &mut Bundle<u8>, bits: &mut Bits, version: u8) -> Result<()> {
    let tree = bundle.tree;
    let Some(out) = bundle.more(bits, if version == b'k' { 0xbb } else { 0 })? else { return Ok(()) };
    if bits.bit() {
        out.fill(bits.get(4) as u8);
        return Ok(());
    }
    let (mut at, mut last) = (0, 0);
    while at < out.len() {
        let v = tree.get(bits);
        let run = match v {
            0..12 => {
                last = v;
                1
            }
            _ => [4, 8, 12, 32][usize::from(v) - 12],
        };
        out.get_mut(at..at + run).ok_or(Error("a run of blocks is too long"))?.fill(last);
        at += run;
    }
    Ok(())
}

fn firsts(bundle: &mut Bundle<i16>, bits: &mut Bits, signed: bool) -> Result<()> {
    let Some(out) = bundle.more(bits, 0)? else { return Ok(()) };
    let mut v = bits.get(11 - u32::from(signed)) as i32;
    if signed {
        v = bits.signed(v);
    }
    let (first, rest) = out.split_first_mut().unwrap();
    *first = v as i16;
    for part in rest.chunks_mut(8) {
        let size = bits.get(4);
        for out in part {
            if size != 0 {
                let step = bits.get(size) as i32;
                v += bits.signed(step);
            }
            *out = v.try_into().map_err(|_| Error("a coefficient is out of range"))?;
        }
    }
    Ok(())
}

/// Which coefficients follow: a tree of groups whose branches open bit by bit.
struct Groups {
    list: [(u8, u8); 128],
    start: usize,
    end: usize,
}

impl Groups {
    fn new(own: &[(u8, u8)]) -> Self {
        let mut groups = Self { list: [(0, 0); 128], start: 64, end: 64 };
        [(4, 0), (24, 0), (44, 0)].iter().chain(own).for_each(|&g| groups.push(g));
        groups
    }

    fn push(&mut self, group: (u8, u8)) {
        self.list[self.end] = group;
        self.end += 1;
    }

    /// One pass; `found` reads a coefficient and says whether to go on.
    fn pass(&mut self, bits: &mut Bits, mut found: impl FnMut(&mut Bits, usize) -> bool) -> bool {
        let mut at = self.start;
        while at < self.end {
            let (first, mode) = self.list[at];
            if (first, mode) == (0, 0) || !bits.bit() {
                at += 1;
                continue;
            }
            match mode {
                1 => {
                    self.list[at].1 = 2;
                    (1..4).for_each(|i| self.push((first + 4 * i, 2)));
                }
                3 => {
                    self.list[at] = (0, 0);
                    at += 1;
                    if !found(bits, usize::from(first)) {
                        return false;
                    }
                }
                _ => {
                    if mode == 0 {
                        self.list[at] = (first + 4, 1);
                    } else {
                        self.list[at] = (0, 0);
                        at += 1;
                    }
                    for i in first..first + 4 {
                        if bits.bit() {
                            self.start -= 1;
                            self.list[self.start] = (i, 3);
                        } else if !found(bits, usize::from(i)) {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }
}

/// The coefficients of a block, scaled; `first` came in a bundle.
fn coefficients(bits: &mut Bits, first: i16, quant: &[[i32; 64]; 16]) -> Result<[i32; 64]> {
    if bits.left() < 4 {
        return Err(Error("a picture is cut short"));
    }
    let mut block = [0; 64];
    block[0] = i32::from(first);
    let (mut found, mut count) = ([0u8; 64], 0);
    let mut groups = Groups::new(&[(1, 3), (2, 3), (3, 3)]);
    for size in (0..bits.get(4)).rev() {
        groups.pass(bits, |bits, i| {
            let value = (bits.get(size) | 1 << size) as i32;
            block[usize::from(SCAN[i])] = bits.signed(value);
            found[count] = i as u8;
            count += 1;
            true
        });
    }
    let quant = &quant[bits.get(4) as usize];
    let scale = |v: &mut i32, q: i32| *v = v.wrapping_mul(q) >> 11;
    scale(&mut block[0], quant[0]);
    for &i in &found[..count] {
        scale(&mut block[usize::from(SCAN[usize::from(i)])], quant[usize::from(i)]);
    }
    Ok(block)
}

/// Small changes to a copied block: at most `most` steps.
fn residue(bits: &mut Bits, most: i32) -> [i16; 64] {
    let mut block = [0; 64];
    let mut left = most;
    let (mut found, mut count) = ([0u8; 64], 0);
    let mut groups = Groups::new(&[(0, 2)]);
    for size in (0..=bits.get(3)).rev() {
        let mask = 1i16 << size;
        for &i in &found[..count] {
            if bits.bit() {
                let v: &mut i16 = &mut block[usize::from(i)];
                *v += if *v < 0 { -mask } else { mask };
                left -= 1;
                if left < 0 {
                    return block;
                }
            }
        }
        let more = groups.pass(bits, |bits, i| {
            let i = SCAN[i];
            block[usize::from(i)] = bits.signed(i32::from(mask)) as i16;
            found[count] = i;
            count += 1;
            left -= 1;
            left >= 0
        });
        if !more {
            break;
        }
    }
    block
}

#[inline]
fn wave(s: [i32; 8]) -> [i32; 8] {
    let mul = |a: i32, b: i32| a.wrapping_mul(b) >> 11;
    let add = |a: i32, b: i32| a.wrapping_add(b);
    let sub = |a: i32, b: i32| a.wrapping_sub(b);
    let (a0, a1) = (add(s[0], s[4]), sub(s[0], s[4]));
    let (a2, a3) = (add(s[2], s[6]), mul(2896, sub(s[2], s[6])));
    let (a4, a5) = (add(s[5], s[3]), sub(s[5], s[3]));
    let (a6, a7) = (add(s[1], s[7]), sub(s[1], s[7]));
    let b0 = add(a4, a6);
    let b1 = mul(3784, add(a5, a7));
    let b2 = add(sub(mul(-5352, a5), b0), b1);
    let b3 = sub(mul(2896, sub(a6, a4)), b2);
    let b4 = sub(add(mul(2217, a7), b3), b1);
    let (c0, c1) = (add(a0, a2), sub(a0, a2));
    let (c2, c3) = (sub(add(a1, a3), a2), add(sub(a1, a3), a2));
    [add(c0, b0), add(c2, b2), add(c3, b3), sub(c1, b4), add(c1, b4), sub(c3, b3), sub(c2, b2), sub(c0, b0)]
}

/// The inverse cosine transform, in whole numbers.
fn inverse(block: &[i32; 64]) -> [i32; 64] {
    let mut half = [0; 64];
    for x in 0..8 {
        let column: [i32; 8] = std::array::from_fn(|y| block[x + 8 * y]);
        let column = if column[1..] == [0; 7] { [column[0]; 8] } else { wave(column) };
        column.iter().enumerate().for_each(|(y, &v)| half[x + 8 * y] = v);
    }
    let mut out = [0; 64];
    for (from, to) in half.as_chunks::<8>().0.iter().zip(out.as_chunks_mut::<8>().0) {
        *to = wave(*from).map(|v| v.wrapping_add(0x7f) >> 8);
    }
    out
}

/// A block of a plane, 8 x 8 or 16 x 16 pixels, at `at`.
fn put(plane: &mut Plane, at: usize, pixels: &[u8; 64]) {
    for (line, pixels) in plane.data[at..].chunks_mut(plane.stride).zip(pixels.as_chunks::<8>().0) {
        line[..8].copy_from_slice(pixels);
    }
}

/// Twice the size; what hangs over the right or lower edge is left out.
fn put_large(plane: &mut Plane, at: usize, pixels: &[u8; 64]) {
    let stride = plane.stride;
    let width = (stride - at % stride).min(16);
    for (y, line) in plane.data[at..].chunks_mut(stride).take(16).enumerate() {
        for (to, &pixel) in line[..width].chunks_mut(2).zip(&pixels[y / 2 * 8..]) {
            to.fill(pixel);
        }
    }
}

/// Decodes one film's pictures, each from the one before.
pub struct Video {
    width: usize,
    version: u8,
    alpha: bool,
    bundles: Bundles,
    /// Y, U, V: the picture, and the one before.
    now: [Plane; 3],
    before: [Plane; 3],
    clear: [Plane; 2],
}

impl Video {
    pub fn new(width: usize, height: usize, version: u8, flags: u32) -> Self {
        // The small planes are whole blocks of the large one.
        let small = || Plane::new(8 * width.div_ceil(16), 8 * height.div_ceil(16));
        let planes = || [Plane::new(width, height), small(), small()];
        let alpha = flags & ALPHA != 0;
        let clear = || if alpha { Plane::new(width, height) } else { Plane::default() };
        Self {
            width,
            version,
            alpha,
            bundles: Bundles::new(width.div_ceil(8) * height.div_ceil(8)),
            now: planes(),
            before: planes(),
            clear: [clear(), clear()],
        }
    }

    /// The next picture: its planes Y, U and V, the last two at half the size.
    pub fn decode(&mut self, packet: &[u8]) -> Result<&[Plane; 3]> {
        std::mem::swap(&mut self.now, &mut self.before);
        let mut bits = Bits::new(packet);
        let word = if self.version >= b'i' { 32 } else { 0 };
        if self.alpha {
            bits.skip(word);
            let [now, before] = &mut self.clear;
            std::mem::swap(now, before);
            plane(&mut self.bundles, &mut bits, self.version, self.width, now, before)?;
        }
        bits.skip(word);
        // V comes before U from revision h on.
        for (n, i) in (if self.version >= b'h' { [0, 2, 1] } else { [0, 1, 2] }).into_iter().enumerate() {
            let width = if n == 0 { self.width } else { self.width / 2 };
            plane(&mut self.bundles, &mut bits, self.version, width, &mut self.now[i], &self.before[i])?;
            if bits.left() <= 0 {
                break;
            }
        }
        Ok(&self.now)
    }
}

fn plane(
    values: &mut Bundles, bits: &mut Bits, version: u8, width: usize, now: &mut Plane, before: &Plane,
) -> Result<()> {
    if version == b'k' && bits.bit() {
        now.data.fill(bits.get(8) as u8);
        bits.align();
        return Ok(());
    }
    let (across, down, stride) = (now.stride / 8, now.data.len() / now.stride / 8, now.stride);
    values.start(bits, width, across);
    let last = (across - 1 + stride * (down - 1)) * 8;
    let copy = |now: &mut Plane, at: usize, from: usize| {
        for y in 0..8 {
            let line = y * stride;
            now.data[at + line..][..8].copy_from_slice(&before.data[from + line..][..8]);
        }
    };
    let moved = |now: &mut Plane, at: usize, motion: &mut [Bundle<i8>; 2]| -> Result<()> {
        let [x, y] = [motion[0].next()?, motion[1].next()?];
        let from = at as isize + isize::from(x) + isize::from(y) * stride as isize;
        let from = usize::try_from(from).ok().filter(|&f| f <= last).ok_or(Error("a copy from outside the picture"))?;
        copy(now, at, from);
        Ok(())
    };
    for by in 0..down {
        values.line(bits, version)?;
        let mut bx = 0;
        while bx < across {
            let at = 8 * (by * stride + bx);
            bx += 1;
            let kind = values.kinds.next()?;
            match kind {
                0 => copy(now, at, at),
                1 => {
                    bx += 1;
                    // On odd lines it is the lower half of the block above.
                    if by % 2 == 0 && bx % 2 == 0 {
                        let kind = values.large.next()?;
                        let pixels = whole(values, bits, kind)?;
                        put_large(now, at, &pixels.ok_or(Error("an unknown kind of large block"))?);
                    }
                }
                2 => moved(now, at, &mut values.motion)?,
                4 => {
                    moved(now, at, &mut values.motion)?;
                    let most = bits.get(7) as i32;
                    let change = residue(bits, most);
                    add(now, at, |i| change[i] as u8);
                }
                7 => {
                    moved(now, at, &mut values.motion)?;
                    let change = inverse(&coefficients(bits, values.inter.next()?, &INTER_QUANT)?);
                    add(now, at, |i| change[i] as u8);
                }
                _ => put(now, at, &whole(values, bits, kind)?.ok_or(Error("an unknown kind of block"))?),
            }
        }
    }
    bits.align();
    Ok(())
}

fn add(now: &mut Plane, at: usize, change: impl Fn(usize) -> u8) {
    for (y, line) in now.data[at..].chunks_mut(now.stride).take(8).enumerate() {
        for (x, pixel) in line[..8].iter_mut().enumerate() {
            *pixel = pixel.wrapping_add(change(8 * y + x));
        }
    }
}

/// The kinds that need no other picture, in both sizes.
fn whole(values: &mut Bundles, bits: &mut Bits, kind: u8) -> Result<Option<[u8; 64]>> {
    let mut pixels = [0; 64];
    match kind {
        3 => {
            let mut order = PATTERNS[bits.get(4) as usize].iter();
            let mut left = 64;
            while left > 1 {
                let run = usize::from(values.runs.next()?) + 1;
                left = usize::checked_sub(left, run).ok_or(Error("a run of pixels is too long"))?;
                let same = if bits.bit() { Some(values.colours.next()?) } else { None };
                for &i in order.by_ref().take(run) {
                    pixels[usize::from(i)] = same.map_or_else(|| values.colours.next(), Ok)?;
                }
            }
            if let (1, Some(&i)) = (left, order.next()) {
                pixels[usize::from(i)] = values.colours.next()?;
            }
        }
        5 => {
            let block = coefficients(bits, values.intra.next()?, &INTRA_QUANT)?;
            pixels = inverse(&block).map(|v| v as u8);
        }
        6 => pixels.fill(values.colours.next()?),
        8 => {
            let colours: [u8; 2] = values.colours.take()?;
            for line in pixels.as_chunks_mut::<8>().0 {
                let pattern = values.patterns.next()?;
                line.iter_mut().enumerate().for_each(|(x, p)| *p = colours[usize::from(pattern >> x & 1)]);
            }
        }
        9 => pixels = values.colours.take()?,
        _ => return Ok(None),
    }
    Ok(Some(pixels))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_fixed_code_is_complete() {
        for (lens, leaves) in TREE_LENS.iter().zip(LEAVES.iter()) {
            assert_eq!(lens.iter().map(|&l| 128 >> l).sum::<u32>(), 128);
            for leaf in 0..16 {
                let share = leaves.iter().filter(|l| l.0 == leaf).count();
                assert_eq!(share, 128 >> lens[usize::from(leaf)]);
            }
        }
    }

    #[test]
    fn a_lone_first_coefficient_fills_the_block_evenly() {
        let mut block = [0; 64];
        block[0] = 100 << 8;
        assert_eq!(inverse(&block), [100; 64]);
    }

    #[test]
    fn random_packets_end_without_a_panic() {
        for version in *b"fghik" {
            let mut video = Video::new(40, 24, version, if version == b'g' { ALPHA } else { 0 });
            let mut seed = u32::from(version);
            for len in 0..3000 {
                let packet: Vec<u8> = (0..len % 700)
                    .map(|_| {
                        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        (seed >> 24) as u8
                    })
                    .collect();
                let _ = video.decode(&packet);
            }
        }
    }
}
