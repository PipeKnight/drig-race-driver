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
//! environment are not known at load and take mean values ([`Shade`]).
//!
//! The pressed ribs, edges and bolts of the bare metal exist only in the body
//! normal map (`main_nm`), which the phone does not sample. So the light of the
//! car's programs on the mapped normal goes into the map as well, as a share of
//! the light on the smooth panel, averaged over the car's headings ([`Light`],
//! row 696). Their warm colour is the track's sun, which the baseline draws
//! white; it belongs to the sunlight, not to the map, because it ends where the
//! shade begins: [`SunTint`] gives it to the metal of the body. Rims, tyres and
//! brake discs, which have their own maps, keep the white sun and exactly the
//! maps of row 670: warm wheels looked wrong to the owner on the phone. With
//! the layer drawn nothing changes. Turning the layer on again during a race
//! (the Performance test) darkens the recesses twice until the next race.
//! `GRID_BAKED_CAR_SHADING=0` leaves the maps as shipped, and
//! `GRID_CAR_RELIEF=0` leaves out the light on the normal map and takes two
//! levels from the body atlas again (`texture_upload::image_car`).

use crate::livery_borders::{coverage, encode, header};
use bevy::{math::Vec3Swizzles, prelude::{Color, Mesh, Vec2, Vec3}};
use grid_formats::texture::Format;
use std::collections::{BTreeMap, BTreeSet};

/// AUTHORED: the reflected surroundings as a share of a lit white surface: the
/// sides and the inner parts mostly face the road and the scenery.
const SURROUNDINGS: f32 = 0.3;
/// AUTHORED: how far the mean view goes from `FresnelMin` to `FresnelMax`.
const GRAZING: f32 = 0.15;
/// AUTHORED: the mean n·v of the viewers in front of a panel.
const FACING: f32 = 2. / 3.;
/// AUTHORED: the encoded brightness of bare metal in white light.
const METAL: f32 = 0.4;

/// The track's light on the cars, averaged over their headings.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Light {
    /// The sun's, the back light's and the ambient colour.
    colours: [Vec3; 3],
    /// The sine of the sun's height.
    height: f32,
}

impl Default for Light {
    /// Donington's clear day, for a track without its own light.
    fn default() -> Self {
        Self {
            colours: [Vec3::new(2.16, 1.86, 1.24), Vec3::new(0.30, 0.22, 0.12), Vec3::new(0.12, 0.15, 0.26)],
            height: 0.575,
        }
    }
}

impl Light {
    pub(crate) fn new((colours, height): ([Vec3; 3], f32)) -> Self {
        Self { colours, height: height.clamp(-1., 1.) }
    }

    /// The sun's share on a normal from its height and, at most, its heading.
    fn shares(&self, n: Vec3) -> (f32, f32) {
        (n.y * self.height, n.xz().length() * (1. - self.height * self.height).sqrt())
    }

    /// The source programs' sun, back and ambient light on a normal.
    fn on(&self, n: Vec3) -> Vec3 {
        let (a, b) = self.shares(n);
        let sun = if a >= b { a } else if a <= -b { 0. } else {
            (a * (-a / b).acos() + (b * b - a * a).sqrt()) / std::f32::consts::PI
        };
        let [direct, back, ambient] = self.colours;
        direct * sun + back * 0.5 * (1. - a) + ambient
    }

    /// The sun's colour on bare metal without its brightness, linear. White
    /// where the sun gives no light.
    fn sun(&self) -> Vec3 {
        // The programs' values are encoded, and their 8-bit target clips.
        let sun = (METAL * self.colours[0]).clamp(Vec3::ZERO, Vec3::ONE).powf(2.2);
        let light = luminance(sun);
        if light < 1e-3 { Vec3::ONE } else { sun / light }
    }
}

/// The brightness of [`Light::on`], which depends on the normal's height alone.
struct Brightness([f32; 129]);

impl Brightness {
    fn new(light: &Light) -> Self {
        Self(std::array::from_fn(|i| {
            let y = i as f32 / 64. - 1.;
            luminance(light.on(Vec3::new((1. - y * y).max(0.).sqrt(), y, 0.)))
        }))
    }

    fn on(&self, n: Vec3) -> f32 {
        let at = (n.y.clamp(-1., 1.) + 1.) * 64.;
        let i = (at as usize).min(127);
        self.0[i] + (self.0[i + 1] - self.0[i]) * (at - i as f32)
    }
}

/// `f` of every item, by at most `threads` threads.
fn spread<T: Sync, R: Send>(threads: usize, items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut done: Vec<_> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads.min(items.len())).map(|_| scope.spawn(|| {
            let mut out = Vec::new();
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(item) = items.get(i) else { return out };
                out.push((i, f(item)));
            }
        })).collect();
        workers.into_iter().flat_map(|w| w.join().expect("car shading worker")).collect()
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, r)| r).collect()
}

/// The colour that the sun gives the metal and the inner parts of a car's body
/// where the reflection layer is not drawn. The baseline's sun is white. Body
/// paint keeps that: it is so bright in the original that the sun clips it to
/// white, and it mirrors the sky. So do rims, tyres and brake discs (owner,
/// 26 December 2026).
#[derive(bevy::prelude::Resource)]
pub(crate) struct SunTint {
    materials: BTreeSet<String>,
    colour: Color,
    bodies: BTreeMap<String, Body>,
}

/// What a body picture goes through here, kept for a car that is painted anew.
pub(crate) struct Body {
    packed: Vec<Map>,
    owners: Owners,
}

impl Body {
    pub(crate) fn shade(&self, key: &str, dds: &[u8]) -> Option<Vec<u8>> {
        shade(key, dds, &self.packed, &self.owners)
    }
}

impl SunTint {
    /// The bodies that [`apply`] kept, by their pictures' keys.
    pub(crate) fn take_bodies(&mut self) -> BTreeMap<String, Body> {
        std::mem::take(&mut self.bodies)
    }

    /// bevy_pbr multiplies the directional light by `attenuation_color`
    /// (third_party/README.md); nothing here lets light through.
    pub(crate) fn configure(&self, name: &str, material: &mut bevy::prelude::StandardMaterial) {
        if self.materials.contains(name) {
            material.attenuation_color = self.colour;
        }
    }
}

fn linear(c: Vec3) -> Color {
    Color::linear_rgb(c.x, c.y, c.z)
}

fn luminance(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// What a texel's place on the car adds to its material's terms.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    /// The light on the mapped normal as a share of the light on the panel.
    relief: f32,
    /// The mapped normal's cosine to the panel's.
    tilt: f32,
}

impl Spot {
    /// A panel without relief.
    const FLAT: Self = Self { relief: 1., tilt: 1. };
}

/// The paint program's terms with their means for the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shade {
    /// `OcclusionMapScale`.
    occlusion: f32,
    /// The metallic falloff.
    falloff: f32,
    /// `SpecularValues` z: the reflection's floor under the occlusion.
    floor: f32,
    /// What metal keeps of its colour.
    metal: f32,
    /// The share of the colour that the reflection replaces.
    mirror: f32,
    /// The reflected colour, encoded 0 to 1.
    reflected: f32,
}

/// What a texel's colour goes through.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Terms {
    /// The programs' share of it at every light.
    keep: f32,
    /// The relief's.
    gain: f32,
    /// The reflection, 0 to 255.
    add: f32,
}

impl Terms {
    fn apply(&self, colour: u8) -> u8 {
        (f32::from(colour) * self.keep * self.gain + self.add).round() as u8
    }

    fn changes(&self) -> bool {
        (self.keep * self.gain - 1.).abs() > 0.004 || self.add > 0.5
    }
}

impl Shade {
    /// Leaves the colour as it is.
    const OPEN: Self = Self { occlusion: 0., falloff: 1., floor: 0., metal: 1., mirror: 0., reflected: 0. };

    /// `paint`: the metallic falloff, `FresnelMin`, `FresnelMax` and
    /// `EnvironmentColour` of the paint program.
    pub(crate) fn new(occlusion: f32, floor: f32, paint: Option<(f32, f32, f32, f32)>) -> Self {
        let (falloff, min, max, environment) = paint.unwrap_or((1., 0., 0., 0.));
        // The mean of saturate(n·v + falloff) over what a viewer sees of a
        // round part, where n·v = x has the density 2x.
        let c = (1. - falloff).clamp(0., 1.);
        Self {
            occlusion,
            falloff,
            floor,
            metal: 2. * (c * c * c / 3. + falloff * c * c / 2.) + 1. - c * c,
            mirror: (min + GRAZING * (max - min)).clamp(0., 1.),
            reflected: (SURROUNDINGS * environment).clamp(0., 1.),
        }
    }

    /// For a texel's packed green and alpha and its place on the car.
    fn at(&self, green: f32, gate: f32, spot: Spot) -> Terms {
        let occlusion = (1. + self.occlusion * (green - 1.)).clamp(0., 1.);
        let metal = ((gate - 0.3) * 8.).clamp(0., 1.);
        let mirror = self.mirror * (2. * gate).min(1.);
        let seen = |cos: f32| (FACING * cos + self.falloff).clamp(0., 1.);
        Terms {
            keep: occlusion * (1. + metal * (self.metal - 1.)) * (1. - mirror),
            gain: spot.relief * (1. + metal * (seen(spot.tilt) / seen(1.).max(1e-3) - 1.)),
            add: 255. * mirror * self.reflected * (occlusion + self.floor).min(1.),
        }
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

    /// The value at a texel of a `w` x `h` level of the colour map.
    fn texel(&self, x: usize, y: usize, (w, h): (usize, usize)) -> [f32; 4] {
        let at = ((2 * y + 1) * self.h / (2 * h) * self.w + (2 * x + 1) * self.w / (2 * w)) * 4;
        std::array::from_fn(|c| f32::from(self.texels[at + c]) / 255.)
    }

    /// The level for a `w` x `h` level of the colour map, or the last one.
    fn level(maps: &[Self], (w, h): (usize, usize)) -> Option<&Self> {
        maps.iter().find(|m| m.w <= w && m.h <= h).or(maps.last())
    }
}

/// The light on the body normal map goes into the colour map.
pub(crate) fn relief() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::dev::var("GRID_CAR_RELIEF").as_deref() != Ok("0"))
}

/// Darkens the cars' colour maps when the reflection layer is not drawn. Call
/// it after the last use of the banks' original bytes. `normals` gives a
/// model's body normal map. With `keep` the bodies can be shaded again.
pub(crate) fn apply(car: &mut crate::Car, field: &crate::Field, normals: impl Fn(usize) -> Option<Vec<u8>>, light: Light, layer_drawn: bool, keep: bool) -> Option<SunTint> {
    if layer_drawn || crate::dev::var("GRID_BAKED_CAR_SHADING").as_deref() == Ok("0") {
        return None;
    }
    let start = std::time::Instant::now();
    let wanted = wanted(car, field);
    let most = if crate::mobile::enabled() { 4 } else { 8 };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, most);
    let bodies: Vec<_> = wanted.iter()
        .filter(|_| relief())
        .filter_map(|(key, want)| Some((key, normals(want.body?)?)))
        .collect();
    let reliefs: BTreeMap<_, _> = spread(threads, &bodies, |(key, dds)| Some((*key, Map::read(dds)?))).into_iter().flatten().collect();
    let mut jobs = Vec::new();
    let mut sizes = BTreeSet::new();
    for (key, want) in &wanted {
        // An opponent's livery bank has its own packed map; what it lacks is
        // shared with its model's first car.
        let shared = car.textures.get(&want.packed);
        let banks = std::iter::once((None, &car.textures)).chain(car.liveries.iter().enumerate().map(|(i, b)| (Some(i), b)));
        for (bank, textures) in banks {
            let Some((dds, packed)) = textures.get(key).zip(textures.get(&want.packed).or(shared)) else { continue };
            let Some(head) = header(dds) else { continue };
            sizes.insert((key, head.size, head.levels));
            jobs.push((bank, key, head.size, dds, packed));
        }
    }
    let brightness = Brightness::new(&light);
    let sizes: Vec<_> = sizes.into_iter().collect();
    let mut owners: BTreeMap<_, _> = spread(threads, &sizes, |&(key, (w, h), levels)| {
        let first = crate::texture_upload::skipped_car_levels(key, w, h, levels);
        ((key, (w, h)), Owners::new(&wanted[key].uses, reliefs.get(key).map(Vec::as_slice), &brightness, ((w >> first).max(1), (h >> first).max(1))))
    }).into_iter().collect();
    let done: Vec<_> = spread(threads, &jobs, |(bank, key, size, dds, packed)| {
        Some((*bank, (*key).clone(), shade(key, dds, &Map::read(packed)?, owners.get(&(*key, *size))?)?))
    }).into_iter().flatten().collect();
    let mut bodies_kept = BTreeMap::new();
    for (key, want) in wanted.iter().filter(|(_, want)| keep && want.body.is_some()) {
        let size = car.textures.get(key).and_then(|dds| header(dds)).map(|head| head.size);
        let packed = car.textures.get(&want.packed).and_then(|dds| Map::read(dds));
        if let Some((owners, packed)) = size.and_then(|size| owners.remove(&(key, size))).zip(packed) {
            bodies_kept.insert(key.clone(), Body { packed, owners });
        }
    }
    let materials = sunlit(&wanted);
    println!("car_baked_shading warm={materials:?}");
    println!("car_baked_shading textures={:?}", wanted.keys().collect::<Vec<_>>());
    let (count, total, bodies) = (done.len(), jobs.len(), reliefs.len());
    for (bank, key, dds) in done {
        match bank {
            None => car.textures.insert(key, dds),
            Some(i) => car.liveries[i].insert(key, dds),
        };
    }
    let tint = SunTint { materials, colour: linear(light.sun()), bodies: bodies_kept };
    println!("car_baked_shading maps={count} of={total} reliefs={bodies} light={light:?} sun={:?} ms={:.0}", light.sun(), start.elapsed().as_secs_f64() * 1e3);
    relief().then_some(tint)
}

/// The materials that [`SunTint`] colours: whatever draws the body atlas with
/// the program's terms, but the paint.
fn sunlit(wanted: &BTreeMap<String, Want>) -> BTreeSet<String> {
    wanted.values().filter(|want| want.body.is_some()).flat_map(|want| &want.uses)
        .filter(|((_, name), (shade, _))| *shade != Shade::OPEN && !is_paint(name))
        .map(|((_, name), _)| (*name).to_owned())
        .collect()
}

/// The place of a material among those that draw one map ([`Uses`]). Only the
/// body atlas has an order; elsewhere the names decide.
fn turn(body: bool, low: bool, paint: bool) -> u8 {
    if !body || low { 0 } else { 1 + u8::from(paint) }
}

/// The terms and the meshes of each material that draws a colour map, in the
/// order in which they take its texels, the last one keeps them. In the body
/// atlas: the low levels of detail, which draw the whole car with a few
/// materials, the parts of the full car, and its paint.
type Uses<'a> = BTreeMap<(u8, &'a str), (Shade, Vec<&'a Mesh>)>;

/// What darkens one colour map: its packed map's key, and the terms and the
/// meshes of each material that draws it.
struct Want<'a> {
    packed: String,
    /// The model whose body atlas this is.
    body: Option<usize>,
    uses: Uses<'a>,
}

fn is_paint(material: &str) -> bool {
    let role = material.rsplit('/').next().unwrap_or(material);
    ["Car Body Paint", "Body paint"].iter().any(|p| role.starts_with(p))
}

/// The pairing of `car_reflection_overlay`, where a colour map has its own
/// packed map (`lac_main.tga` and `lac_main_m1.tga`). Whatever else the map
/// holds keeps its texels: glass, materials without the program, and the lamp
/// reflectors, which the lamp materials light themselves.
fn wanted<'a>(car: &'a crate::Car, field: &crate::Field) -> BTreeMap<String, Want<'a>> {
    let mut wanted: BTreeMap<String, Want> = BTreeMap::new();
    let low = car.low_lods.iter().flat_map(|l| l.parts.iter().map(|p| (true, &p.1)));
    for (low, part) in car.parts.iter().map(|p| (false, p)).chain(low) {
        let material = &part.material;
        if car.track && crate::part_model(material).is_none() {
            continue;
        }
        let index = crate::part_model(material).unwrap_or(0);
        let role = material.rsplit('/').next().unwrap_or(material);
        let (Some(texture), Some(model)) = (car.bindings.get(material), field.models.get(index)) else { continue };
        let packed = packed_name(texture);
        let paint = is_paint(material);
        let terms = car.reflections.get(material).and_then(|controls| {
            let map = controls.general_packed_map(role).map_or("main_m1", |map| map.suffix());
            packed.ends_with(&model.texture(map)).then(|| controls.baked(role))?
        });
        let body = packed.ends_with(&model.texture("main_m1"));
        let want = wanted.entry(texture.clone()).or_insert_with(|| Want { body: body.then_some(index), packed, uses: BTreeMap::new() });
        want.uses.entry((turn(body, low, paint), material.as_str())).or_insert_with(|| (terms.unwrap_or(Shade::OPEN), Vec::new())).1.push(&part.mesh);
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
    spots: Vec<Spot>,
}

impl Owners {
    /// No material here.
    const NONE: u8 = u8::MAX;

    fn new(uses: &Uses, normal: Option<&[Map]>, light: &Brightness, size: (u32, u32)) -> Self {
        let (w, h) = (size.0 as usize, size.1 as usize);
        let mut texels = vec![Self::NONE; w * h];
        let mut shades = Vec::new();
        let mut spots = vec![Spot::FLAT; w * h];
        for (shade, meshes) in uses.values().take(usize::from(Self::NONE)) {
            if let Some(mask) = coverage(meshes, size) {
                for (i, _) in mask.iter().enumerate().filter(|(_, covered)| **covered == 255) {
                    texels[i] = shades.len() as u8;
                    spots[i] = Spot::FLAT;
                }
            }
            if *shade != Shade::OPEN && let Some(normal) = normal.and_then(|n| Map::level(n, (w, h))) {
                for mesh in meshes {
                    draw_spots(mesh, normal, light, (w, h), &mut spots);
                }
            }
            shades.push(*shade);
        }
        // Filtering reaches past a panel's edge: the neighbours belong to it.
        for _ in 0..2 {
            let (before, near_spots) = (texels.clone(), spots.clone());
            for (i, texel) in texels.iter_mut().enumerate().filter(|(_, t)| **t == Self::NONE) {
                let (x, y) = (i % w, i / w);
                let near = [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1),
                    (y > 0).then(|| i - w), (y + 1 < h).then_some(i + w)];
                if let Some(owner) = near.into_iter().flatten().map(|n| (before[n], near_spots[n])).find(|o| o.0 != Self::NONE) {
                    *texel = owner.0;
                    spots[i] = owner.1;
                }
            }
        }
        Self { size: (w, h), shades, texels, spots }
    }

    fn at(&self, x: usize, y: usize, (w, h): (usize, usize)) -> (Shade, Spot) {
        let i = (2 * y + 1) * self.size.1 / (2 * h) * self.size.0 + (2 * x + 1) * self.size.0 / (2 * w);
        let shade = self.shades.get(usize::from(self.texels[i])).copied().unwrap_or(Shade::OPEN);
        (shade, self.spots[i])
    }
}

/// The light on a mesh's normal map, over the texels it draws. Panels that
/// share a place in the atlas are mirrored copies, whose light is the same.
fn draw_spots(mesh: &Mesh, map: &Map, light: &Brightness, (w, h): (usize, usize), spots: &mut [Spot]) {
    use crate::track_surface::{SOURCE_BINORMAL, SOURCE_TANGENT};
    use bevy::mesh::VertexAttributeValues as V;
    let (Some(V::Float32x2(uv)), Some(V::Float32x2(controls)), Some(indices)) =
        (mesh.attribute(Mesh::ATTRIBUTE_UV_0), mesh.attribute(Mesh::ATTRIBUTE_UV_1), mesh.indices()) else { return };
    let (Some(V::Float32x3(tangents)), Some(V::Float32x3(binormals)), Some(V::Float32x3(normals))) =
        (mesh.attribute(SOURCE_TANGENT), mesh.attribute(SOURCE_BINORMAL), mesh.attribute(Mesh::ATTRIBUTE_NORMAL)) else { return };
    let indices: Vec<usize> = indices.iter().collect();
    for t in indices.as_chunks::<3>().0 {
        if t.iter().any(|&i| i >= uv.len()) || t.iter().all(|&i| controls[i][0] == 0.) {
            continue;
        }
        let p = t.map(|i| Vec2::from_array(uv[i]) * Vec2::new(w as f32, h as f32));
        let area = (p[1] - p[0]).perp_dot(p[2] - p[0]);
        let (low, high) = (p[0].min(p[1]).min(p[2]).floor(), p[0].max(p[1]).max(p[2]).ceil());
        if area == 0. || !area.is_finite() || (high - low).max_element() > 2. * w.max(h) as f32 {
            continue;
        }
        for y in low.y as i64..high.y as i64 {
            for x in low.x as i64..high.x as i64 {
                let c = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let k = [0, 1, 2].map(|i| (p[(i + 1) % 3] - c).perp_dot(p[(i + 2) % 3] - c) / area);
                if k.iter().any(|k| *k < 0.) {
                    continue;
                }
                let (x, y) = (x.rem_euclid(w as i64) as usize, y.rem_euclid(h as i64) as usize);
                let axis = |of: &[[f32; 3]]| (0..3).map(|i| Vec3::from_array(of[t[i]]) * k[i]).sum::<Vec3>().normalize_or_zero();
                // paint_mapped_normal of the layer's program.
                let weight: f32 = (0..3).map(|i| controls[t[i]][0] * k[i]).sum();
                let [r, g, b, _] = map.texel(x, y, (w, h));
                let local = Vec3::Z + weight * (2. * Vec3::new(r, g, b) - Vec3::new(1., 1., 2.));
                let local = local.normalize_or_zero();
                let panel = axis(normals);
                let mapped = (axis(tangents) * local.x + axis(binormals) * local.y + panel * local.z).normalize_or_zero();
                if mapped == Vec3::ZERO || panel == Vec3::ZERO {
                    continue;
                }
                spots[y * w + x] = Spot {
                    relief: (light.on(mapped) / light.on(panel).max(1e-3)).clamp(0.3, 1.5),
                    tilt: mapped.dot(panel).max(0.),
                };
            }
        }
    }
}

/// The colour map with its packed map's terms, in its own format. The levels
/// that the phone's mip skip never uploads stay as they are.
fn shade(key: &str, dds: &[u8], maps: &[Map], owners: &Owners) -> Option<Vec<u8>> {
    let head = header(dds)?;
    let (w, h) = head.size;
    let stored = crate::texture_upload::decode_format_levels(&dds[128..], w, h, head.levels, head.format)?;
    let first = crate::texture_upload::skipped_car_levels(key, w, h, head.levels);
    let mut out = dds.to_vec();
    let (mut from, mut to) = (0, 128);
    for l in 0..head.levels {
        let (lw, lh) = ((w >> l).max(1), (h >> l).max(1));
        let bytes = head.format.level_size(lw, lh);
        let size = (lw as usize, lh as usize);
        if l >= first {
            // The packed map's level of this size, or its finest one.
            let map = Map::level(maps, size)?;
            level(&mut out[to..to + bytes], &stored[from..from + size.0 * size.1 * 4], size, head.format,
                  |x, y| {
                      let (shade, spot) = owners.at(x, y, size);
                      let [_, green, _, gate] = map.texel(x, y, size);
                      shade.at(green, gate, spot)
                  });
        }
        from += size.0 * size.1 * 4;
        to += bytes;
    }
    Some(out)
}

fn level(
    out: &mut [u8],
    texels: &[u8],
    (w, h): (usize, usize),
    format: Format,
    terms: impl Fn(usize, usize) -> Terms,
) {
    if format == Format::Bgra8 {
        for (i, texel) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let t = terms(i % w, i / w);
            for c in &mut texel[..3] {
                *c = t.apply(*c);
            }
        }
        return;
    }
    let (block, colour) = if format == Format::Bc1 { (8, 0) } else { (16, 8) };
    let across = w.div_ceil(4);
    for (i, bytes) in out.chunks_exact_mut(block).enumerate() {
        let at = |t: usize| ((i % across * 4 + t % 4).min(w - 1), (i / across * 4 + t / 4).min(h - 1));
        let all: [Terms; 16] = std::array::from_fn(|t| {
            let (x, y) = at(t);
            terms(x, y)
        });
        if !all.iter().any(Terms::changes) {
            continue;
        }
        let shaded: [[u8; 3]; 16] = std::array::from_fn(|t| {
            let (x, y) = at(t);
            let k = (y * w + x) * 4;
            std::array::from_fn(|c| all[t].apply(texels[k + c]))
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
        Owners { size: (1, 1), shades: vec![shade], texels: vec![0], spots: vec![Spot::FLAT] }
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
        let uses = BTreeMap::from([
            ((0, "low"), (dark, vec![&metal, &bare])),
            ((1, "a"), (dark, vec![&metal])),
            ((2, "b"), (Shade::OPEN, vec![&bare])),
        ]);
        let owners = Owners::new(&uses, None, &Brightness::new(&Light::default()), (16, 16));
        assert_eq!(owners.at(1, 8, (16, 16)).0, dark);
        assert_eq!(owners.at(5, 8, (16, 16)).0, dark, "two texels past the edge");
        assert_eq!(owners.at(12, 8, (16, 16)).0, Shade::OPEN);
        // The same place on a coarser level.
        assert_eq!(owners.at(0, 1, (4, 4)).0, dark);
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
        let out = shade("", &map, std::slice::from_ref(&packed), &all(Shade::new(1., 0., None))).unwrap();
        assert_eq!(out.len(), map.len());
        assert_eq!(out[136..], map[136..], "open blocks keep their bytes");
        let shaded = texels(&out);
        assert!(shaded[0].abs_diff(51) <= 4, "{}", shaded[0]);
        // Half the scale leaves half the light the map takes away.
        let half = texels(&shade("", &map, &[packed], &all(Shade::new(0.5, 0., None))).unwrap());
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
        let white = |gate| rim.at(1., gate, Spot::FLAT).apply(255);
        assert_eq!(white(0.), 255);
        assert!((135..165).contains(&white(1.)), "{}", white(1.));
        // Without the metal term the falloff takes nothing away.
        assert_eq!(Shade::new(1., 0., None).at(1., 1., Spot::FLAT).apply(200), 200);
        // The reflection fades in a recess too.
        assert!(rim.at(0., 1., Spot::FLAT).apply(255) < 20);
    }

    #[test]
    fn a_rib_catches_the_track_s_light() {
        let light = Light::default();
        let on = |x: f32, y: f32| luminance(light.on(Vec3::new(x, y, 0.).normalize()));
        // The upper flank of a rib on a vertical panel is lighter than the
        // panel, the lower one darker, and every heading gives the same.
        assert!(on(1., 1.) > 1.3 * on(1., 0.), "{} {}", on(1., 1.), on(1., 0.));
        assert!(on(1., -1.) < 0.6 * on(1., 0.), "{} {}", on(1., -1.), on(1., 0.));
        assert!((light.on(Vec3::X) - light.on(Vec3::Z)).length() < 1e-5);
        let table = Brightness::new(&light);
        for n in [Vec3::Y, Vec3::NEG_Y, Vec3::X, Vec3::new(0.3, -0.8, 0.5).normalize(), Vec3::new(0.1, 0.97, -0.2).normalize()] {
            assert!((table.on(n) - luminance(light.on(n))).abs() < 0.02, "{n}");
        }
    }

    #[test]
    fn only_the_metal_of_the_body_takes_the_sun_s_colour() {
        let dark = Shade::new(1., 0., None);
        let want = |body, names: &[&'static str]| Want {
            packed: String::new(),
            body,
            uses: names.iter().map(|&n| ((turn(body.is_some(), false, is_paint(n)), n), (dark, Vec::new()))).collect(),
        };
        let wanted = BTreeMap::from([
            ("car0/lac_main.tga".to_owned(), want(Some(0), &["car0/Bare Metal", "car0/Car Body Paint", "car0/Matt", "car0/Shiny Metal"])),
            ("car0/lac_wheel_tm.tga".to_owned(), want(None, &["car0/Tyre Wall", "car0/Wheel"])),
            ("car0/lac_tread_tm.tga".to_owned(), want(None, &["car0/Tyre Tread"])),
            ("car0/lac_lights.tga".to_owned(), want(None, &["car0/Discs"])),
        ]);
        assert_eq!(sunlit(&wanted), ["car0/Bare Metal", "car0/Matt", "car0/Shiny Metal"].map(str::to_owned).into());
        // The far wheels share their texels with the near ones as before.
        assert_eq!(turn(false, true, false), turn(false, false, false));
        assert!(turn(true, true, true) < turn(true, false, false) && turn(true, false, false) < turn(true, false, true));
    }

    #[test]
    fn the_sun_is_warm_and_no_brighter() {
        let sun = Light::default().sun();
        assert!(sun.x > 1.2 && sun.z < 0.6, "{sun}");
        assert!((luminance(sun) - 1.).abs() < 0.01);
        assert_eq!(Light::new(([Vec3::ZERO; 3], 0.)).sun(), Vec3::ONE, "a night without a sun");
        let materials = BTreeSet::from(["car0/Bare Metal".into()]);
        let tint = SunTint { materials, colour: linear(sun), bodies: BTreeMap::new() };
        let colour = |name| {
            let mut material = bevy::prelude::StandardMaterial::default();
            tint.configure(name, &mut material);
            // Only a coloured material compiles the multiplication.
            let key = bevy::pbr::StandardMaterialKey::from(&material);
            (material.attenuation_color, key.contains(bevy::pbr::StandardMaterialKey::SUN_TINT))
        };
        assert_eq!(colour("car0/Bare Metal"), (linear(sun), true));
        assert_eq!(colour("car0/Car Body Paint"), (Color::WHITE, false));
    }
}
