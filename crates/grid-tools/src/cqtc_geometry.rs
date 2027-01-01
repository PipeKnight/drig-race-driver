//! Selected CQTC boundary tree representation for shared cold contact queries.
//! Wheel/segment queries remain on the separately registered packed track.
use grid_formats::cqtc;
use grid_world::{Error, packed_query::Mesh};
use std::collections::BTreeMap;

pub struct Geometry {
    pub bounds: [f32; 6],
    pub positions: Vec<[f32; 3]>,
    pub triangles: Vec<[u16; 3]>,
    pub material_indices: Vec<u8>,
    pub material_keys: Vec<[u8; 4]>,
    nodes: Vec<u16>,
    leaves: BTreeMap<usize, Vec<u16>>,
}

impl Geometry {
    pub fn read(bytes: &[u8]) -> Result<Self, Box<dyn std::error::Error>> {
        let c = cqtc::read(bytes)?;
        if c.nodes.len() > 32768 || c.references.values().any(|ids| ids.len() > 256) {
            return Err("CQTC selected tree/list bound exceeded".into());
        }
        let mut nodes = Vec::with_capacity(c.nodes.len());
        for n in c.nodes {
            let node = if n == 0xffffff {
                0xffff
            } else if n & 0x800000 != 0 {
                let offset = n & 0x7fffff;
                if offset >= 32767 {
                    return Err("CQTC leaf offset cannot fit selected representation".into());
                }
                0x8000 | offset as u16
            } else {
                if n >= 32768 {
                    return Err("CQTC child index cannot fit selected representation".into());
                }
                n as u16
            };
            nodes.push(node);
        }
        // Reject cycles even when a particular query rectangle would cull them.
        let mut active = vec![false; nodes.len()];
        let mut stack = vec![(0usize, 0usize, false)];
        let mut visits = 0;
        while let Some((index, depth, leaving)) = stack.pop() {
            if leaving {
                active[index] = false;
                continue;
            }
            visits += 1;
            if depth > 64 || visits > 1_000_000 || active[index] {
                return Err("CQTC selected tree cycle/depth/visit bound exceeded".into());
            }
            let n = nodes[index];
            if n & 0x8000 == 0 {
                active[index] = true;
                stack.push((index, depth, true));
                for child in (0..4).rev() {
                    stack.push((n as usize + child, depth + 1, false));
                }
            }
        }
        Ok(Self {
            bounds: c.bounds,
            positions: c.positions,
            triangles: c.triangles.iter().map(|t| t.indices).collect(),
            material_indices: c.triangles.iter().map(|t| t.material).collect(),
            material_keys: c.materials,
            nodes,
            leaves: c
                .references
                .into_iter()
                .map(|(offset, ids)| (offset, ids.into_iter().map(|x| x as u16).collect()))
                .collect(),
        })
    }
    pub fn mesh(&self) -> Mesh<'_> {
        Mesh {
            bounds: self.bounds,
            vertices: &self.positions,
            triangles: &self.triangles,
            nodes: &self.nodes,
            leaves: &self.leaves,
        }
    }
    pub fn contacts<'m>(
        &self,
        mesh: impl Into<grid_world::convex_distance::Hull<'m>>,
        matrix: grid_world::physical_pose::Matrix,
        settings: &grid_world::packed_contacts::Settings,
    ) -> Result<grid_world::packed_contacts::Output, Error> {
        let mesh = mesh.into();
        grid_world::packed_contacts::calculate_decoded(
            mesh,
            matrix,
            &self.mesh(),
            &self.material_indices,
            settings,
        )
    }
    /// Where the segment from `start` to `end` first meets the surface, from
    /// either side (B1EF70), with the material there.
    pub fn meets(&self, start: [f32; 4], end: [f32; 4]) -> Result<Option<grid_world::packed_shape::Hit>, Error> {
        let Some(hit) = self.mesh().query(start, end, &mut Default::default())? else {
            return Ok(None);
        };
        // The normal is taken from the one triangle that was met.
        let one = Mesh {
            triangles: std::slice::from_ref(&self.triangles[hit.triangle]),
            ..self.mesh()
        };
        let material = self.material_keys.get(usize::from(self.material_indices[hit.triangle]));
        Ok(Some(grid_world::packed_shape::Hit {
            triangle: hit.triangle,
            fraction: hit.fraction,
            normal: grid_world::packed_shape::normal(&one, 0)?,
            material: material.copied().unwrap_or_default(),
        }))
    }
    /// The material of the triangle nearest to a point on the surface.
    pub fn code_at(&self, point: [f32; 3]) -> Option<[u8; 4]> {
        if let [one] = self.material_keys[..] {
            return Some(one);
        }
        /// How far a contact point lies from its triangle at most (m).
        const REACH: f32 = 0.5;
        let mut best: Option<(f32, u8)> = None;
        for (t, &material) in self.triangles.iter().zip(&self.material_indices) {
            let Some(corners) = [0, 1, 2]
                .map(|k| self.positions.get(t[k] as usize))
                .into_iter()
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let outside = |k: usize| {
                let (low, high) = corners.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[k]), h.max(p[k])));
                point[k] < low - REACH || point[k] > high + REACH
            };
            if (0..3).any(outside) {
                continue;
            }
            let edge = |i: usize| -> [f32; 3] { std::array::from_fn(|k| corners[i][k] - corners[0][k]) };
            let (a, b) = (edge(1), edge(2));
            let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
            let length = n.iter().map(|x| x * x).sum::<f32>().sqrt();
            let off = (0..3).map(|k| n[k] * (point[k] - corners[0][k])).sum::<f32>().abs() / length;
            if off <= REACH && best.is_none_or(|(least, _)| off < least) {
                best = Some((off, material));
            }
        }
        self.material_keys.get(usize::from(best?.1)).copied()
    }
    /// Body-query checks of the current tree and materials.
    pub fn checked(&self) -> grid_world::packed_contacts::Checked {
        grid_world::packed_contacts::check(&self.mesh(), &self.material_indices)
    }
    /// The contacts of [`Self::contacts`], reusing values the caller holds for
    /// this unchanged geometry and pose (see [`grid_world::packed_contacts::Known`]).
    pub fn contacts_known<'m>(
        &self,
        mesh: impl Into<grid_world::convex_distance::Hull<'m>>,
        matrix: grid_world::physical_pose::Matrix,
        settings: &grid_world::packed_contacts::Settings,
        known: &grid_world::packed_contacts::Known,
    ) -> Result<Vec<grid_world::contact_manifold::Contact>, Error> {
        let mesh = mesh.into();
        grid_world::packed_contacts::calculate_decoded_known(
            mesh,
            matrix,
            &self.mesh(),
            &self.material_indices,
            settings,
            known,
        )
    }
}

#[cfg(test)]
mod tests {
    /// A segment meets the wall sheet where the nearest of all its triangles
    /// is, from either side.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn a_segment_meets_the_nearest_triangle() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for route in ["europe/donington/route_0", "usa/detroit/route_9", "usa/san_fran/route_0", "japan/haruna/route_0"] {
            let path = root.join("tracks").join(route).join("boundarylines.cqtc");
            let sheet = super::Geometry::read(&grid_formats::game_fs::read(path).unwrap()).unwrap();
            let mut seed = 1u32;
            let mut random = |range: f32| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((seed >> 8) as f32 / 8_388_608. - 1.) * range
            };
            let sub = |a: [f64; 3], b: [f64; 3]| -> [f64; 3] { std::array::from_fn(|k| a[k] - b[k]) };
            let dot = |a: [f64; 3], b: [f64; 3]| (0..3).map(|k| a[k] * b[k]).sum::<f64>();
            let cross = |a: [f64; 3], b: [f64; 3]| {
                [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
            };
            let (mut met, mut sides) = (0, [0; 2]);
            for i in 0..1500 {
                let corners = sheet.triangles[i * 7919 % sheet.triangles.len()].map(|v| sheet.positions[v as usize]);
                let middle: [f32; 3] = std::array::from_fn(|k| corners.iter().map(|p| p[k]).sum::<f32>() / 3.);
                let start = [middle[0] + random(1.5), middle[1] + random(0.5), middle[2] + random(1.5), 1.];
                let end = [middle[0] + random(1.5), middle[1] + random(0.5), middle[2] + random(1.5), 1.];
                let wide = |p: [f32; 4]| -> [f64; 3] { std::array::from_fn(|k| p[k].into()) };
                let (from, way) = (wide(start), sub(wide(end), wide(start)));
                // The nearest of all triangles, and whether the segment passes
                // so close to an edge or an end that either answer is right.
                let (mut nearest, mut close) = (None::<f64>, false);
                for t in &sheet.triangles {
                    let [a, b, c] = t.map(|v| sheet.positions[v as usize].map(f64::from));
                    let (ab, ac) = (sub(b, a), sub(c, a));
                    let p = cross(way, ac);
                    let det = dot(ab, p);
                    if det.abs() < 1e-12 {
                        continue;
                    }
                    let s = sub(from, a);
                    let (u, q) = (dot(s, p) / det, cross(s, ab));
                    let (v, f) = (dot(way, q) / det, dot(ac, q) / det);
                    let least = u.min(v).min(1. - u - v).min(f).min(1. - f);
                    close |= least.abs() < 1e-4 || det.abs() < 1e-4 && least > 0.;
                    if least >= 0. && nearest.is_none_or(|n| f < n) {
                        nearest = Some(f);
                    }
                }
                if close {
                    continue;
                }
                let hit = sheet.meets(start, end).unwrap();
                assert_eq!(hit.is_some(), nearest.is_some(), "{route} {i}");
                if let (Some(hit), Some(nearest)) = (hit, nearest) {
                    assert!((f64::from(hit.fraction) - nearest).abs() < 1e-3, "{route} {i}: {} {nearest}", hit.fraction);
                    assert_ne!(hit.material, [0; 4]);
                    let normal: [f64; 3] = std::array::from_fn(|k| hit.normal[k].into());
                    sides[usize::from(dot(normal, way) > 0.)] += 1;
                    met += 1;
                }
            }
            println!("{route}: {} vertices, {met} met, {sides:?} by side", sheet.positions.len());
            assert!(met > 200 && sides.iter().all(|&n| n > 50), "{route}: {met} {sides:?}");
        }
    }
}
