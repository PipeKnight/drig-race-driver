//! Race numbers on the car bodies (docs/CAR_LIVERY_DECALS.md).
//!
//! The original's race loader gives every car a number (0x5FF4D0, [`assign`]) and
//! draws it into the body livery (0x6CF300, 0x6C9930): two digits of
//! `cars/user_liveries/numbers/font0.pssg` side by side in each `number` box
//! of `cars/<car>/decals.xml`. A livery whose database number is -1 has its
//! number in the artwork. The port changes only the texture blocks in the
//! boxes, so a numbered livery needs no more memory than a plain one.
use super::CarModel;
use crate::livery_borders::{encode, header};
use grid_formats::{
    car_decals::{Number, Placement},
    pssg,
    texture::{self, Format, Texture},
};
use std::{collections::BTreeMap, error::Error, path::Path};

struct Glyph {
    width: usize,
    height: usize,
    rgba: Vec<u8>,
}
fn linear(v: u8) -> f32 {
    let v = v as f32 / 255.;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}
fn encoded(v: f32) -> u8 {
    let v = if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1. / 2.4) - 0.055
    };
    (v * 255.).round().clamp(0., 255.) as u8
}
fn table() -> [f32; 256] {
    std::array::from_fn(|i| linear(i as u8))
}

// Interpolate premultiplied linear RGB, with a transparent border; no white fringe.
fn sample(g: &Glyph, u: f32, v: f32, lut: &[f32; 256]) -> [f32; 4] {
    let x = u * g.width as f32 - 0.5;
    let y = v * g.height as f32 - 0.5;
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - ix as f32, y - iy as f32);
    let mut out = [0.; 4];
    for (dx, wx) in [(0, 1. - fx), (1, fx)] {
        for (dy, wy) in [(0, 1. - fy), (1, fy)] {
            let (x, y) = (ix + dx, iy + dy);
            if x < 0 || y < 0 || x as usize >= g.width || y as usize >= g.height {
                continue;
            }
            let p = &g.rgba[(y as usize * g.width + x as usize) * 4..][..4];
            let a = p[3] as f32 / 255. * wx * wy;
            for c in 0..3 {
                out[c] += lut[p[c] as usize] * a;
            }
            out[3] += a;
        }
    }
    out
}
fn coordinate(p: Placement, u: f32, v: f32) -> [f32; 2] {
    let (sin, cos) = p.rotation_degrees.to_radians().sin_cos();
    let (dx, dy) = (u - p.centre[0], v - p.centre[1]);
    let x = (cos * dx + sin * dy) / p.size[0] + 0.5;
    let y = 0.5 - (-sin * dx + cos * dy) / p.size[1];
    [if p.flip { 1. - x } else { x }, y]
}
fn bounds(p: Placement, width: usize, height: usize) -> Result<[usize; 4], Box<dyn Error>> {
    let (s, c) = p.rotation_degrees.to_radians().sin_cos();
    let rx = (c.abs() * p.size[0] + s.abs() * p.size[1]) * 0.5;
    let ry = (s.abs() * p.size[0] + c.abs() * p.size[1]) * 0.5;
    let b = [
        p.centre[0] - rx,
        1. - p.centre[1] - ry,
        p.centre[0] + rx,
        1. - p.centre[1] + ry,
    ];
    if b.iter().any(|v| !v.is_finite() || !(0.0..=1.0).contains(v)) {
        return Err("number decal crosses atlas boundary".into());
    }
    Ok([
        (b[0] * width as f32).floor() as usize,
        (b[1] * height as f32).floor() as usize,
        ((b[2] * width as f32).ceil() as usize).min(width),
        ((b[3] * height as f32).ceil() as usize).min(height),
    ])
}
/// An opaque RGBA8 body texture as a BGRA DDS with its mip chain, filtered
/// in linear space (the team livery, `team_livery`).
pub(crate) fn opaque_dds(rgba: Vec<u8>, width: usize, height: usize) -> Vec<u8> {
    mip_dds(rgba, width, height, &table())
}
fn mip_rgba(mut rgba: Vec<u8>, width: usize, height: usize, lut: &[f32; 256]) -> (Vec<u8>, u32) {
    let (mut w, mut h, mut offset, mut levels) = (width, height, 0, 1);
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let next_offset = rgba.len();
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..3 {
                    let mut sum = 0.;
                    for dy in 0..2 {
                        for dx in 0..2 {
                            let at = offset
                                + (((y * 2 + dy).min(h - 1) * w + (x * 2 + dx).min(w - 1)) * 4)
                                + c;
                            sum += lut[rgba[at] as usize];
                        }
                    }
                    rgba.push(encoded(sum * 0.25));
                }
                rgba.push(255);
            }
        }
        (w, h, offset) = (nw, nh, next_offset);
        levels += 1;
    }
    (rgba, levels)
}

fn mip_dds(rgba: Vec<u8>, width: usize, height: usize, lut: &[f32; 256]) -> Vec<u8> {
    let (rgba, levels) = mip_rgba(rgba, width, height, lut);
    body_dds(rgba, width, height, levels)
}

fn body_dds(mut rgba: Vec<u8>, width: usize, height: usize, levels: u32) -> Vec<u8> {
    let base_size = width * height * 4;
    for p in rgba.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    Texture {
        id: b"numbered_body",
        width: width as u32,
        height: height as u32,
        format: Format::Bgra8,
        declared_mip_levels: levels - 1,
        base_blocks: &rgba[..base_size],
        remaining_data: &rgba[base_size..],
    }
    .validated_dds()
    .0
}

/// Digits over a part of a texture level: premultiplied linear colour and
/// coverage of each texel.
struct Overlay {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    texels: Vec<[f32; 4]>,
}

impl Overlay {
    fn digits(p: Placement, (width, height): (usize, usize), glyphs: &[&Glyph], lut: &[f32; 256]) -> Result<Self, Box<dyn Error>> {
        let [x0, y0, x1, y1] = bounds(p, width, height)?;
        let mut texels = Vec::with_capacity((x1 - x0) * (y1 - y0));
        for y in y0..y1 {
            for x in x0..x1 {
                let uv = coordinate(p, (x as f32 + 0.5) / width as f32, 1. - (y as f32 + 0.5) / height as f32);
                texels.push(if uv.iter().all(|v| (0.0..1.0).contains(v)) {
                    let across = uv[0] * glyphs.len() as f32;
                    sample(glyphs[across as usize], across.fract(), uv[1], lut)
                } else {
                    [0.; 4]
                });
            }
        }
        Ok(Self { x: x0, y: y0, w: x1 - x0, h: y1 - y0, texels })
    }

    /// The next coarser level of a texture; an axis that is one texel long stays.
    fn halved(&self, wide: bool, high: bool) -> Self {
        let (sx, sy) = (1 + usize::from(wide), 1 + usize::from(high));
        let (x, y) = (self.x / sx, self.y / sy);
        let (w, h) = ((self.x + self.w).div_ceil(sx) - x, (self.y + self.h).div_ceil(sy) - y);
        let mut texels = vec![[0.; 4]; w * h];
        for (i, texel) in self.texels.iter().enumerate() {
            let at = ((self.y + i / self.w) / sy - y) * w + (self.x + i % self.w) / sx - x;
            for (sum, v) in texels[at].iter_mut().zip(texel) {
                *sum += v / (sx * sy) as f32;
            }
        }
        Self { x, y, w, h, texels }
    }

    fn at(&self, x: usize, y: usize) -> Option<&[f32; 4]> {
        let (x, y) = (x.checked_sub(self.x).filter(|x| *x < self.w)?, y.checked_sub(self.y).filter(|y| *y < self.h)?);
        Some(&self.texels[y * self.w + x]).filter(|t| t[3] > 1. / 512.)
    }

    /// Draws the digits over one level. Blocks without a digit keep their bytes.
    fn draw(&self, level: &mut [u8], (width, height): (usize, usize), format: Format, lut: &[f32; 256]) {
        let over = |digit: &[f32; 4], c: usize, under: u8| encoded(digit[c] + lut[under as usize] * (1. - digit[3]));
        if format == Format::Bgra8 {
            for y in self.y..(self.y + self.h).min(height) {
                for x in self.x..(self.x + self.w).min(width) {
                    if let Some(digit) = self.at(x, y) {
                        let pixel = &mut level[(y * width + x) * 4..][..3];
                        for (c, value) in pixel.iter_mut().enumerate() {
                            *value = over(digit, 2 - c, *value);
                        }
                    }
                }
            }
            return;
        }
        let (size, colours) = if format == Format::Bc1 { (8, 0) } else { (16, 8) };
        let across = width.div_ceil(4);
        for by in self.y / 4..(self.y + self.h).min(height).div_ceil(4) {
            for bx in self.x / 4..(self.x + self.w).min(width).div_ceil(4) {
                let digits: [Option<&[f32; 4]>; 16] = std::array::from_fn(|i| self.at(bx * 4 + i % 4, by * 4 + i / 4));
                if digits.iter().all(Option::is_none) {
                    continue;
                }
                let block = &mut level[(by * across + bx) * size + colours..][..8];
                let under = crate::texture_upload::colour_block(block.first_chunk().unwrap(), format != Format::Bc1);
                let texels = std::array::from_fn(|i| {
                    std::array::from_fn(|c| digits[i].map_or(under[i][c], |digit| over(digit, c, under[i][c])))
                });
                block.copy_from_slice(&encode(&texels));
            }
        }
    }
}

/// The body livery with the number in every box, in its own format.
fn stamp(dds: &[u8], placements: &[Placement], glyphs: &BTreeMap<u8, Glyph>, number: Number) -> Result<Vec<u8>, Box<dyn Error>> {
    let head = header(dds).ok_or("unsupported or truncated body livery")?;
    if head.format == Format::Bc2 {
        return Err("unsupported body livery format".into());
    }
    let digits = number.digits().iter().map(|d| glyphs.get(d)).collect::<Option<Vec<_>>>().ok_or("number digit missing")?;
    let (mut width, mut height) = (head.size.0 as usize, head.size.1 as usize);
    let lut = table();
    let mut overlays = placements.iter()
        .map(|p| Overlay::digits(*p, (width, height), &digits, &lut))
        .collect::<Result<Vec<_>, _>>()?;
    let mut out = dds.to_vec();
    let mut offset = 128;
    for _ in 0..head.levels {
        let size = head.format.level_size(width as u32, height as u32);
        for overlay in &overlays {
            overlay.draw(&mut out[offset..offset + size], (width, height), head.format, &lut);
        }
        overlays = overlays.iter().map(|o| o.halved(width > 1, height > 1)).collect();
        (width, height, offset) = ((width / 2).max(1), (height / 2).max(1), offset + size);
    }
    Ok(out)
}

fn font(root: &Path) -> Result<BTreeMap<u8, Glyph>, Box<dyn Error>> {
    let bytes = super::read(&root.join("cars/user_liveries/numbers/font0.pssg"))?;
    let tree = pssg::read_tree(&bytes)?;
    let names: [String; 10] = std::array::from_fn(|i| format!("{i}.tga"));
    let ids: Vec<_> = names.iter().map(String::as_bytes).collect();
    let mut glyphs = BTreeMap::new();
    for t in texture::read_named(&tree, &ids)? {
        if t.format != Format::Bc3 || t.width > 512 || t.height > 512 {
            return Err("unsupported number font texture".into());
        }
        let rgba = super::texture_upload::decode_levels(t.base_blocks, t.width, t.height, 1, true).ok_or("invalid number glyph")?;
        glyphs.insert(t.id[0], Glyph { width: t.width as usize, height: t.height as usize, rgba });
    }
    Ok(glyphs)
}

/// A body livery with a number on it. A model without number boxes (the 911,
/// whose liveries bring their own) keeps its livery.
pub(crate) fn prepared(root: &Path, model: &CarModel, dds: &[u8], number: Number) -> Result<Vec<u8>, Box<dyn Error>> {
    let text = super::read(&grid_tools::install::resolve_case(root, &format!("cars/{}/decals.xml", model.stem())))?;
    let placements = grid_formats::car_decals::read_numbers(std::str::from_utf8(&text)?)?;
    stamp(dds, &placements, &font(root)?, number)
}

/// A car of the race as [`assign`] sees it.
#[derive(Clone, Copy, Debug)]
struct Entrant<'a> {
    /// `vehicle_livery.file_string`.
    file: &'a str,
    /// `vehicle_livery.number_on_livery`; -1 for a number in the artwork,
    /// `None` without a database row.
    own: Option<i32>,
    /// The team's number, for a car in the team livery.
    team: Option<i32>,
}

/// The number of every car, the player's first (0x5FF4D0). A number that is
/// taken moves on by one; cars in the same livery count on from the first of
/// them. The team-mate has the number after the player's.
fn assign(cars: &[Entrant], mate: Option<usize>) -> Vec<Option<u8>> {
    const OPEN: i32 = -1;
    const SHARED: i32 = -2;
    let mut numbers = vec![OPEN; cars.len()];
    let mut done = vec![false; cars.len()];
    let free = |numbers: &[i32], mut number: i32| {
        while number >= 0 && numbers.contains(&number) {
            number = (number + 1) % 100;
        }
        number
    };
    if let Some(player) = cars.first() {
        numbers[0] = player.team.or(player.own).unwrap_or(OPEN);
        done[0] = true;
        if player.team.is_none() {
            for i in 1..cars.len() {
                if cars[i].file == player.file {
                    numbers[i] = SHARED;
                }
            }
        } else if let Some(mate) = mate.filter(|m| (1..cars.len()).contains(m)) {
            numbers[mate] = (numbers[0] + 1) % 100;
            done[mate] = true;
        }
    }
    for i in 0..cars.len() {
        if done[i] || numbers[i] == SHARED {
            continue;
        }
        let Some(number) = cars[i].team.or(cars[i].own) else { continue };
        numbers[i] = free(&numbers, number);
        done[i] = true;
        if cars[i].team.is_none() {
            for j in i + 1..cars.len() {
                if !done[j] && cars[j].file == cars[i].file {
                    numbers[j] = SHARED;
                }
            }
        }
    }
    for i in 0..cars.len() {
        let mut number = numbers[i];
        for j in i + 1..cars.len() {
            if done[i] && !done[j] && cars[j].file == cars[i].file {
                if number >= 0 {
                    number = free(&numbers, (number + 1) % 100);
                }
                numbers[j] = number;
                done[j] = true;
            }
        }
    }
    // Civilian traffic wears `_user` rows without a team: the loader draws no number (0x6138D0).
    numbers.iter().zip(cars).map(|(&n, car)| {
        (n >= 0 && (car.team.is_some() || !car.file.ends_with("_user"))).then_some((n % 100) as u8)
    }).collect()
}

/// The number of a car whose player has another program (`online`).
#[derive(Clone, Copy, Default)]
pub(crate) struct Other {
    pub manual: Option<Number>,
    pub team: Option<Number>,
}

/// Which cars of the race get a number and from where.
pub(crate) struct Race<'a> {
    /// `vehicle_livery.file_string` of every car, the player's first.
    pub liveries: &'a [String],
    /// `--race-number` for the player.
    pub manual: Option<Number>,
    /// Off: only the manual number is drawn.
    pub source: bool,
    /// The team's number.
    pub team: Option<Number>,
    /// Cars that wear the team livery.
    pub painted: Vec<usize>,
    pub mate: Option<usize>,
    /// Car 1 is another player's: the number it has in its owner's game, from
    /// its team or chosen by hand, taken or not.
    pub other: Option<Other>,
    /// The liveries and models of rivals who only stand in the start scene
    /// (`race_start::drift_stage`); their textures are among the player's.
    pub staged: Vec<(&'a str, usize)>,
}

/// Draws the numbers of all cars. A car that cannot take one (a mod's body
/// texture, missing files) races without it.
pub(crate) fn apply(
    root: &Path,
    field: &super::Field,
    car: &mut super::Car,
    race: &Race,
    origins: &mut [Option<crate::car_load::LiveryOrigin>],
) -> Result<usize, Box<dyn Error>> {
    let db = grid_tools::read_database(root)?;
    let rows = grid_formats::livery_numbers::from_database(&db)?;
    let value = |number: Number| number.as_str().parse::<i32>().unwrap_or(-1);
    let banks = 1 + car.liveries.len();
    let entrants: Vec<_> = race.liveries.iter().map(String::as_str).take(banks).chain(race.staged.iter().map(|s| s.0)).enumerate().map(|(i, file)| {
        let own = grid_formats::livery_numbers::select(&rows, file).ok().map(|n| n.map_or(-1, value));
        Entrant {
            file,
            own: race.manual.filter(|_| i == 0).map(value).or(own),
            team: race.team.filter(|_| race.painted.contains(&i) && !(i == 0 && race.manual.is_some())).map(value),
        }
    }).collect();
    let mut numbers = assign(&entrants, race.mate);
    if let Some((other, entrant)) = race.other.zip(entrants.get(1)) {
        numbers[1] = other.team.map(value).or(entrant.own).filter(|n| *n >= 0).map(|n| (n % 100) as u8);
    }
    let mut drawn = 0;
    for (i, number) in numbers.into_iter().enumerate() {
        let manual = match i {
            0 => race.manual,
            1 if race.source => race.other.and_then(|other| other.manual),
            _ => None,
        };
        let number = match (number, manual) {
            (_, Some(manual)) => manual,
            (Some(n), _) if race.source => Number::two_digits(n),
            _ => continue,
        };
        let staged = i.checked_sub(race.liveries.len().min(banks)).and_then(|i| race.staged.get(i));
        let m = match staged {
            Some(&(_, model)) => Some(model),
            None => field.car_model.get(i).copied(),
        };
        let Some((m, model)) = m.and_then(|m| Some((m, field.models.get(m)?))) else { continue };
        let prefix = if car.track { super::model_prefix(m) } else { String::new() };
        let key = format!("{prefix}{}", model.texture("main"));
        if i == 0 && let Some(plain) = car.textures.get(&key) {
            // An opponent without a body of its own would fall back to the player's numbered one.
            for (bank, m) in car.liveries.iter_mut().zip(field.car_model.iter().skip(1)) {
                if *m == field.car_model[0] && !bank.contains_key(&key) {
                    bank.insert(key.clone(), plain.clone());
                }
            }
        }
        let bank = if i == 0 || staged.is_some() { &mut car.textures } else { &mut car.liveries[i - 1] };
        let stamped = bank.get(&key).ok_or_else(|| "no body livery".into()).and_then(|dds| prepared(root, model, dds, number));
        match stamped {
            Ok(dds) => {
                println!("car_race_number car={i} value={number} livery={}", entrants[i].file);
                if staged.is_none() && let Some(Some(origin)) = origins.get_mut(i) {
                    origin.record_number(&key, bank, number, &dds);
                }
                bank.insert(key, dds);
                drawn += 1;
            }
            Err(error) => eprintln!("race number skipped car={i} livery={}: {error}", entrants[i].file),
        }
    }
    Ok(drawn)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plain(size: usize) -> Vec<u8> {
        mip_dds(vec![255; size * size * 4], size, size, &table())
    }
    #[test]
    fn source_uv_quarter_turn_and_flip_do_not_reverse_v_twice() {
        let mut p = Placement {
            centre: [0.5, 0.5],
            size: [0.4, 0.4],
            rotation_degrees: 90.,
            flip: false,
        };
        let uv = coordinate(p, 0.6, 0.5);
        assert!((uv[0] - 0.5).abs() < 1e-6 && (uv[1] - 0.75).abs() < 1e-6);
        p.rotation_degrees = 0.;
        p.flip = true;
        assert!((coordinate(p, 0.6, 0.5)[0] - 0.25).abs() < 1e-6);
    }
    fn black(digit: u8) -> BTreeMap<u8, Glyph> {
        BTreeMap::from([(digit, Glyph { width: 2, height: 2, rgba: [0, 0, 0, 255].repeat(4) })])
    }
    /// Every level of a body livery as RGBA.
    fn levels(dds: &[u8]) -> Vec<u8> {
        let head = header(dds).unwrap();
        super::super::texture_upload::decode_format_levels(&dds[128..], head.size.0, head.size.1, head.levels, head.format).unwrap()
    }
    const SLOT: Placement = Placement { centre: [0.5, 0.5], size: [0.5, 0.5], rotation_degrees: 0., flip: false };

    #[test]
    fn a_digit_changes_only_its_box_and_a_failure_changes_nothing() {
        let dds = plain(8);
        let seven = Number::parse("7").unwrap();
        let out = stamp(&dds, &[SLOT], &black(b'7'), seven).unwrap();
        let pixels = levels(&out);
        for y in 0..8 {
            for x in 0..8 {
                let pixel = &pixels[(y * 8 + x) * 4..][..4];
                if (2..6).contains(&x) && (2..6).contains(&y) {
                    assert!(pixel[0] < 255);
                } else {
                    assert_eq!(pixel, [255, 255, 255, 255]);
                }
            }
        }
        let clear = BTreeMap::from([(b'7', Glyph { width: 2, height: 2, rgba: vec![0; 16] })]);
        assert_eq!(stamp(&dds, &[SLOT], &clear, seven).unwrap(), dds);
        assert!(stamp(&dds, &[Placement { centre: [0., 0.], ..SLOT }], &black(b'7'), seven).is_err());
        assert!(stamp(&dds, &[SLOT], &black(b'7'), Number::parse("8").unwrap()).is_err());
        assert!(stamp(&dds[..127], &[SLOT], &black(b'7'), seven).is_err());
    }

    /// BC1 and BC3 stay in their format, and only blocks under the box change,
    /// on every level.
    #[test]
    fn compressed_liveries_change_only_the_blocks_under_the_box() {
        const SIZE: usize = 64;
        for format in [Format::Bc1, Format::Bc3] {
            let (size, colours) = if format == Format::Bc1 { (8, 0) } else { (16, 8) };
            let mut data = Vec::new();
            let mut edge = SIZE;
            loop {
                for i in 0..edge.div_ceil(4) * edge.div_ceil(4) {
                    let mut block = vec![0x5a; size];
                    block[colours..].copy_from_slice(&encode(&[[200, 60 + (i % 7) as u8 * 20, 40]; 16]));
                    data.extend(block);
                }
                if edge == 1 { break }
                edge /= 2;
            }
            let first = format.level_size(SIZE as u32, SIZE as u32);
            let dds = Texture {
                id: b"body", width: SIZE as u32, height: SIZE as u32, format, declared_mip_levels: 6,
                base_blocks: &data[..first], remaining_data: &data[first..],
            }.validated_dds().0;
            let out = stamp(&dds, &[Placement { size: [0.25, 0.25], ..SLOT }], &black(b'7'), Number::parse("7").unwrap()).unwrap();
            assert_eq!((out.len(), &out[..128]), (dds.len(), &dds[..128]));
            let across = SIZE / 4;
            for (i, (a, b)) in dds[128..128 + first].chunks(size).zip(out[128..].chunks(size)).enumerate() {
                let inside = [i % across, i / across].iter().all(|v| (6..10).contains(v));
                assert_eq!(a != b, inside, "{format:?} block {i}");
                assert_eq!(a[..colours], b[..colours], "the alpha half stays");
            }
            let (before, after) = (levels(&dds), levels(&out));
            assert!(after[(32 * SIZE + 32) * 4] < 40);
            // The 8x8 level: the digit covers the four middle texels, each to 77 %:
            // a glyph's outer texels fade out over half their width.
            let level = 4 * (64 * 64 + 32 * 32 + 16 * 16);
            for i in 0..64 {
                let inside = [i % 8, i / 8].iter().all(|v| (3..5).contains(v));
                let (a, b) = (before[level + i * 4], after[level + i * 4]);
                if inside { assert!((90..110).contains(&b), "{i} {b}") } else if i % 8 < 2 { assert!(a.abs_diff(b) < 40, "{i} {a} {b}") }
            }
        }
    }

    /// The tables behind each case are the original's rule (0x5FF4D0).
    #[test]
    fn numbers_follow_the_original_rule() {
        let car = |file, own| Entrant { file, own, team: None };
        let some = |n: &[i32]| n.iter().map(|n| u8::try_from(*n).ok()).collect::<Vec<_>>();
        // A shared number moves on by one, past every number that is taken; -1 draws nothing.
        assert_eq!(assign(&[car("a_00", Some(7)), car("b_00", Some(7)), car("c_00", Some(8)), car("d_00", Some(-1)), car("e_00", Some(8))], None),
            some(&[7, 8, 9, -1, 10]));
        assert_eq!(assign(&[car("a_00", Some(99)), car("b_00", Some(99)), car("c_00", Some(0))], None), some(&[99, 0, 1]));
        // Cars in one livery count on from the first of them, after all others have theirs.
        assert_eq!(assign(&[car("a_00", Some(5)), car("a_00", Some(5)), car("b_00", Some(6)), car("a_00", Some(5)), car("b_00", Some(6))], None),
            some(&[5, 7, 6, 8, 9]));
        assert_eq!(assign(&[car("a_00", Some(-1)), car("a_00", Some(-1))], None), some(&[-1, -1]));
        // The team livery: the profile's number, and the next for the team-mate.
        let team = |file| Entrant { file, own: Some(-1), team: Some(99) };
        assert_eq!(assign(&[team("a_user"), car("b_00", Some(0)), team("a_user")], Some(2)), some(&[99, 1, 0]));
        // Traffic wears `_user` rows and has no number; no database row, no number.
        assert_eq!(assign(&[car("a_00", Some(3)), car("b_user", Some(0)), car("c_00", None)], None), some(&[3, -1, -1]));
        assert_eq!(assign(&[], None), some(&[]));
        assert_eq!(Number::two_digits(7).as_str(), "07");
    }
    #[test]
    fn generated_mips_average_in_linear_light_and_keep_alpha_opaque() {
        let rgba = [
            [0, 0, 0, 255],
            [255, 255, 255, 255],
            [0, 0, 0, 255],
            [255, 255, 255, 255],
        ]
        .concat();
        let dds = mip_dds(rgba, 2, 2, &table());
        assert_eq!(&dds[144..148], [188, 188, 188, 255]);
        assert_eq!(u32::from_le_bytes(dds[28..32].try_into().unwrap()), 2);
    }
    #[test]
    fn a_number_keeps_the_authored_coarser_levels_around_it() {
        let mut chain = [200, 200, 200, 255].repeat(64);
        let authored = [92, 85, 110, 255];
        chain.extend(authored.repeat(16 + 4 + 1));
        let dds = body_dds(chain, 8, 8, 4);
        let slot = Placement { centre: [0.25, 0.75], ..SLOT };
        let mip = levels(&stamp(&dds, &[slot], &black(b'7'), Number::parse("7").unwrap()).unwrap());
        assert_eq!(mip.len(), 4 * (64 + 16 + 4 + 1));
        assert_eq!(&mip[4 * 79..4 * 80], authored);
        assert_eq!(&mip[4 * 83..4 * 84], authored);
        let stamped = &mip[4 * 69..4 * 70];
        assert!(stamped[0] < authored[0]);
        assert_eq!(stamped[3], 255);
    }
    fn field_car(textures: BTreeMap<String, Vec<u8>>) -> crate::Car {
        crate::Car {
            parts: Vec::new(),
            textures,
            bindings: BTreeMap::new(),
            decal_materials: Default::default(),
            object_glass_materials: Default::default(),
            object_two_sided_materials: Default::default(),
            object_reversed_csm_materials: Default::default(),
            object_opaque_csm_materials: Default::default(),
            no_env_pass_materials: Default::default(),
            mapped_ornaments: Default::default(),
            garage_surfaces: Default::default(),
            object_emissive_materials: Default::default(),
            object_laser_materials: Default::default(),
            emissive_time: 0.,
            center: bevy::prelude::Vec3::ZERO,
            radius: 1.,
            track: true,
            liveries: vec![BTreeMap::new()],
            low_lods: Vec::new(),
            ornament_lods: Default::default(),
            reflections: Default::default(),
            piece_skins: Default::default(),
            lamp_associations: Default::default(),
        }
    }

    fn race(liveries: &[String]) -> Race<'_> {
        Race { liveries, manual: None, source: true, team: None, painted: Vec::new(), mate: None, other: None, staged: Vec::new() }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_car_gets_its_own_number_and_a_bare_bank_never_the_players() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"));
        let key = "car0/lac_main.tga".to_owned();
        let field = crate::Field { models: vec![CarModel::new("lac").unwrap()], car_model: vec![0, 0, 0] };
        let mut car = field_car(BTreeMap::from([(key.clone(), plain(128)), ("sentinel".to_owned(), vec![1, 2, 3])]));
        car.liveries = vec![BTreeMap::from([(key.clone(), plain(128))]), BTreeMap::new()];
        let before = car.textures.clone();
        let mut origins = [0, 1, 1].map(|index| crate::car_load::LiveryOrigin::installed(&root, &field.models[0], Some(0), index, &before));
        // 01 and 25; the third car has a livery without a database row.
        let files = ["lac_00", "lac_01", "lac_77"].map(str::to_owned);
        assert_eq!(apply(&root, &field, &mut car, &race(&files), &mut origins).unwrap(), 2);
        for (bank, number) in [(&car.textures, "01"), (&car.liveries[0], "25")] {
            assert!(bank[&key] == prepared(&root, &field.models[0], &before[&key], Number::parse(number).unwrap()).unwrap(), "{number}");
        }
        assert!(car.liveries[1][&key] == before[&key]);
        assert_eq!(car.textures["sentinel"], [1, 2, 3]);
        // Off, with a number of the player's own.
        car.textures = before.clone();
        let own = Race { manual: Some(Number::parse("123").unwrap()), source: false, ..race(&files) };
        assert_eq!(apply(&root, &field, &mut car, &own, &mut origins).unwrap(), 1);
        assert!(car.textures[&key] == prepared(&root, &field.models[0], &before[&key], Number::parse("123").unwrap()).unwrap());
    }

    /// Every car with a number in the database takes it on every livery:
    /// only blocks under the boxes change, and the digits are there.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn all_installed_liveries_take_their_numbers() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"));
        let db = grid_tools::read_database(&root).unwrap();
        let (mut done, mut bare) = (0, std::collections::BTreeSet::new());
        for row in grid_formats::livery_numbers::from_database(&db).unwrap() {
            let (Some(number), Some((stem, index))) = (row.number, row.file.split_once('_')) else { continue };
            let Ok(index) = index.parse::<usize>() else { continue };
            let model = CarModel::new(stem).unwrap();
            let bank = crate::car_load::load_livery(&root, &model, 0, index).unwrap_or_else(|e| panic!("{}: {e}", row.file));
            let dds = &bank[&format!("car0/{}", model.texture("main"))];
            let number = Number::two_digits(number.as_str().parse().unwrap());
            let out = prepared(&root, &model, dds, number).unwrap_or_else(|e| panic!("{}: {e}", row.file));
            assert_eq!(out.len(), dds.len(), "{}", row.file);
            let head = header(dds).unwrap();
            let (w, h) = (head.size.0 as usize, head.size.1 as usize);
            let text = grid_formats::game_fs::read_to_string(root.join(format!("cars/{stem}/decals.xml"))).unwrap();
            let boxes: Vec<_> = grid_formats::car_decals::read_numbers(&text).unwrap().iter().map(|p| bounds(*p, w, h).unwrap()).collect();
            if boxes.is_empty() {
                bare.insert(stem.to_owned());
                continue;
            }
            let (a, b) = (levels(dds), levels(&out));
            let mut changes = vec![0; boxes.len()];
            for i in (0..w * h).filter(|i| a[i * 4..i * 4 + 3] != b[i * 4..i * 4 + 3]) {
                let (x, y) = (i % w, i / w);
                let k = boxes.iter().position(|b| (b[0] / 4 * 4..b[2].next_multiple_of(4)).contains(&x) && (b[1] / 4 * 4..b[3].next_multiple_of(4)).contains(&y));
                changes[k.unwrap_or_else(|| panic!("{} changed at {x},{y}", row.file))] += 1;
            }
            assert!(changes.iter().all(|n| *n > 100), "{} {changes:?}", row.file);
            done += 1;
        }
        println!("numbered liveries {done}, no boxes {bare:?}");
        assert!(done > 150 && bare.is_empty(), "{done} {bare:?}");
    }

    #[test]
    #[ignore = "requires the installed model, livery, number and decal banks"]
    fn reflected_designs_follow_car_indices_and_keep_custom_art() {
        use crate::car_load::{LiveryOrigin, load_livery, low_livery_banks, low_lod, model_prefix};
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let field = crate::Field {
            models: vec![CarModel::new("lac").unwrap(), CarModel::new("nsx").unwrap()],
            car_model: vec![0, 1, 1, 1],
        };
        let player = &field.models[0];
        let rival = &field.models[1];
        let mut car = field_car(load_livery(&root, player, 0, 1).unwrap());
        car.liveries = [3, 1, 1].map(|n| load_livery(&root, rival, 1, n).unwrap()).into();
        let mut origins = vec![LiveryOrigin::installed(&root, player, Some(0), 1, &car.textures)];
        for (i, n) in [3, 1, 1].into_iter().enumerate() {
            origins.push(LiveryOrigin::installed(&root, rival, Some(1), n, &car.liveries[i]));
        }
        for (m, model) in field.models.iter().enumerate() {
            let prefix = model_prefix(m);
            let bindings = BTreeMap::from([(format!("{prefix}Wheel"), model.texture("wheel_tm"))]);
            let lod = low_lod(&root, model, bevy::prelude::Mat4::IDENTITY, &prefix, &bindings);
            assert!(!lod.parts.is_empty());
            car.low_lods.push(lod);
        }
        let key = "car1/nsx_main.tga";
        car.liveries[2].get_mut(key).unwrap()[128] ^= 1;
        let team = car.liveries[2].clone();
        let stock = low_livery_banks(&root, &car, &field, &origins, true);
        assert_eq!(stock.len(), 4);
        let dry = low_livery_banks(&root, &car, &field, &origins, false);
        assert!(dry[0].is_empty() && !dry[1].contains_key("car1/nsx_cabin.tga"));
        assert!(stock[1].contains_key("car1/nsx_cabin.tga"));
        let files = ["lac_01", "nsx_03", "nsx_01", "nsx_01"].map(str::to_owned);
        assert_eq!(apply(&root, &field, &mut car, &race(&files), &mut origins).unwrap(), 4);
        let stamped = low_livery_banks(&root, &car, &field, &origins, true);
        for (k, number) in ["25", "23", "16"].into_iter().enumerate() {
            let m = field.car_model[k];
            let model = &field.models[m];
            let body = format!("{}{}", model_prefix(m), model.texture("main"));
            let expected = prepared(&root, model, &stock[k][&body], Number::parse(number).unwrap()).unwrap();
            assert!(stamped[k][&body] == expected);
        }
        // Art of its own in a database livery takes the number too, but only its high body has it.
        assert!(car.liveries[2][key] == prepared(&root, rival, &team[key], Number::parse("17").unwrap()).unwrap());
        assert!(!stamped[3].contains_key(key));
        assert!(stamped[3]["car1/nsx_wheel_tm.tga"] == stock[3]["car1/nsx_wheel_tm.tga"]);
        car.liveries[0].get_mut(key).unwrap()[128] ^= 1;
        origins[0].as_mut().unwrap().exclude_overrides(&["car0/lac_wheel_tm.tga".to_owned()].into());
        origins[2] = None;
        let edited = low_livery_banks(&root, &car, &field, &origins, true);
        assert!(!edited[0].contains_key("car0/lac_wheel_tm.tga"));
        assert!(!edited[1].contains_key(key) && edited[2].is_empty() && edited[3] == stamped[3]);
    }
}
