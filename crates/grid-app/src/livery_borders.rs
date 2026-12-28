//! Fills the unused background of the body liveries.
//!
//! A livery (`<car>_main.tga`) holds the body panels as separate pieces on a
//! background colour, green on many cars. No panel shows the background, but
//! texture filtering mixes it into the panels at the piece edges, and every
//! coarser mip level carries it further in: green dots along the window
//! pillars and the wing supports, worst where the phone drops the finest
//! levels. The original filters the encoded values, which weighs a bright
//! background in dark paint far less than our filtering in linear light.
//!
//! So each texel that no body triangle covers takes the colour of the paint
//! next to it, and each coarser level is the average of the covered texels
//! only. Blocks further from every panel than filtering reaches stay as they
//! are, which saves most of the work. A coarser texel whose whole area is
//! covered keeps its authored value, and a block made of such texels keeps its
//! bytes. The coverage comes from the UVs of every part and distance model
//! that binds the texture, so the rule needs no list of cars. `GRID_LIVERY_BORDERS=0` keeps the background.

use bevy::{mesh::{Indices, VertexAttributeValues}, prelude::Mesh};
use grid_formats::texture::Format;
use std::collections::BTreeMap;

use crate::texture_upload::colour_block;

type Bank = BTreeMap<String, Vec<u8>>;

/// Fills the body liveries of every car, and those of the separate low banks
/// (`car_load::low_livery_banks`). Call it after the last use of the banks'
/// original bytes (livery origins, numbers).
pub(crate) fn apply(car: &mut crate::Car, low: &mut [Bank]) {
    if crate::dev::var("GRID_LIVERY_BORDERS").is_ok_and(|v| v == "0") {
        println!("livery_borders off");
        return;
    }
    let start = std::time::Instant::now();
    let mut meshes: BTreeMap<&str, Vec<&Mesh>> = BTreeMap::new();
    for part in car.parts.iter().chain(car.low_lods.iter().flat_map(|l| l.parts.iter().map(|p| &p.1))) {
        if let Some(key) = car.bindings.get(&part.material).filter(|k| is_body(k)) {
            meshes.entry(key).or_default().push(&part.mesh);
        }
    }
    let banks = std::iter::once(&mut car.textures).chain(&mut car.liveries).chain(low);
    let mut jobs: Vec<(&str, (u32, u32), &mut Vec<u8>)> = banks
        .flat_map(|bank| bank.iter_mut())
        .filter(|(key, _)| meshes.contains_key(key.as_str()))
        .filter_map(|(key, dds)| Some((key.as_str(), header(dds)?.size, dds)))
        .collect();
    let mut plans = BTreeMap::new();
    for (key, size, _) in &jobs {
        plans.entry((*key, *size)).or_insert_with(|| Some(Plan::new(coverage(&meshes[key], *size)?, *size)));
    }
    // A full-size livery needs up to about 20 MB while it is filled.
    let most = if crate::mobile::enabled() { 4 } else { 8 };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, most);
    let (total, light) = (jobs.len(), Light::new());
    let next = std::sync::Mutex::new(jobs.iter_mut());
    let filled: usize = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads.min(total)).map(|_| {
            let (next, plans, light) = (&next, &plans, &light);
            scope.spawn(move || {
                let mut filled = 0;
                while let Some((key, size, dds)) = next.lock().ok().and_then(|mut n| n.next()) {
                    let plan = plans.get(&(*key, *size)).and_then(Option::as_ref);
                    if let Some(done) = plan.and_then(|p| fill(dds, p, light)) {
                        **dds = done;
                        filled += 1;
                    }
                }
                filled
            })
        }).collect();
        workers.into_iter().map(|w| w.join().unwrap_or(0)).sum()
    });
    println!("livery_borders filled={filled} of={total} ms={:.0}", start.elapsed().as_secs_f64() * 1e3);
}

/// The coverage of one body picture, for [`filled`].
pub(crate) fn plan(car: &crate::Car, key: &str) -> Option<Plan> {
    if crate::dev::var("GRID_LIVERY_BORDERS").is_ok_and(|v| v == "0") {
        return None;
    }
    let size = header(car.textures.get(key)?)?.size;
    let meshes: Vec<&Mesh> = car.parts.iter()
        .chain(car.low_lods.iter().flat_map(|l| l.parts.iter().map(|p| &p.1)))
        .filter(|part| car.bindings.get(&part.material).is_some_and(|k| k == key))
        .map(|part| &part.mesh)
        .collect();
    Some(Plan::new(coverage(&meshes, size)?, size))
}

/// The livery with its background filled, one outside of [`apply`].
pub(crate) fn filled(dds: &[u8], plan: &Plan) -> Option<Vec<u8>> {
    fill(dds, plan, &Light::new())
}

fn is_body(key: &str) -> bool {
    crate::part_model(key).is_some() && key.ends_with("_main.tga")
}

pub(crate) struct Header {
    pub(crate) size: (u32, u32),
    pub(crate) levels: u32,
    pub(crate) format: Format,
}

/// The classic DDS envelopes the car packages and `car_numbers` produce.
pub(crate) fn header(dds: &[u8]) -> Option<Header> {
    let word = |i: usize| Some(u32::from_le_bytes(dds.get(i..i + 4)?.try_into().ok()?));
    let format = match (dds.get(84..88)?, word(80)?) {
        (b"DXT1", 4) => Format::Bc1,
        (b"DXT5", 4) => Format::Bc3,
        ([0, 0, 0, 0], 0x41) if word(88)? == 32 && word(92)? == 0xff0000 => Format::Bgra8,
        _ => return None,
    };
    let size @ (w, h) = (word(16)?, word(12)?);
    if !w.is_power_of_two() || !h.is_power_of_two() || w.max(h) > 8192 {
        return None;
    }
    let levels = word(28)?.clamp(1, 1 + w.max(h).ilog2());
    let bytes: usize = (0..levels).map(|l| format.level_size((w >> l).max(1), (h >> l).max(1))).sum();
    (dds.len() >= 128 + bytes).then_some(Header { size, levels, format })
}

/// The texels under the meshes' UV triangles, 255 or 0. `None` when the
/// background cannot be told apart: no UVs, or a triangle over many tiles.
pub(crate) fn coverage(meshes: &[&Mesh], (w, h): (u32, u32)) -> Option<Vec<u8>> {
    let mut mask = vec![0; w as usize * h as usize];
    for mesh in meshes {
        let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
            return None;
        };
        let indices: Vec<usize> = match mesh.indices() {
            Some(Indices::U16(i)) => i.iter().map(|&i| usize::from(i)).collect(),
            Some(Indices::U32(i)) => i.iter().map(|&i| i as usize).collect(),
            None => (0..uv.len()).collect(),
        };
        for t in indices.as_chunks::<3>().0 {
            let mut p = [[0.; 2]; 3];
            for (p, &i) in p.iter_mut().zip(t) {
                let [u, v] = *uv.get(i)?;
                *p = [f64::from(u) * f64::from(w), f64::from(v) * f64::from(h)];
            }
            triangle(&mut mask, w as i64, h as i64, p)?;
        }
    }
    mask.contains(&255).then_some(mask)
}

/// Marks the texels whose centre lies in the triangle, or the texels along
/// its edges when it is too thin to hold a centre.
fn triangle(mask: &mut [u8], w: i64, h: i64, p: [[f64; 2]; 3]) -> Option<()> {
    let range = |axis: usize, size: i64| {
        let low = p.iter().map(|p| p[axis]).fold(f64::MAX, f64::min);
        let high = p.iter().map(|p| p[axis]).fold(f64::MIN, f64::max);
        (low.is_finite() && high.is_finite() && high - low <= 2. * size as f64)
            .then_some((low.floor() as i64, high.ceil() as i64))
    };
    let ((x0, x1), (y0, y1)) = (range(0, w)?, range(1, h)?);
    // The original clamps the livery's coordinates and our base draw repeats
    // them: a coordinate outside the texture marks the texel of either rule.
    let mut mark = |x: i64, y: i64| {
        mask[(y.rem_euclid(h) * w + x.rem_euclid(w)) as usize] = 255;
        mask[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize] = 255;
    };
    let edge = |a: [f64; 2], b: [f64; 2], x: f64, y: f64| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
    let area = edge(p[0], p[1], p[2][0], p[2][1]);
    let mut any = false;
    if area != 0. {
        for y in y0..y1 {
            for x in x0..x1 {
                let (cx, cy) = (x as f64 + 0.5, y as f64 + 0.5);
                if (0..3).all(|i| edge(p[i], p[(i + 1) % 3], cx, cy) * area.signum() >= 0.) {
                    mark(x, y);
                    any = true;
                }
            }
        }
    }
    if !any {
        for i in 0..3 {
            let (a, b) = (p[i], p[(i + 1) % 3]);
            let steps = ((b[0] - a[0]).abs().max((b[1] - a[1]).abs()) * 2.).ceil().max(1.);
            for s in 0..=steps as i64 {
                let t = s as f64 / steps;
                mark((a[0] + (b[0] - a[0]) * t).floor() as i64, (a[1] + (b[1] - a[1]) * t).floor() as i64);
            }
        }
    }
    Some(())
}

/// What the coverage alone decides, for every level down to one texel: all
/// liveries of a car model share it.
pub(crate) struct Plan {
    levels: Vec<Cover>,
}

struct Cover {
    w: usize,
    h: usize,
    /// The covered share of each texel: 0 none, 255 all of it.
    weight: Vec<u8>,
    /// The 4x4 blocks to rewrite, row by row: not covered as a whole, and
    /// with a covered texel in the block or one of its eight neighbours. A
    /// sample at a panel's edge reaches no further: one texel for bilinear
    /// filtering, two for the ends of a 4x anisotropic footprint.
    border: Vec<u32>,
    /// These blocks and their neighbours: all that the fill reads.
    read: Vec<u32>,
}

impl Plan {
    pub(crate) fn new(mask: Vec<u8>, (w, h): (u32, u32)) -> Self {
        let mut levels = vec![Cover::new(w as usize, h as usize, mask)];
        while let Some(last) = levels.last().filter(|l| l.w > 1 || l.h > 1) {
            let next = last.coarser();
            levels.push(next);
        }
        Self { levels }
    }
}

impl Cover {
    fn new(w: usize, h: usize, weight: Vec<u8>) -> Self {
        let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
        let (mut any, mut all) = (vec![false; bw * bh], vec![true; bw * bh]);
        for (y, row) in weight.chunks_exact(w).enumerate() {
            let blocks = y / 4 * bw..;
            for ((any, all), t) in any[blocks.clone()].iter_mut().zip(&mut all[blocks]).zip(row.chunks(4)) {
                *any |= t.iter().any(|&w| w != 0);
                *all &= t.iter().all(|&w| w == 255);
            }
        }
        // The blocks with a marked one among them or their neighbours.
        let near = |marked: &[bool]| -> Vec<bool> {
            (0..bw * bh).map(|b| {
                let (x, y) = (b % bw, b / bw);
                (y.saturating_sub(1)..(y + 2).min(bh))
                    .any(|ny| marked[ny * bw + x.saturating_sub(1)..ny * bw + (x + 2).min(bw)].contains(&true))
            }).collect()
        };
        let list = |marked: &[bool]| (0u32..).zip(marked).filter(|m| *m.1).map(|m| m.0).collect();
        let mut border = near(&any);
        for (border, all) in border.iter_mut().zip(&all) {
            *border &= !all;
        }
        Self { w, h, weight, read: list(&near(&border)), border: list(&border) }
    }

    fn coarser(&self) -> Cover {
        let (w, h) = ((self.w / 2).max(1), (self.h / 2).max(1));
        let row = |y: usize| &self.weight[y.min(self.h - 1) * self.w..][..self.w];
        let mut weight = Vec::with_capacity(w * h);
        for y in 0..h {
            let rows = [row(y * 2), row(y * 2 + 1)];
            weight.extend((0..w).map(|x| {
                let (x0, x1) = (x * 2, (x * 2 + 1).min(self.w - 1));
                share([rows[0][x0], rows[0][x1], rows[1][x0], rows[1][x1]].map(u32::from).iter().sum(), 4)
            }));
        }
        Cover::new(w, h, weight)
    }

    /// The texels of a block as (column, row).
    fn texels(&self, block: u32) -> impl Iterator<Item = (usize, usize)> + use<> {
        let across = self.w.div_ceil(4);
        let (x, y) = (block as usize % across * 4, block as usize / across * 4);
        let (x1, y1) = ((x + 4).min(self.w), (y + 4).min(self.h));
        (y..y1).flat_map(move |y| (x..x1).map(move |x| (x, y)))
    }
}

/// The mean weight of an area with this sum: only a fully covered area may
/// reach 255, only an uncovered one 0.
fn share(total: u32, of: u32) -> u8 {
    match total {
        0 => 0,
        t if t == 255 * of => 255,
        t => (t / of).clamp(1, 254) as u8,
    }
}

/// sRGB bytes to linear light and back through tables: a livery has millions
/// of texels.
struct Light {
    linear: [f32; 256],
    encoded: Vec<u8>,
}

impl Light {
    const STEPS: usize = 1 << 14;

    fn new() -> Self {
        let encode = |i: usize| {
            let v = i as f32 / (Self::STEPS - 1) as f32;
            let v = if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 };
            (v * 255.).round() as u8
        };
        Self {
            linear: std::array::from_fn(|i| {
                let v = i as f32 / 255.;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            }),
            encoded: (0..Self::STEPS).map(encode).collect(),
        }
    }

    /// Adds a texel to a weighted mean.
    fn add(&self, sum: &mut [f32; 3], total: &mut u32, texel: [u8; 3], weight: u8) {
        for (s, c) in sum.iter_mut().zip(texel) {
            *s += self.linear[usize::from(c)] * f32::from(weight);
        }
        *total += u32::from(weight);
    }

    /// The colour of a weighted mean, `None` without weight.
    fn mean(&self, sum: [f32; 3], total: u32) -> Option<[u8; 3]> {
        let scale = (Self::STEPS - 1) as f32 / total as f32;
        (total > 0).then(|| sum.map(|s| self.encoded[((s * scale).round() as usize).min(Self::STEPS - 1)]))
    }
}

/// One level's colours while it is filled: RGB as stored (sRGB).
struct Level<'a> {
    cover: &'a Cover,
    texels: Vec<[u8; 3]>,
}

impl Level<'_> {
    fn at(&self, x: usize, y: usize) -> ([u8; 3], u8) {
        let i = y * self.cover.w + x;
        (self.texels[i], self.cover.weight[i])
    }

    /// Reads the stored colours of the blocks the fill looks at, or of all.
    fn decode(&mut self, stored: &[u8], format: Format, whole: bool) {
        let c = self.cover;
        let across = c.w.div_ceil(4);
        let mut read = |block: u32| {
            if format == Format::Bgra8 {
                for (x, y) in c.texels(block) {
                    let at = y * c.w + x;
                    self.texels[at] = [stored[at * 4 + 2], stored[at * 4 + 1], stored[at * 4]];
                }
                return;
            }
            let (size, colour) = if format == Format::Bc1 { (8, 0) } else { (16, 8) };
            let bytes = stored[block as usize * size + colour..][..8].try_into().unwrap();
            let texels = colour_block(bytes, format != Format::Bc1);
            for (x, y) in c.texels(block) {
                let [r, g, b, _] = texels[y % 4 * 4 + x % 4];
                self.texels[y * c.w + x] = [r, g, b];
            }
        };
        if whole {
            (0..(across * c.h.div_ceil(4)) as u32).for_each(&mut read);
        } else {
            c.read.iter().copied().for_each(&mut read);
        }
    }

    /// The colours of the partly covered texels from the finer level's
    /// covered ones. A fully covered texel keeps its stored colour; the
    /// levels the file does not store have none (`stored` false).
    fn mix(&mut self, finer: &Level, stored: bool, light: &Light) {
        let c = self.cover;
        let mut mix = |x: usize, y: usize| {
            let i = y * c.w + x;
            if c.weight[i] == 0 || stored && c.weight[i] == 255 {
                return;
            }
            let (mut sum, mut total) = ([0f32; 3], 0);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (texel, weight) =
                    finer.at((x * 2 + dx).min(finer.cover.w - 1), (y * 2 + dy).min(finer.cover.h - 1));
                light.add(&mut sum, &mut total, texel, weight);
            }
            if let Some(colour) = light.mean(sum, total) {
                self.texels[i] = colour;
            }
        };
        if stored {
            c.border.iter().flat_map(|&b| c.texels(b)).for_each(|(x, y)| mix(x, y));
        } else {
            (0..c.h).flat_map(|y| (0..c.w).map(move |x| (x, y))).for_each(|(x, y)| mix(x, y));
        }
    }

    /// Gives the uncovered texels of the border blocks the mean of their
    /// covered neighbours, or the coarser level's colour further away. That
    /// texel is at most four texels from a covered one, so its block was
    /// filled too.
    fn spread(&mut self, coarser: Option<&Level>, light: &Light) {
        let c = self.cover;
        for (x, y) in c.border.iter().flat_map(|&b| c.texels(b)) {
            if c.weight[y * c.w + x] != 0 {
                continue;
            }
            let (mut sum, mut total) = ([0f32; 3], 0);
            for ny in y.saturating_sub(1)..(y + 2).min(c.h) {
                let row = ny * c.w + x.saturating_sub(1)..ny * c.w + (x + 2).min(c.w);
                for (texel, &weight) in self.texels[row.clone()].iter().zip(&c.weight[row]) {
                    if weight != 0 {
                        light.add(&mut sum, &mut total, *texel, weight);
                    }
                }
            }
            let colour = match (light.mean(sum, total), coarser) {
                (Some(colour), _) => colour,
                (None, Some(c)) => c.at((x / 2).min(c.cover.w - 1), (y / 2).min(c.cover.h - 1)).0,
                (None, None) => continue,
            };
            self.texels[y * c.w + x] = colour;
        }
    }

    /// Writes the border blocks. Alpha stays.
    fn store(&self, out: &mut [u8], format: Format) {
        let c = self.cover;
        if format == Format::Bgra8 {
            for i in c.border.iter().flat_map(|&b| c.texels(b)).map(|(x, y)| y * c.w + x) {
                if c.weight[i] != 255 {
                    let [r, g, b] = self.texels[i];
                    out[i * 4..i * 4 + 3].copy_from_slice(&[b, g, r]);
                }
            }
            return;
        }
        let (size, colour) = if format == Format::Bc1 { (8, 0) } else { (16, 8) };
        let across = c.w.div_ceil(4);
        for &block in &c.border {
            let block = block as usize;
            let (bx, by) = (block % across * 4, block / across * 4);
            let texels =
                std::array::from_fn(|t| self.at((bx + t % 4).min(c.w - 1), (by + t / 4).min(c.h - 1)).0);
            out[block * size + colour..][..8].copy_from_slice(&encode(&texels));
        }
    }
}

/// The livery with its background filled; `None` keeps the source bytes.
fn fill(dds: &[u8], plan: &Plan, light: &Light) -> Option<Vec<u8>> {
    let Header { size, levels, format } = header(dds)?;
    let first = plan.levels.first()?;
    if (first.w, first.h) != (size.0 as usize, size.1 as usize) {
        return None;
    }
    let mut out = dds.to_vec();
    let mut offset = 128;
    let mut pyramid: Vec<Level> = Vec::with_capacity(plan.levels.len());
    let mut offsets = Vec::new();
    for (l, cover) in plan.levels.iter().enumerate() {
        let mut level = Level { cover, texels: vec![[0; 3]; cover.w * cover.h] };
        let stored = l < levels as usize;
        if stored {
            let bytes = offset..offset + format.level_size(cover.w as u32, cover.h as u32);
            offset = bytes.end;
            // The first level the file lacks is mixed from all of the last one.
            level.decode(&dds[bytes.clone()], format, l + 1 == levels as usize && l + 1 < plan.levels.len());
            offsets.push(bytes);
        }
        if let Some(finer) = pyramid.last() {
            level.mix(finer, stored, light);
        }
        pyramid.push(level);
    }
    // Down to one texel, whatever the file stores: the far background needs it.
    for i in (0..pyramid.len()).rev() {
        let (fine, coarse) = pyramid.split_at_mut(i + 1);
        fine[i].spread(coarse.first(), light);
    }
    for (level, bytes) in pyramid.iter().zip(offsets) {
        level.store(&mut out[bytes], format);
    }
    Some(out)
}

fn to_565(c: [f32; 3]) -> u16 {
    let part = |v: f32, max: f32| (v.clamp(0., 255.) * max / 255.).round() as u16;
    part(c[0], 31.) << 11 | part(c[1], 63.) << 5 | part(c[2], 31.)
}

/// One four-colour BC1 block (also BC3's colour half): end points along the
/// colours' main axis, then one least-squares step.
pub(crate) fn encode(texels: &[[u8; 3]; 16]) -> [u8; 8] {
    let colours = texels.map(|t| t.map(f32::from));
    if texels.iter().all(|t| *t == texels[0]) {
        return best(texels, colours[0], colours[0]).0;
    }
    let mean: [f32; 3] = std::array::from_fn(|c| colours.iter().map(|t| t[c]).sum::<f32>() / 16.);
    let low: [f32; 3] = std::array::from_fn(|c| colours.iter().map(|t| t[c]).fold(f32::MAX, f32::min));
    let high: [f32; 3] = std::array::from_fn(|c| colours.iter().map(|t| t[c]).fold(f32::MIN, f32::max));
    let offsets = colours.map(|t| -> [f32; 3] { std::array::from_fn(|c| t[c] - mean[c]) });
    let dot = |a: &[f32; 3], b: &[f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // Power iteration on the covariance, started at the widest channel.
    let widest = (0..3).max_by(|&a, &b| (high[a] - low[a]).total_cmp(&(high[b] - low[b]))).unwrap_or(0);
    let mut axis: [f32; 3] = std::array::from_fn(|c| offsets.iter().map(|o| o[c] * o[widest]).sum());
    for _ in 0..4 {
        let mut next = [0.; 3];
        for o in &offsets {
            let d = dot(o, &axis);
            for (n, o) in next.iter_mut().zip(o) {
                *n += o * d;
            }
        }
        let length = dot(&next, &next).sqrt();
        if length <= f32::EPSILON {
            break;
        }
        axis = next.map(|n| n / length);
    }
    let along = offsets.map(|o| dot(&o, &axis));
    let end = |pick: fn(f32, f32) -> bool| {
        let mut at = 0;
        for i in 1..16 {
            if pick(along[i], along[at]) {
                at = i;
            }
        }
        colours[at]
    };
    let first = best(texels, end(|a, b| a > b), end(|a, b| a < b));
    // The end points that fit the chosen indices best.
    let bits = u32::from_le_bytes(first.0[4..].try_into().unwrap());
    let (mut aa, mut ab, mut bb, mut ax, mut bx) = (0f32, 0f32, 0f32, [0f32; 3], [0f32; 3]);
    for (i, colour) in colours.iter().enumerate() {
        let a = [1., 0., 2. / 3., 1. / 3.][(bits >> (2 * i) & 3) as usize];
        let b = 1. - a;
        (aa, ab, bb) = (aa + a * a, ab + a * b, bb + b * b);
        for c in 0..3 {
            ax[c] += a * colour[c];
            bx[c] += b * colour[c];
        }
    }
    let det = aa * bb - ab * ab;
    if det.abs() < 1e-3 {
        return first.0;
    }
    let refined = best(
        texels,
        std::array::from_fn(|c| (ax[c] * bb - bx[c] * ab) / det),
        std::array::from_fn(|c| (bx[c] * aa - ax[c] * ab) / det),
    );
    if refined.1 < first.1 { refined.0 } else { first.0 }
}

/// The block for two end points with each texel's nearest colour, and its
/// squared error.
fn best(texels: &[[u8; 3]; 16], a: [f32; 3], b: [f32; 3]) -> ([u8; 8], u32) {
    let (a, b) = (to_565(a), to_565(b));
    let (c0, c1) = (a.max(b), a.min(b));
    let mut block = [0; 8];
    block[..2].copy_from_slice(&c0.to_le_bytes());
    block[2..4].copy_from_slice(&c1.to_le_bytes());
    // The palette: texel i of this block reads colour i.
    block[4..].copy_from_slice(&0b11_10_01_00u32.to_le_bytes());
    let palette = colour_block(&block, false);
    // Equal end points select BC1's three-colour mode, whose colour 3 is
    // transparent black.
    let choices = if c0 == c1 { 1 } else { 4 };
    // Texel by texel for one colour, so that the compiler works on many at
    // once; the first of equally near colours counts.
    let channel: [[i32; 16]; 3] = std::array::from_fn(|c| texels.map(|t| i32::from(t[c])));
    let (mut nearest, mut errors) = ([0u32; 16], [i32::MAX; 16]);
    for (at, colour) in (0u32..).zip(&palette[..choices]) {
        let [r, g, b, _] = colour.map(i32::from);
        for i in 0..16 {
            let (r, g, b) = (channel[0][i] - r, channel[1][i] - g, channel[2][i] - b);
            let off = r * r + g * g + b * b;
            nearest[i] = if off < errors[i] { at } else { nearest[i] };
            errors[i] = errors[i].min(off);
        }
    }
    let bits = (0..16).fold(0, |bits, i| bits | nearest[i] << (2 * i));
    let error = errors.iter().sum::<i32>() as u32;
    block[4..].copy_from_slice(&bits.to_le_bytes());
    (block, error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology};

    /// The fill before it worked by blocks: every texel of every level.
    mod plain {
        use super::*;

        fn mean(light: &Light, texels: impl Iterator<Item = ([u8; 3], u8)>, of: u32) -> Option<([u8; 3], u8)> {
            let (mut sum, mut total) = ([0f32; 3], 0u32);
            for (c, w) in texels {
                for (s, c) in sum.iter_mut().zip(c) {
                    *s += light.linear[usize::from(c)] * f32::from(w);
                }
                total += u32::from(w);
            }
            (total > 0).then(|| {
                let scale = (Light::STEPS - 1) as f32 / total as f32;
                let colour = sum.map(|s| light.encoded[((s * scale).round() as usize).min(Light::STEPS - 1)]);
                let weight = if total == 255 * of { 255 } else { (total / of).clamp(1, 254) as u8 };
                (colour, weight)
            })
        }

        pub fn best(texels: &[[u8; 3]; 16], a: [f32; 3], b: [f32; 3]) -> ([u8; 8], u32) {
            let (a, b) = (to_565(a), to_565(b));
            let (c0, c1) = (a.max(b), a.min(b));
            let mut block = [0; 8];
            block[..2].copy_from_slice(&c0.to_le_bytes());
            block[2..4].copy_from_slice(&c1.to_le_bytes());
            // The palette: texel i of this block reads colour i.
            block[4..].copy_from_slice(&0b11_10_01_00u32.to_le_bytes());
            let palette = colour_block(&block, false);
            // Equal end points select BC1's three-colour mode, whose colour 3 is
            // transparent black.
            let choices = if c0 == c1 { 1 } else { 4 };
            let (mut bits, mut error) = (0u32, 0);
            for (i, texel) in texels.iter().enumerate() {
                let off = |p: &[u8; 4]| (0..3).map(|c| u32::from(p[c].abs_diff(texel[c])).pow(2)).sum::<u32>();
                let (at, e) = palette[..choices].iter().map(off).enumerate().min_by_key(|e| e.1).unwrap_or((0, 0));
                bits |= (at as u32) << (2 * i);
                error += e;
            }
            block[4..].copy_from_slice(&bits.to_le_bytes());
            (block, error)
        }

        pub struct Level {
            pub w: usize,
            pub h: usize,
            /// RGBA8 as stored (sRGB colour).
            pub texels: Vec<u8>,
            /// The covered share of the texel: 0 none, 255 all of it.
            pub weight: Vec<u8>,
        }

        impl Level {
            fn at(&self, x: usize, y: usize) -> ([u8; 3], u8) {
                let i = y * self.w + x;
                ([self.texels[i * 4], self.texels[i * 4 + 1], self.texels[i * 4 + 2]], self.weight[i])
            }

            /// The next coarser level from this one's covered texels. `authored` are
            /// its stored texels, kept where the whole area is covered.
            pub fn coarser(&self, authored: Option<&[u8]>, light: &Light) -> Level {
                let (w, h) = ((self.w / 2).max(1), (self.h / 2).max(1));
                let mut texels = authored.map_or_else(|| vec![255; w * h * 4], <[u8]>::to_vec);
                let mut weight = vec![0; w * h];
                for y in 0..h {
                    for x in 0..w {
                        let area = [(0, 0), (1, 0), (0, 1), (1, 1)]
                            .map(|(dx, dy)| self.at((x * 2 + dx).min(self.w - 1), (y * 2 + dy).min(self.h - 1)));
                        let i = y * w + x;
                        if authored.is_some() && area.iter().all(|a| a.1 == 255) {
                            weight[i] = 255;
                            continue;
                        }
                        let Some((colour, share)) = mean(light, area.into_iter(), 4) else { continue };
                        weight[i] = share;
                        if share < 255 || authored.is_none() {
                            texels[i * 4..i * 4 + 3].copy_from_slice(&colour);
                        }
                    }
                }
                Level { w, h, texels, weight }
            }

            /// The 4x4 blocks to rewrite, row by row: not covered as a whole, and
            /// with a covered texel in the block or one of its eight neighbours. A
            /// sample at a panel's edge reaches no further: one texel for bilinear
            /// filtering, two for the ends of a 4x anisotropic footprint.
            fn border_blocks(&self) -> Vec<bool> {
                let (bw, bh) = (self.w.div_ceil(4), self.h.div_ceil(4));
                let (mut any, mut all) = (vec![false; bw * bh], vec![true; bw * bh]);
                for (y, row) in self.weight.chunks_exact(self.w).enumerate() {
                    for (x, &w) in row.iter().enumerate() {
                        let b = y / 4 * bw + x / 4;
                        any[b] |= w != 0;
                        all[b] &= w == 255;
                    }
                }
                (0..bw * bh).map(|b| {
                    let (x, y) = (b % bw, b / bw);
                    !all[b] && (y.saturating_sub(1)..(y + 2).min(bh))
                        .any(|ny| any[ny * bw + x.saturating_sub(1)..ny * bw + (x + 2).min(bw)].contains(&true))
                }).collect()
            }

            /// Gives the uncovered texels of these blocks the mean of their covered
            /// neighbours, or the coarser level's colour further away. That texel is
            /// at most four texels from a covered one, so its block was filled too.
            fn spread(&mut self, blocks: &[bool], coarser: Option<&Level>, light: &Light) {
                let across = self.w.div_ceil(4);
                for y in 0..self.h {
                    for x in 0..self.w {
                        if self.weight[y * self.w + x] != 0 || !blocks[y / 4 * across + x / 4] {
                            continue;
                        }
                        let near = (y.saturating_sub(1)..(y + 2).min(self.h))
                            .flat_map(|ny| (x.saturating_sub(1)..(x + 2).min(self.w)).map(move |nx| (nx, ny)))
                            .map(|(nx, ny)| self.at(nx, ny))
                            .filter(|n| n.1 != 0);
                        let colour = match (mean(light, near, 9), coarser) {
                            (Some((colour, _)), _) => colour,
                            (None, Some(c)) => c.at((x / 2).min(c.w - 1), (y / 2).min(c.h - 1)).0,
                            (None, None) => continue,
                        };
                        let i = (y * self.w + x) * 4;
                        self.texels[i..i + 3].copy_from_slice(&colour);
                    }
                }
            }
        }

        /// The livery with its background filled; `None` keeps the source bytes.
        pub fn fill(dds: &[u8], mask: &[u8]) -> Option<Vec<u8>> {
            let Header { size: (w, h), levels, format } = header(dds)?;
            let stored = crate::texture_upload::decode_format_levels(&dds[128..], w, h, levels, format)?;
            let light = Light::new();
            let mut rest = stored.as_slice();
            let mut authored = Vec::new();
            for l in 0..levels {
                let (level, tail) = rest.split_at_checked((w >> l).max(1) as usize * (h >> l).max(1) as usize * 4)?;
                authored.push(level);
                rest = tail;
            }
            // Down to one texel, whatever the file stores: the far background needs it.
            let mut pyramid = vec![Level {
                w: w as usize,
                h: h as usize,
                texels: authored[0].to_vec(),
                weight: mask.to_vec(),
            }];
            while let Some(last) = pyramid.last().filter(|l| l.w > 1 || l.h > 1) {
                let next = last.coarser(authored.get(pyramid.len()).copied(), &light);
                pyramid.push(next);
            }
            let blocks: Vec<_> = pyramid.iter().map(Level::border_blocks).collect();
            for i in (0..pyramid.len()).rev() {
                let (fine, coarse) = pyramid.split_at_mut(i + 1);
                fine[i].spread(&blocks[i], coarse.first(), &light);
            }
            let mut out = dds.to_vec();
            let mut offset = 128;
            for (level, blocks) in pyramid[..levels as usize].iter().zip(&blocks) {
                let bytes = format.level_size(level.w as u32, level.h as u32);
                store(&mut out[offset..offset + bytes], level, blocks, format);
                offset += bytes;
            }
            Some(out)
        }

        /// Writes the changed texels, or these blocks. Alpha stays.
        pub fn store(out: &mut [u8], level: &Level, blocks: &[bool], format: Format) {
            if format == Format::Bgra8 {
                for ((bgra, rgba), &weight) in out.as_chunks_mut::<4>().0.iter_mut().zip(level.texels.as_chunks::<4>().0).zip(&level.weight) {
                    if weight != 255 {
                        [bgra[2], bgra[1], bgra[0]] = [rgba[0], rgba[1], rgba[2]];
                    }
                }
                return;
            }
            let (block, colour) = if format == Format::Bc1 { (8, 0) } else { (16, 8) };
            let across = level.w.div_ceil(4);
            for (i, bytes) in out.chunks_exact_mut(block).enumerate().filter(|(i, _)| blocks[*i]) {
                let (bx, by) = (i % across * 4, i / across * 4);
                let texels: [([u8; 3], u8); 16] =
                    std::array::from_fn(|t| level.at((bx + t % 4).min(level.w - 1), (by + t / 4).min(level.h - 1)));
                bytes[colour..colour + 8].copy_from_slice(&encode(&texels.map(|t| t.0)));
            }
        }

    }

    const GREEN: [u8; 3] = [0, 255, 0];
    const RED: [u8; 3] = [255, 0, 0];

    fn dds(format: Format, size: u32, colour: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
        let light = Light::new();
        let mut level = plain::Level { w: size as usize, h: size as usize, texels: Vec::new(), weight: vec![0; (size * size) as usize] };
        for i in 0..level.w * level.h {
            let [r, g, b] = colour(i % level.w, i / level.w);
            level.texels.extend([r, g, b, 255]);
        }
        let mut blocks = Vec::new();
        loop {
            let from = blocks.len();
            blocks.resize(from + format.level_size(level.w as u32, level.h as u32), 255);
            plain::store(&mut blocks[from..], &level, &vec![true; level.w.div_ceil(4) * level.h.div_ceil(4)], format);
            if level.w == 1 {
                break;
            }
            // The authored mips are plain averages, background included.
            level.weight.fill(255);
            level = level.coarser(None, &light);
            level.weight.fill(0);
        }
        let base = format.level_size(size, size);
        grid_formats::texture::Texture {
            id: b"lac_main.tga",
            width: size,
            height: size,
            format,
            declared_mip_levels: size.ilog2(),
            base_blocks: &blocks[..base],
            remaining_data: &blocks[base..],
        }.validated_dds().0
    }

    fn mesh(uv: Vec<[f32; 2]>) -> Mesh {
        let indices = (0..uv.len() as u16).collect();
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::MAIN_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
            .with_inserted_indices(Indices::U16(indices))
    }

    fn quad(x0: f32, y0: f32, x1: f32, y1: f32) -> Mesh {
        mesh(vec![[x0, y0], [x1, y0], [x0, y1], [x1, y0], [x1, y1], [x0, y1]])
    }

    fn texels(dds: &[u8]) -> Vec<[u8; 4]> {
        let h = header(dds).unwrap();
        crate::texture_upload::decode_format_levels(&dds[128..], h.size.0, h.size.1, h.levels, h.format)
            .unwrap().as_chunks::<4>().0.to_vec()
    }

    #[test]
    fn nearest_colours_equal_the_texel_by_texel_search() {
        let mut seed = 3u32;
        let mut random = |n: u32| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) % n
        };
        for round in 0..20_000 {
            // Few steps of each channel give equally near colours.
            let step = [1, 40, 85][round % 3];
            let mut texel = || std::array::from_fn(|_| (random(256) / step * step) as u8);
            let texels: [[u8; 3]; 16] = std::array::from_fn(|_| texel());
            let (a, b) = (texel().map(f32::from), texel().map(f32::from));
            assert_eq!(best(&texels, a, b), plain::best(&texels, a, b));
            assert_eq!(best(&texels, a, a), plain::best(&texels, a, a));
        }
    }

    fn run(dds: &[u8], mask: &[u8]) -> Vec<u8> {
        fill(dds, &Plan::new(mask.to_vec(), header(dds).unwrap().size), &Light::new()).unwrap()
    }

    /// Every format, size and stored level count gives the bytes of the fill
    /// that decodes and averages the whole livery.
    #[test]
    fn border_blocks_give_the_bytes_of_the_whole_fill() {
        let mut seed = 7u32;
        let mut random = |n: u32| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) % n
        };
        let mut changed = 0;
        for round in 0..400 {
            let format = [Format::Bc1, Format::Bc3, Format::Bgra8][round % 3];
            let (w, h) = (1u32 << random(8), 1u32 << random(8));
            let full = 1 + w.max(h).ilog2();
            let levels = if round % 4 == 0 { 1 + random(full) } else { full };
            let size: usize = (0..levels).map(|l| format.level_size((w >> l).max(1), (h >> l).max(1))).sum();
            let mut source = vec![0u8; 128];
            for (at, v) in [(12, h), (16, w), (28, levels), (80, 4)] {
                source[at..at + 4].copy_from_slice(&v.to_le_bytes());
            }
            match format {
                Format::Bc1 => source[84..88].copy_from_slice(b"DXT1"),
                Format::Bc3 => source[84..88].copy_from_slice(b"DXT5"),
                _ => {
                    for (at, v) in [(80, 0x41u32), (88, 32), (92, 0xff0000)] {
                        source[at..at + 4].copy_from_slice(&v.to_le_bytes());
                    }
                }
            }
            source.extend((0..size).map(|_| random(256) as u8));
            let mut mask = vec![0u8; (w * h) as usize];
            for _ in 0..1 + random(5) {
                let (x0, y0) = (random(w), random(h));
                let (x1, y1) = (x0 + 1 + random(w - x0), y0 + 1 + random(h - y0));
                for y in y0..y1 {
                    mask[(y * w + x0) as usize..(y * w + x1) as usize].fill(255);
                }
            }
            let plain = plain::fill(&source, &mask).unwrap();
            assert!(run(&source, &mask) == plain, "{format:?} {w}x{h} levels {levels}");
            changed += usize::from(plain != source);
        }
        assert!(changed > 200, "{changed}");
    }

    #[test]
    fn no_level_keeps_the_background() {
        for format in [Format::Bc1, Format::Bc3, Format::Bgra8] {
            // A red panel of 26x20 texels on green, off the block grid.
            let source = dds(format, 64, |x, y| if (7..33).contains(&x) && (9..29).contains(&y) { RED } else { GREEN });
            assert!(texels(&source).last().unwrap()[1] > 150);
            let panel = quad(7. / 64., 9. / 64., 33. / 64., 29. / 64.);
            let mask = coverage(&[&panel], (64, 64)).unwrap();
            assert_eq!(mask.iter().filter(|&&m| m == 255).count(), 26 * 20);
            let filled = run(&source, &mask);
            assert_eq!(filled.len(), source.len());
            assert_eq!(filled[..128], source[..128]);
            let texels = texels(&filled);
            assert_eq!(texels.len(), 4096 + 1024 + 256 + 64 + 16 + 4 + 1);
            assert!(texels.iter().all(|t| t[3] == 255));
            // Every level is paint as far as filtering at the panel reaches.
            let mut rest = texels.as_slice();
            for l in 0..7usize {
                let size = 64usize >> l;
                let near = |at: usize, low: usize, high: usize| at + 4 >= low >> l && at <= (high >> l) + 4;
                for (i, t) in rest[..size * size].iter().enumerate() {
                    if near(i % size, 7, 32) && near(i / size, 9, 28) {
                        assert!(t[1] < 90, "{format:?} level {l} texel {i} {t:?}");
                        // Away from blocks that already mixed both colours, pure paint.
                        assert!(l == 0 || t[0] > 200, "{format:?} level {l} texel {i} {t:?}");
                    }
                }
                rest = &rest[size * size..];
            }
            // Far from the panel the finest level keeps its bytes.
            let last = 128 + format.level_size(64, 64);
            let kept = format.level_size(64, 4);
            assert_eq!(filled[last - kept..last], source[last - kept..last]);
        }
    }

    #[test]
    fn covered_blocks_keep_their_bytes() {
        let source = dds(Format::Bc1, 32, |x, y| [(x * 8) as u8, (y * 8) as u8, 40]);
        let whole = coverage(&[&quad(0., 0., 1., 1.)], (32, 32)).unwrap();
        assert_eq!(run(&source, &whole), source);
        let half = coverage(&[&quad(0., 0., 1., 0.5)], (32, 32)).unwrap();
        let filled = run(&source, &half);
        let upper = Format::Bc1.level_size(32, 16);
        assert_eq!(filled[128..128 + upper], source[128..128 + upper]);
        assert_ne!(filled, source);
    }

    #[test]
    fn thin_and_outside_triangles_count() {
        // Narrower than a texel and between two centres.
        let sliver = mesh(vec![[8.6 / 32., 2. / 32.], [8.9 / 32., 2. / 32.], [8.7 / 32., 9. / 32.]]);
        let mask = coverage(&[&sliver], (32, 32)).unwrap();
        assert!((2..9).all(|y| mask[y * 32 + 8] == 255));
        // Left of the texture: the repeated texels and the clamped edge.
        let outside = coverage(&[&quad(-0.25, 0., 0., 0.25)], (32, 32)).unwrap();
        assert_eq!((outside[25], outside[0], outside[12]), (255, 255, 0));
        // Many tiles, no UVs, nothing bound: the livery stays as it is.
        assert!(coverage(&[&quad(0., 0., 9., 1.)], (32, 32)).is_none());
        assert!(coverage(&[], (32, 32)).is_none());
        assert!(coverage(&[&Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::MAIN_WORLD)], (32, 32)).is_none());
    }

    #[test]
    fn encoded_blocks_stay_close() {
        let two: [[u8; 3]; 16] = std::array::from_fn(|i| if i % 4 < 2 { [16, 24, 33] } else { [206, 202, 198] });
        let ramp: [[u8; 3]; 16] = std::array::from_fn(|i| [40 + 8 * i as u8, 60 + 6 * i as u8, 20]);
        for (texels, limit) in [(two, 5), (ramp, 24), ([[90, 200, 10]; 16], 5)] {
            let back = colour_block(&encode(&texels), false);
            for (t, b) in texels.iter().zip(back) {
                assert_eq!(b[3], 255);
                assert!((0..3).all(|c| t[c].abs_diff(b[c]) <= limit), "{t:?} {b:?}");
            }
        }
    }
}
