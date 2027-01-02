//! Where the street lamps of a night track stand when the track ships no
//! `street_lights.xml` (Shibuya, Yokohama Docks): the glowing heads of its
//! posts. No track or object is named; a lamp is a small patch of an object's
//! emissive map, high above the foot of a free-standing object.
use bevy::prelude::*;
use std::collections::BTreeMap;

/// Height of a lamp's head above its object's foot (m).
const HEIGHT: std::ops::RangeInclusive<f32> = 2.5..=15.;
/// Free-standing: no wider than this in x and z (m).
const WIDEST: f32 = 8.;
/// A head's largest side; screens and signs are larger (m).
const HEAD: f32 = 3.;
/// Glowing texels, 0..1 of display value.
const BRIGHT: f32 = 0.5;
/// Triangles this close belong to one head, and lamps this close are one (m).
const NEAR: f32 = 1.;

/// The triangles of one object draw that carries an emissive map.
struct Draw {
    prototype: String,
    texture: String,
    triangles: Vec<Triangle>,
}

#[derive(Clone, Copy)]
struct Triangle {
    middle: Vec3,
    low: Vec3,
    high: Vec3,
    /// The middle's place in the map.
    uv: Vec2,
    area: f32,
}

/// Fills while a track's objects load.
#[derive(Default)]
pub(crate) struct Search {
    draws: Vec<Draw>,
    /// Per object its box and where it stands.
    objects: BTreeMap<String, (Vec3, Vec3, Vec<Mat4>)>,
    heads: Vec<(String, Vec3)>,
}

impl Search {
    /// Every draw of an object, for its box; `emissive` names the map.
    pub(crate) fn draw(
        &mut self,
        prototype: &str,
        placements: &[Mat4],
        points: &[[f32; 3]],
        uvs: &[[f32; 2]],
        indices: &[u16],
        emissive: Option<&str>,
    ) {
        let at = |i: u16| points.get(usize::from(i)).map(|p| Vec3::from_array(*p)).filter(|p| p.is_finite());
        let object = self
            .objects
            .entry(prototype.to_owned())
            .or_insert_with(|| (Vec3::INFINITY, Vec3::NEG_INFINITY, placements.to_vec()));
        for p in indices.iter().filter_map(|&i| at(i)) {
            object.0 = object.0.min(p);
            object.1 = object.1.max(p);
        }
        let Some(texture) = emissive else { return };
        let triangles: Vec<_> = indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter_map(|t| {
                let [a, b, c] = [at(t[0])?, at(t[1])?, at(t[2])?];
                let uv = t.iter().filter_map(|&i| uvs.get(usize::from(i))).map(|u| Vec2::from_array(*u)).sum::<Vec2>() / 3.;
                let area = (b - a).cross(c - a).length() / 2.;
                (uv.is_finite() && area > 0.).then_some(Triangle {
                    middle: (a + b + c) / 3.,
                    low: a.min(b).min(c),
                    high: a.max(b).max(c),
                    uv,
                    area,
                })
            })
            .collect();
        if uvs.len() == points.len() && !triangles.is_empty() {
            self.draws.push(Draw { prototype: prototype.to_owned(), texture: texture.to_owned(), triangles });
        }
    }

    /// Whether a draw still waits for this emissive map.
    pub(crate) fn wants(&self, texture: &str) -> bool {
        self.draws.iter().any(|d| d.texture == texture)
    }

    /// The map `texture` as RGBA8: finds the heads that glow with it.
    pub(crate) fn map(&mut self, texture: &str, (width, height): (u32, u32), rgba: &[u8]) {
        let glow = |uv: Vec2| {
            let at = (uv - uv.floor()) * Vec2::new(width as f32, height as f32);
            let (x, y) = ((at.x as u32).min(width - 1), (at.y as u32).min(height - 1));
            let i = (y * width + x) as usize * 4;
            rgba.get(i..i + 3).and_then(|t| t.iter().max()).map_or(0., |m| f32::from(*m) / 255.)
        };
        for draw in self.draws.extract_if(.., |d| d.texture == texture) {
            for head in heads(draw.triangles.iter().filter(|t| glow(t.uv) > BRIGHT)) {
                self.heads.push((draw.prototype.clone(), head));
            }
        }
    }

    /// The lamps in the world, and how many of them each object gives.
    pub(crate) fn lamps(&self) -> (Vec<Vec4>, BTreeMap<&str, usize>) {
        let mut lamps: Vec<Vec4> = Vec::new();
        let mut from = BTreeMap::new();
        for (prototype, head) in &self.heads {
            let Some((low, high, placements)) = self.objects.get(prototype) else { continue };
            let height = head.y - low.y;
            if !HEIGHT.contains(&height) || (high.x - low.x).max(high.z - low.z) > WIDEST {
                continue;
            }
            for placement in placements {
                let place = placement.transform_point3(*head);
                // Levels of detail and the two sides of one head repeat it.
                if place.is_finite() && lamps.iter().all(|l| l.truncate().distance(place) > NEAR) {
                    lamps.push(place.extend(height));
                    *from.entry(prototype.as_str()).or_insert(0) += 1;
                }
            }
        }
        (lamps, from)
    }
}

/// Patches of glowing triangles small enough for a lamp's head: their middles.
fn heads<'a>(triangles: impl Iterator<Item = &'a Triangle>) -> Vec<Vec3> {
    // Low, high, area-weighted sum, area.
    let mut patches: Vec<(Vec3, Vec3, Vec3, f32)> = Vec::new();
    for t in triangles {
        let mut patch = (t.low, t.high, t.middle * t.area, t.area);
        // Every patch this triangle touches joins with it.
        patches.retain(|o| {
            let apart = (o.0 - patch.1).max(patch.0 - o.1).max_element() > NEAR;
            if !apart {
                patch = (patch.0.min(o.0), patch.1.max(o.1), patch.2 + o.2, patch.3 + o.3);
            }
            apart
        });
        patches.push(patch);
    }
    patches
        .into_iter()
        .filter(|(low, high, ..)| (*high - *low).max_element() <= HEAD)
        .map(|(_, _, sum, area)| sum / area)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box of two triangles per given corner pair is enough here.
    fn quad(at: Vec3, size: f32) -> Vec<[f32; 3]> {
        [(0., 0.), (1., 0.), (0., 1.), (1., 1.)].map(|(x, z)| (at + Vec3::new(x * size, 0., z * size)).to_array()).to_vec()
    }
    const QUAD: [u16; 6] = [0, 1, 2, 1, 3, 2];

    #[test]
    fn a_glowing_head_on_a_post_is_a_lamp() {
        let place = [Mat4::from_translation(Vec3::new(100., 2., 0.)), Mat4::from_translation(Vec3::new(140., 2., 0.))];
        let lit = vec![[0.75, 0.5]; 4];
        let dark = vec![[0.25, 0.5]; 4];
        let mut s = Search::default();
        let mut add = |name: &str, at: Vec3, size: f32, uv: &[[f32; 2]], map: Option<&str>| {
            s.draw(name, &place, &quad(at, size), uv, &QUAD, map);
        };
        add("post", Vec3::ZERO, 0.2, &dark, None);
        add("post", Vec3::new(0., 6., 0.), 0.4, &lit, Some("map"));
        add("post", Vec3::new(0., 3., 0.), 0.4, &dark, Some("map"));
        add("vending machine", Vec3::ZERO, 1., &dark, None);
        add("vending machine", Vec3::new(0., 1.5, 0.), 0.8, &lit, Some("map"));
        add("big screen", Vec3::ZERO, 1., &dark, None);
        add("big screen", Vec3::new(0., 8., 0.), 6., &lit, Some("map"));
        add("house", Vec3::ZERO, 20., &dark, None);
        add("house", Vec3::new(0., 5., 0.), 0.5, &lit, Some("map"));
        assert!(s.wants("map") && !s.wants("other"));
        // Left half dark, right half bright.
        s.map("map", (2, 1), &[0, 0, 0, 255, 200, 180, 90, 255]);
        assert!(!s.wants("map"));
        let (lamps, from) = s.lamps();
        assert_eq!(from, BTreeMap::from([("post", 2)]));
        assert!(lamps.iter().all(|l| (l.w - 6.).abs() < 1e-4 && (l.y - 8.).abs() < 1e-4), "{lamps:?}");
        assert!((lamps[0].x - 100.2).abs() < 0.05 && (lamps[1].x - 140.2).abs() < 0.05);
    }
}
