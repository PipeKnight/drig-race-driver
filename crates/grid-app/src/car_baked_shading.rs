//! The cars' shaded recesses without their reflection layer (row 670).
//!
//! The original's car programs multiply the lit paint, metal, tyre and
//! underbody colours by the occlusion of the car's packed map (green of
//! `main_m1`, `wheel_tm_m1`, `tread_tm_m1`, `lights_m1`, by
//! `OcclusionMapScale`), and darken metal toward grazing angles
//! (docs/CAR_REFLECTIONS.md). The port draws those programs as the reflection
//! layer (`car_reflection_overlay`). Where that layer is not drawn, the phone's
//! look and `--car-reflections off`, the engine bay, the inside of the bumpers
//! and the rims showed their nearly white colour maps as they are.
//!
//! There the same product goes into the colour maps once, at load: both maps
//! share the UVs, and the programs multiply encoded values, as here. A frame
//! costs nothing, and a map keeps its size and format. The angle and the
//! environment are not known at load and take mean values ([`Shade`]). With
//! the layer drawn nothing changes. Turning the layer on again during a race
//! (the Performance test) darkens the recesses twice until the next race.
//! `GRID_BAKED_CAR_SHADING=0` leaves the maps as shipped.

use crate::livery_borders::{coverage, encode, header};
use bevy::prelude::Mesh;
use grid_formats::texture::Format;
use std::collections::BTreeMap;

/// AUTHORED: the reflected surroundings as a share of a lit white surface: the
/// sides and the inner parts mostly face the road and the scenery.
const SURROUNDINGS: f32 = 0.3;
/// AUTHORED: how far the mean view goes from `FresnelMin` to `FresnelMax`.
const GRAZING: f32 = 0.15;

/// The paint program's terms with their means for the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shade {
    /// `OcclusionMapScale`.
    occlusion: f32,
    /// `SpecularValues` z: the reflection's floor under the occlusion.
    floor: f32,
    /// What metal keeps of its colour.
    metal: f32,
    /// The share of the colour that the reflection replaces.
    mirror: f32,
    /// The reflected colour, encoded 0 to 1.
    reflected: f32,
}

impl Shade {
    /// Leaves the colour as it is.
    const OPEN: Self = Self { occlusion: 0., floor: 0., metal: 1., mirror: 0., reflected: 0. };

    /// `paint`: the metallic falloff, `FresnelMin`, `FresnelMax` and
    /// `EnvironmentColour` of the paint program.
    pub(crate) fn new(occlusion: f32, floor: f32, paint: Option<(f32, f32, f32, f32)>) -> Self {
        let (falloff, min, max, environment) = paint.unwrap_or((1., 0., 0., 0.));
        // The mean of saturate(n·v + falloff) over what a viewer sees of a
        // round part, where n·v = x has the density 2x.
        let c = (1. - falloff).clamp(0., 1.);
        Self {
            occlusion,
            floor,
            metal: 2. * (c * c * c / 3. + falloff * c * c / 2.) + 1. - c * c,
            mirror: (min + GRAZING * (max - min)).clamp(0., 1.),
            reflected: (SURROUNDINGS * environment).clamp(0., 1.),
        }
    }

    /// What the colour is multiplied by, and what is added to it (0 to 255),
    /// for a texel's packed green and alpha.
    fn at(&self, green: f32, gate: f32) -> [f32; 2] {
        let occlusion = (1. + self.occlusion * (green - 1.)).clamp(0., 1.);
        let metal = ((gate - 0.3) * 8.).clamp(0., 1.);
        let mirror = self.mirror * (2. * gate).min(1.);
        [
            occlusion * (1. + metal * (self.metal - 1.)) * (1. - mirror),
            255. * mirror * self.reflected * (occlusion + self.floor).min(1.),
        ]
    }
}

/// An RGBA8 level of a packed map.
struct Map {
    w: usize,
    h: usize,
    texels: Vec<u8>,
}

impl Map {
    fn read(dds: &[u8]) -> Option<Vec<Self>> {
        let head = header(dds)?;
        let (w, h) = head.size;
        let mut texels = crate::texture_upload::decode_format_levels(&dds[128..], w, h, head.levels, head.format)?;
        Some((0..head.levels).map(|l| {
            let (w, h) = ((w >> l).max(1) as usize, (h >> l).max(1) as usize);
            let rest = texels.split_off(w * h * 4);
            Map { w, h, texels: std::mem::replace(&mut texels, rest) }
        }).collect())
    }

    /// The terms at a texel of a `w` x `h` level of the colour map.
    fn terms(&self, x: usize, y: usize, (w, h): (usize, usize), shade: Shade) -> [f32; 2] {
        let at = ((2 * y + 1) * self.h / (2 * h) * self.w + (2 * x + 1) * self.w / (2 * w)) * 4;
        shade.at(f32::from(self.texels[at + 1]) / 255., f32::from(self.texels[at + 3]) / 255.)
    }
}

/// Darkens the cars' colour maps when the reflection layer is not drawn. Call
/// it after the last use of the banks' original bytes.
pub(crate) fn apply(car: &mut crate::Car, field: &crate::Field, layer_drawn: bool) {
    if layer_drawn || crate::dev::var("GRID_BAKED_CAR_SHADING").as_deref() == Ok("0") {
        return;
    }
    let start = std::time::Instant::now();
    let wanted = wanted(car, field);
    let mut jobs = Vec::new();
    let mut owners = BTreeMap::new();
    for (key, want) in &wanted {
        // An opponent's livery bank has its own packed map; what it lacks is
        // shared with its model's first car.
        let shared = car.textures.get(&want.packed);
        let banks = std::iter::once((None, &car.textures)).chain(car.liveries.iter().enumerate().map(|(i, b)| (Some(i), b)));
        for (bank, textures) in banks {
            let Some((dds, packed)) = textures.get(key).zip(textures.get(&want.packed).or(shared)) else { continue };
            let Some(head) = header(dds) else { continue };
            owners.entry((key, head.size)).or_insert_with(|| {
                let first = crate::texture_upload::skipped_levels(head.size.0, head.size.1, head.levels);
                Owners::new(&want.uses, ((head.size.0 >> first).max(1), (head.size.1 >> first).max(1)))
            });
            jobs.push((bank, key, head.size, dds, packed));
        }
    }
    let most = if crate::mobile::enabled() { 4 } else { 8 };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, most);
    let share = jobs.len().div_ceil(threads).max(1);
    let done: Vec<_> = std::thread::scope(|scope| {
        let workers: Vec<_> = jobs.chunks(share).map(|chunk| {
            let owners = &owners;
            scope.spawn(move || chunk.iter().filter_map(|(bank, key, size, dds, packed)| {
                Some((*bank, (*key).clone(), shade(dds, &Map::read(packed)?, owners.get(&(*key, *size))?)?))
            }).collect::<Vec<_>>())
        }).collect();
        workers.into_iter().flat_map(|w| w.join().unwrap_or_default()).collect()
    });
    println!("car_baked_shading textures={:?}", wanted.keys().collect::<Vec<_>>());
    let (count, total) = (done.len(), jobs.len());
    for (bank, key, dds) in done {
        match bank {
            None => car.textures.insert(key, dds),
            Some(i) => car.liveries[i].insert(key, dds),
        };
    }
    println!("car_baked_shading maps={count} of={total} ms={:.0}", start.elapsed().as_secs_f64() * 1e3);
}

/// What darkens one colour map: its packed map's key, and the terms and the
/// meshes of each material that draws it.
struct Want<'a> {
    packed: String,
    uses: BTreeMap<&'a str, (Shade, Vec<&'a Mesh>)>,
}

/// The pairing of `car_reflection_overlay`, where a colour map has its own
/// packed map (`lac_main.tga` and `lac_main_m1.tga`). Whatever else the map
/// holds keeps its texels: glass, materials without the program, and the lamp
/// reflectors, which the lamp materials light themselves.
fn wanted<'a>(car: &'a crate::Car, field: &crate::Field) -> BTreeMap<String, Want<'a>> {
    let mut wanted: BTreeMap<String, Want> = BTreeMap::new();
    for part in car.parts.iter().chain(car.low_lods.iter().flat_map(|l| l.parts.iter().map(|p| &p.1))) {
        let material = &part.material;
        if car.track && crate::part_model(material).is_none() {
            continue;
        }
        let index = crate::part_model(material).unwrap_or(0);
        let role = material.rsplit('/').next().unwrap_or(material);
        let (Some(texture), Some(model)) = (car.bindings.get(material), field.models.get(index)) else { continue };
        let packed = packed_name(texture);
        let terms = car.reflections.get(material).and_then(|controls| {
            let map = controls.general_packed_map(role).map_or("main_m1", |map| map.suffix());
            packed.ends_with(&model.texture(map)).then(|| controls.baked(role))?
        });
        let want = wanted.entry(texture.clone()).or_insert_with(|| Want { packed, uses: BTreeMap::new() });
        want.uses.entry(material).or_insert_with(|| (terms.unwrap_or(Shade::OPEN), Vec::new())).1.push(&part.mesh);
    }
    wanted.retain(|_, want| want.uses.values().any(|(shade, _)| *shade != Shade::OPEN));
    wanted
}

/// The packed map of a colour map, by the game's naming.
fn packed_name(texture: &str) -> String {
    texture.strip_suffix(".tga").map_or_else(String::new, |stem| format!("{stem}_m1.tga"))
}

/// Which material draws each texel of a colour map. One atlas holds the paint,
/// the bare and the shiny metal, whose terms differ.
struct Owners {
    size: (usize, usize),
    shades: Vec<Shade>,
    texels: Vec<u8>,
}

impl Owners {
    /// No material here.
    const NONE: u8 = u8::MAX;

    fn new(uses: &BTreeMap<&str, (Shade, Vec<&Mesh>)>, size: (u32, u32)) -> Self {
        let (w, h) = (size.0 as usize, size.1 as usize);
        let mut texels = vec![Self::NONE; w * h];
        let mut shades = Vec::new();
        for (shade, meshes) in uses.values().take(usize::from(Self::NONE)) {
            if let Some(mask) = coverage(meshes, size) {
                for (texel, covered) in texels.iter_mut().zip(mask) {
                    if covered == 255 {
                        *texel = shades.len() as u8;
                    }
                }
            }
            shades.push(*shade);
        }
        // Filtering reaches past a panel's edge: the neighbours belong to it.
        for _ in 0..2 {
            let before = texels.clone();
            for (i, texel) in texels.iter_mut().enumerate().filter(|(_, t)| **t == Self::NONE) {
                let (x, y) = (i % w, i / w);
                let near = [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1),
                    (y > 0).then(|| i - w), (y + 1 < h).then_some(i + w)];
                if let Some(owner) = near.into_iter().flatten().map(|n| before[n]).find(|o| *o != Self::NONE) {
                    *texel = owner;
                }
            }
        }
        Self { size: (w, h), shades, texels }
    }

    fn at(&self, x: usize, y: usize, (w, h): (usize, usize)) -> Shade {
        let texel = self.texels[(2 * y + 1) * self.size.1 / (2 * h) * self.size.0 + (2 * x + 1) * self.size.0 / (2 * w)];
        self.shades.get(usize::from(texel)).copied().unwrap_or(Shade::OPEN)
    }
}

/// The colour map with its packed map's terms, in its own format. The levels
/// that the phone's mip skip never uploads stay as they are.
fn shade(dds: &[u8], maps: &[Map], owners: &Owners) -> Option<Vec<u8>> {
    let head = header(dds)?;
    let (w, h) = head.size;
    let stored = crate::texture_upload::decode_format_levels(&dds[128..], w, h, head.levels, head.format)?;
    let first = crate::texture_upload::skipped_levels(w, h, head.levels);
    let mut out = dds.to_vec();
    let (mut from, mut to) = (0, 128);
    for l in 0..head.levels {
        let (lw, lh) = ((w >> l).max(1), (h >> l).max(1));
        let bytes = head.format.level_size(lw, lh);
        let size = (lw as usize, lh as usize);
        if l >= first {
            // The packed map's level of this size, or its finest one.
            let map = maps.iter().find(|m| m.w <= size.0 && m.h <= size.1).unwrap_or(maps.last()?);
            level(&mut out[to..to + bytes], &stored[from..from + size.0 * size.1 * 4], size, head.format,
                  |x, y| map.terms(x, y, size, owners.at(x, y, size)));
        }
        from += size.0 * size.1 * 4;
        to += bytes;
    }
    Some(out)
}

fn apply_terms(colour: u8, [keep, add]: [f32; 2]) -> u8 {
    (f32::from(colour) * keep + add).round() as u8
}

fn level(
    out: &mut [u8],
    texels: &[u8],
    (w, h): (usize, usize),
    format: Format,
    terms: impl Fn(usize, usize) -> [f32; 2],
) {
    if format == Format::Bgra8 {
        for (i, texel) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let t = terms(i % w, i / w);
            for c in &mut texel[..3] {
                *c = apply_terms(*c, t);
            }
        }
        return;
    }
    let (block, colour) = if format == Format::Bc1 { (8, 0) } else { (16, 8) };
    let across = w.div_ceil(4);
    for (i, bytes) in out.chunks_exact_mut(block).enumerate() {
        let at = |t: usize| ((i % across * 4 + t % 4).min(w - 1), (i / across * 4 + t / 4).min(h - 1));
        let all: [[f32; 2]; 16] = std::array::from_fn(|t| {
            let (x, y) = at(t);
            terms(x, y)
        });
        if all.iter().all(|t| t[0] > 0.996 && t[1] < 0.5) {
            continue;
        }
        let shaded: [[u8; 3]; 16] = std::array::from_fn(|t| {
            let (x, y) = at(t);
            let k = (y * w + x) * 4;
            std::array::from_fn(|c| apply_terms(texels[k + c], all[t]))
        });
        bytes[colour..colour + 8].copy_from_slice(&encode(&shaded));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dds(w: u32, h: u32, code: &[u8; 4], blocks: &[u8]) -> Vec<u8> {
        let mut d = vec![0; 128];
        d[..4].copy_from_slice(b"DDS ");
        for (at, v) in [(4, 124), (12, h), (16, w), (28, 1), (76, 32), (80, 4u32)] {
            d[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        d[84..88].copy_from_slice(code);
        d.extend_from_slice(blocks);
        d
    }

    fn texels(dds: &[u8]) -> Vec<u8> {
        let head = header(dds).unwrap();
        crate::texture_upload::decode_format_levels(&dds[128..], head.size.0, head.size.1, 1, head.format).unwrap()
    }

    fn all(shade: Shade) -> Owners {
        Owners { size: (1, 1), shades: vec![shade], texels: vec![0] }
    }

    #[test]
    fn each_material_of_an_atlas_has_its_own_terms() {
        use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology};
        let half = |x0: f32, x1: f32| {
            Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default()).with_inserted_attribute(
                Mesh::ATTRIBUTE_UV_0,
                vec![[x0, 0.], [x1, 0.], [x1, 1.], [x0, 0.], [x1, 1.], [x0, 1.]],
            )
        };
        let (metal, bare) = (half(0., 0.25), half(0.5, 1.));
        let dark = Shade::new(1., 0., None);
        let uses = BTreeMap::from([("a", (dark, vec![&metal])), ("b", (Shade::OPEN, vec![&bare]))]);
        let owners = Owners::new(&uses, (16, 16));
        assert_eq!(owners.at(1, 8, (16, 16)), dark);
        assert_eq!(owners.at(5, 8, (16, 16)), dark, "two texels past the edge");
        assert_eq!(owners.at(12, 8, (16, 16)), Shade::OPEN);
        // The same place on a coarser level.
        assert_eq!(owners.at(0, 1, (4, 4)), dark);
    }

    #[test]
    fn a_recess_is_dark_and_an_open_panel_keeps_its_bytes() {
        // A white 8x4 map: the left block lies in a recess, the right one is open.
        let white = [255, 255, 255, 255, 0, 0, 0, 0];
        let map = dds(8, 4, b"DXT1", &[white, white].concat());
        let packed = Map {
            w: 2,
            h: 1,
            texels: vec![0, 51, 0, 0, 0, 255, 0, 0],
        };
        let out = shade(&map, std::slice::from_ref(&packed), &all(Shade::new(1., 0., None))).unwrap();
        assert_eq!(out.len(), map.len());
        assert_eq!(out[136..], map[136..], "open blocks keep their bytes");
        let shaded = texels(&out);
        assert!(shaded[0].abs_diff(51) <= 4, "{}", shaded[0]);
        // Half the scale leaves half the light the map takes away.
        let half = texels(&shade(&map, &[packed], &all(Shade::new(0.5, 0., None))).unwrap());
        assert!(half[0].abs_diff(153) <= 4, "{}", half[0]);
    }

    #[test]
    fn a_colour_map_names_its_packed_map() {
        assert_eq!(packed_name("car0/lac_main.tga"), "car0/lac_main_m1.tga");
        assert_eq!(packed_name("lac_wheel_tm.tga"), "lac_wheel_tm_m1.tga");
    }

    #[test]
    fn metal_is_darker_than_paint() {
        // The tuned rims: falloff 0.06, Fresnel 0.29 to 0.40.
        let rim = Shade::new(1., 0.25, Some((0.06, 0.29, 0.40, 1.)));
        let white = |gate| apply_terms(255, rim.at(1., gate));
        assert_eq!(white(0.), 255);
        assert!((135..165).contains(&white(1.)), "{}", white(1.));
        // Without the metal term the falloff takes nothing away.
        assert_eq!(Shade::new(1., 0., None).at(1., 1.), [1., 0.]);
        // The reflection fades in a recess too.
        assert!(apply_terms(255, rim.at(0., 1.)) < 20);
    }
}
