//! The original's collision body of the player's car: `m_subdivX` x
//! `m_subdivZ` convex slabs (3 x 3 on every shipped car).
//!
//! 0x9E0240 cuts a 16-point body made from the description extents
//! (0x995D10) into slabs, snaps every slab corner to the nearest point of the
//! `collision_main` mesh (0x99D080), lifts the floor and moves the outer faces
//! in by `margin - 0.02`; the shapes then carry `margin`. The slabs overlap by
//! 0.02 on each side of a cut [D]. Extents: 0x9EFB30 reads the `m_cs_*`
//! attributes, 0x9E2030 replaces them by the mesh's bounds and by segment
//! queries through the mesh [D].
use grid_math::SimMath;
use crate::body_geometry::FloorLift;
use grid_formats::{
    binxml::Document,
    car_collision::{self, Mesh},
};
use grid_world::{Error, sse_approx};

/// The margin of the slabs while no other car is near (0xA01D1D).
pub const ROUND_MARGIN: f32 = 0.125;
/// How far each face lies inside the surface the shape has with its margin
/// (0xCB0934).
const SKIN: f32 = 0.02;

/// Authored: how far outside a face a corner of three others may lie, in m.
/// The original allows nothing. Where four or more faces meet in one point,
/// rounding then decides whether the corner exists; without this allowance
/// some cars lose a corner of a piece and with it up to 0.4 m of the body.
const MEET: f32 = 1e-5;

type V = [f32; 3];

/// A slab's corners and triangles, in the car description's frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Slab {
    pub points: Vec<[f32; 4]>,
    pub triangles: Vec<[u32; 3]>,
}

fn dot(a: V, b: V) -> f32 {
    (a[0] * b[0] + a[1] * b[1]) + a[2] * b[2]
}
fn sub(a: V, b: V) -> V {
    std::array::from_fn(|k| a[k] - b[k])
}
fn along(a: V, d: V, t: f32) -> V {
    std::array::from_fn(|k| d[k] * t + a[k])
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
/// The original's length: a refined reciprocal square root, zero for zero.
fn length(v: V) -> f32 {
    let squared = dot(v, v);
    if squared == 0. {
        return 0.;
    }
    let seed = sse_approx::rsqrt(squared);
    let product = seed * squared;
    (1. - product * seed) * product * 0.5 + product
}

/// 0xADC290: the fraction of `direction` at which the segment from `from`
/// meets a triangle, from either side.
fn segment(from: V, direction: V, [a, b, c]: [V; 3]) -> Option<f32> {
    let inside = |v: f32| (-1e-6..=1.000_001).contains(&v);
    let (ab, ac) = (sub(b, a), sub(c, a));
    let p = cross(direction, ac);
    let determinant = dot(p, ab);
    if determinant > -1e-6 && determinant < 1e-6 {
        return None;
    }
    let inverse = 1. / determinant;
    let offset = sub(from, a);
    let u = dot(offset, p) * inverse;
    let q = cross(offset, ab);
    let v = dot(direction, q) * inverse;
    let t = dot(ac, q) * inverse;
    (inside(u) && -1e-6 <= v && u + v <= 1.000_001 && inside(t)).then_some(t)
}

/// 0x9CCD90: the first point of the mesh on the way from `from` to `to`.
fn first_hit(mesh: &Mesh, from: V, to: V) -> Option<V> {
    let mut direction = sub(to, from);
    let mut hit = false;
    for t in &mesh.triangles {
        if let Some(part) = segment(from, direction, t.map(|i| mesh.points[i as usize])) {
            direction = direction.map(|d| part * d);
            hit = true;
        }
    }
    hit.then(|| std::array::from_fn(|k| from[k] + direction[k]))
}

/// The description's extents, body +0xED64 to +0xEDA4.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Extents {
    centre_x: f32,
    bottom_y: f32,
    front_z: f32,
    /// At the largest X, then at the smallest.
    side_x: [f32; 2],
    front_side_z: [f32; 2],
    rear_side_z: [f32; 2],
    rear_z: f32,
    front_mid_y: f32,
    rear_mid_y: f32,
    roof_y: f32,
    roof_front_z: f32,
    roof_rear_z: f32,
    roof_x: [f32; 2],
}

impl Extents {
    fn read(doc: &Document<'_>, mesh: &Mesh) -> Result<Self, Box<dyn std::error::Error>> {
        const STEP: f32 = 0.1;
        let value = |name| car_collision::collision_number(doc, name);
        let [centre_x, bottom_y, front_z, left_x, right_x, rear_z, roof_y] = mesh.bounds.description_extents()?;
        let mut e = Self {
            centre_x,
            bottom_y,
            front_z,
            side_x: [left_x, right_x],
            front_side_z: [value("m_cs_front_left_z")?, value("m_cs_front_right_z")?],
            rear_side_z: [value("m_cs_rear_left_z")?, value("m_cs_rear_right_z")?],
            rear_z,
            front_mid_y: value("m_cs_front_mid_y")?,
            rear_mid_y: value("m_cs_rear_mid_y")?,
            roof_y,
            roof_front_z: value("m_cs_roof_front_z")?,
            roof_rear_z: value("m_cs_roof_rear_z")?,
            roof_x: [value("m_cs_roof_left_x")?, value("m_cs_roof_right_x")?],
        };
        // Down onto the bonnet and the boot, 0.1 m inside the ends.
        let above = |z| first_hit(mesh, [centre_x, roof_y + STEP, z], [centre_x, bottom_y, z]);
        if let Some(p) = above(front_z - STEP) {
            e.front_mid_y = p[1];
        }
        if let Some(p) = above(rear_z + STEP) {
            e.rear_mid_y = p[1];
        }
        // From the sides to the middle, at the two ends: how fast the
        // corners narrow.
        let middle = (rear_z + front_z) * 0.5;
        for k in 0..2 {
            let outside = if k == 0 { e.side_x[k] + STEP } else { e.side_x[k] - STEP };
            let z = front_z - STEP;
            let y = (e.front_mid_y + bottom_y) * 0.5;
            if let Some(p) = first_hit(mesh, [outside, y, z], [0., y, z]) {
                e.front_side_z[k] = z;
                // [D] The original tests the sign of X for both sides, so
                // the corner at the smallest X keeps the end's Z.
                if 0. < p[0] {
                    let corner = front_z - e.side_x[k] / p[0] * STEP;
                    e.front_side_z[k] = if middle < corner { corner } else { middle };
                }
            }
            let z = rear_z + STEP;
            let y = (e.rear_mid_y + bottom_y) * 0.5;
            if let Some(p) = first_hit(mesh, [outside, y, z], [0., y, z]) {
                e.rear_side_z[k] = z;
                if 0. < p[0] {
                    let corner = e.side_x[k] / p[0] * STEP + rear_z;
                    e.rear_side_z[k] = if corner < middle { corner } else { middle };
                }
            }
        }
        // The roof's edges, 0.1 m below its top.
        let y = roof_y - STEP;
        if let Some(p) = first_hit(mesh, [centre_x, y, front_z + STEP], [centre_x, y, rear_z]) {
            e.roof_front_z = p[2];
        }
        if let Some(p) = first_hit(mesh, [centre_x, y, rear_z - STEP], [centre_x, y, front_z]) {
            e.roof_rear_z = p[2];
        }
        let z = (e.roof_rear_z + e.roof_front_z) * 0.5;
        if let Some(p) = first_hit(mesh, [left_x + STEP, y, z], [right_x, y, z]) {
            e.roof_x[0] = p[0];
        }
        if let Some(p) = first_hit(mesh, [right_x - STEP, y, z], [left_x, y, z]) {
            e.roof_x[1] = p[0];
        }
        Ok(e)
    }

    /// 0x995D10 with no inset.
    fn points(&self) -> [V; 16] {
        let e = self;
        let column = |x: f32, z: f32, top: f32| [[x, e.bottom_y, z], [x, top, z]];
        let [a, b] = column(e.centre_x, e.front_z, e.front_mid_y);
        let [c, d] = column(e.side_x[0], e.front_side_z[0], e.front_mid_y);
        let [f, g] = column(e.side_x[1], e.front_side_z[1], e.front_mid_y);
        let [h, i] = column(e.centre_x, e.rear_z, e.rear_mid_y);
        let [j, k] = column(e.side_x[0], e.rear_side_z[0], e.rear_mid_y);
        let [l, m] = column(e.side_x[1], e.rear_side_z[1], e.rear_mid_y);
        let roof = |x, z| [x, e.roof_y, z];
        let [x0, x1] = e.roof_x;
        [
            a, b, c, d, f, g, h, i, j, k, l, m,
            roof(x0, e.roof_front_z),
            roof(x0, e.roof_rear_z),
            roof(x1, e.roof_rear_z),
            roof(x1, e.roof_front_z),
        ]
    }
}

/// A face: outward normal and distance.
type Plane = (V, f32);

/// 0x9BF7D0: the faces of the points' convex hull (points up to 0.01 outside
/// a face count as on it; a face within 0.999 of an earlier one's direction
/// is dropped).
fn planes(points: &[V]) -> Vec<Plane> {
    let mut out: Vec<Plane> = Vec::new();
    let mut centre = [0.; 3];
    for p in points {
        centre = std::array::from_fn(|k| p[k] + centre[k]);
    }
    let share = 1. / points.len() as f32;
    let centre = centre.map(|v| share * v);
    for (i, &a) in points.iter().enumerate() {
        for (j, &b) in points.iter().enumerate().skip(i + 1) {
            for &c in &points[j + 1..] {
                let n = cross(sub(c, a), sub(b, a));
                let size = length(n);
                if size <= 0. {
                    continue;
                }
                let inverse = 1. / size;
                let mut n = n.map(|v| inverse * v);
                let mut distance = dot(n, a);
                if distance < dot(n, centre) {
                    n = n.map(|v| -v);
                    distance = -distance;
                }
                if points.iter().all(|&p| dot(n, p) <= distance + 0.01) && out.iter().all(|&(m, _)| dot(m, n) < 0.999) {
                    out.push((n, distance));
                }
            }
        }
    }
    out
}

/// 0xA15F50: the corners and triangles of the body bounded by `planes`.
fn corners(planes: &[Plane]) -> (Vec<V>, Vec<[u32; 3]>) {
    let mut points: Vec<V> = Vec::new();
    let mut faces: Vec<[usize; 3]> = Vec::new();
    for (i, &(n, d)) in planes.iter().enumerate() {
        for (j, &(m, e)) in planes.iter().enumerate().skip(i + 1) {
            let line = cross(n, m);
            if length(line) <= 0. {
                continue;
            }
            // From the first face's foot along it to the second face.
            let to = cross(line, n);
            let foot = n.map(|v| d * v);
            let start = along(foot, to, (e - dot(foot, m)) / dot(to, m));
            for (k, &(o, f)) in planes.iter().enumerate().skip(j + 1) {
                let slope = dot(line, o);
                if slope == 0. {
                    continue;
                }
                let p = along(start, line, (f - dot(start, o)) / slope);
                if planes.iter().enumerate().all(|(l, &(q, g))| l == i || l == j || l == k || dot(p, q) <= g + MEET) {
                    points.push(p);
                    faces.push([i, j, k]);
                }
            }
        }
    }
    for i in 0..points.len() {
        for j in i + 1..points.len() {
            if length(sub(points[j], points[i])) < 0.05 {
                points[j] = points[i];
            }
        }
    }
    // One index per distinct corner.
    let mut distinct: Vec<V> = Vec::new();
    let index: Vec<usize> = points
        .iter()
        .map(|&p| {
            distinct.iter().position(|&q| length(sub(p, q)) < 5e-5).unwrap_or_else(|| {
                distinct.push(p);
                distinct.len() - 1
            })
        })
        .collect();
    let mut triangles = Vec::new();
    for (i, &(n, _)) in planes.iter().enumerate() {
        // The original takes the middle over merged corners too, each as
        // often as it was found.
        let found: Vec<usize> = index.iter().zip(&faces).filter(|(_, face)| face.contains(&i)).map(|(at, _)| *at).collect();
        let mut ring: Vec<usize> = Vec::new();
        for &at in &found {
            if !ring.contains(&at) {
                ring.push(at);
            }
        }
        if ring.len() < 3 {
            continue;
        }
        let share = 1. / found.len() as f32;
        let centre: V = std::array::from_fn(|k| found.iter().map(|&r| distinct[r][k]).sum::<f32>() * share);
        let axis = if n[1].abs() >= 0.9 { [0., 0., 1.] } else { [0., 1., 0.] };
        let across = cross(axis, n);
        let up = cross(n, across);
        let angle = |r: usize| {
            let v = sub(distinct[r], centre);
            dot(v, up).sim_atan2(dot(v, across))
        };
        ring.sort_by(|&a, &b| angle(a).total_cmp(&angle(b)));
        // The mesh builder (0xB44E80) turns its normals around, so the
        // corners of a face run clockwise seen from outside.
        for w in ring[1..].windows(2) {
            triangles.push([ring[0] as u32, w[1] as u32, w[0] as u32]);
        }
    }
    (distinct, triangles)
}

/// The point of a triangle nearest to `p`.
fn nearest_on([a, b, c]: [V; 3], p: V) -> V {
    let (ab, ac) = (sub(b, a), sub(c, a));
    let ap = sub(p, a);
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0. && d2 <= 0. {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0. && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        return along(a, ab, d1 / (d1 - d3));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0. && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        return along(a, ac, d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 - d3 >= 0. && d5 - d6 >= 0. {
        return along(b, sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let inverse = 1. / (va + vb + vc);
    along(along(a, ab, vb * inverse), ac, vc * inverse)
}

/// 0x99D080: the nearest point of the mesh.
fn snap(mesh: &Mesh, p: V) -> V {
    let mut best = (f32::MAX, p);
    for t in &mesh.triangles {
        let q = nearest_on(t.map(|i| mesh.points[i as usize]), p);
        let away = sub(p, q);
        let squared = dot(away, away);
        if squared < best.0 {
            best = (squared, q);
        }
    }
    best.1
}

/// The largest reach of the points along `n`.
fn reach(points: &[V], n: V) -> f32 {
    points.iter().map(|&p| dot(p, n)).fold(-f32::MAX, |a, b| if a < b { b } else { a })
}
/// `n` laid level.
fn level(n: V) -> V {
    let n = [n[0], 0., n[2]];
    let size = length(n);
    n.map(|v| v / size)
}

/// 0x9E0240: the slabs for shapes of margin `margin`, X first. A slab with
/// fewer than four triangles gets no shape and is left out.
pub fn build(doc: &Document<'_>, mesh: &Mesh, lift: FloorLift, margin: f32) -> Result<Vec<Slab>, Box<dyn std::error::Error>> {
    let number = |name| car_collision::collision_numbers::<1>(doc, name).map(|v| v.map(|v| v[0]));
    let count = |name| -> Result<usize, Box<dyn std::error::Error>> {
        let n = number(name)?.unwrap_or(1.);
        // Three cuts each way have a place in the description.
        if !(1. ..=4.).contains(&n) || n.fract() != 0. {
            return Err("unsupported collision body division".into());
        }
        Ok(n as usize)
    };
    let (columns, rows) = (count("m_subdivX")?, count("m_subdivZ")?);
    let cuts = |name| car_collision::collision_numbers::<3>(doc, name).map(|v| v.unwrap_or([0.25, 0.5, 0.75]));
    let (cuts_x, cuts_z) = (cuts("m_subdivX_pos")?, cuts("m_subdivZ_pos")?);
    let flag = |name| number(name).map(|v| v.is_some_and(|v| v != 0.));
    let (back, bottom, front) = (flag("m_flatten_back")?, flag("m_flatten_bottom")?, flag("m_flatten_front")?);
    let e = Extents::read(doc, mesh)?;
    let body = planes(&e.points());
    let mut out = Vec::with_capacity(columns * rows);
    // The original counts X in the outer loop and stores X first within Z.
    for z in 0..rows {
        for x in 0..columns {
            let part = |cuts: [f32; 3], i: usize, n: usize| {
                [if i == 0 { 0. } else { cuts[i - 1] }, if i + 1 < n { cuts[i] } else { 1. }]
            };
            let [x0, x1] = part(cuts_x, x, columns).map(|t| (e.side_x[0] - e.side_x[1]) * t + e.side_x[1]);
            let [z0, z1] = part(cuts_z, z, rows).map(|t| (e.front_z - e.rear_z) * t + e.rear_z);
            let mut cut = body.clone();
            cut.extend([
                ([-1., 0., 0.], -x0),
                ([1., 0., 0.], x1),
                ([0., 0., -1.], -z0),
                ([0., 0., 1.], z1),
            ]);
            let points: Vec<V> = corners(&cut)
                .0
                .into_iter()
                .map(|p| {
                    let p = snap(mesh, p);
                    [p[0], lift.apply(p[1]), p[2]]
                })
                .collect();
            if points.len() < 4 {
                continue;
            }
            let mut faces = planes(&points);
            for (n, d) in &mut faces {
                if bottom && std::f32::consts::FRAC_1_SQRT_2 < -n[1] {
                    *n = [0., -1., 0.];
                    *d = reach(&points, *n);
                }
                let upright = std::f32::consts::FRAC_1_SQRT_2;
                if (z == 0 && back && 0.906_307_8 < -n[2]) || (z == 2 && front && n[1].abs() < upright) {
                    *n = level(*n);
                    *d = reach(&points, *n);
                }
            }
            for (n, d) in &mut faces {
                let inner = (x + 1 != columns && 0.999 < n[0])
                    || (x != 0 && n[0] < -0.999)
                    || (z + 1 != rows && 0.999 < n[2])
                    || (z != 0 && n[2] < -0.999);
                *d += SKIN;
                if !inner {
                    *d -= margin;
                }
            }
            let (points, triangles) = corners(&faces);
            if triangles.len() >= 4 {
                out.push(Slab { points: points.into_iter().map(|p| [p[0], p[1], p[2], 1.]).collect(), triangles });
            }
        }
    }
    if out.is_empty() {
        return Err(Error("collision body without slabs").into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_gets_six_faces_and_a_closed_surface() {
        let points: Vec<V> = (0..8).map(|i| [0, 1, 2].map(|k| if i >> k & 1 == 0 { -1. } else { 2. })).collect();
        let faces = planes(&points);
        assert_eq!(faces.len(), 6);
        let (points, triangles) = corners(&faces);
        assert_eq!((points.len(), triangles.len()), (8, 12));
        for t in &triangles {
            let [a, b, c] = t.map(|i| points[i as usize]);
            // Clockwise from outside.
            assert!(dot(cross(sub(b, a), sub(c, a)), sub(a, [0.5; 3])) < 0.);
        }
        // Four faces meet at the top of a pyramid, turned so that nothing is
        // exact.
        let (s, c) = 0.7f32.sim_sin_cos();
        let pyramid: Vec<V> = [[-1., 0., -1.], [1., 0., -1.], [1., 0., 1.], [-1., 0., 1.], [0., 1.3, 0.]]
            .iter()
            .map(|p| [p[0] * c - p[1] * s, p[0] * s + p[1] * c + 0.3, p[2] - 2.1])
            .collect();
        let faces = planes(&pyramid);
        let (points, triangles) = corners(&faces);
        assert_eq!((faces.len(), points.len(), triangles.len()), (5, 5, 6));
        assert_eq!(nearest_on([[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]], [0.25, 0.25, 3.]), [0.25, 0.25, 0.]);
        assert_eq!(nearest_on([[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]], [2., -1., 0.]), [1., 0., 0.]);
    }

    /// Every shipped car: nine closed slabs with outward faces, turned like
    /// the source mesh, whose surface with the margin stays near the car's
    /// single hull.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_cars_body_divides_into_nine_closed_slabs() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let mut names: Vec<String> = std::fs::read_dir(root.join("cars"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_lowercase())
            .collect();
        names.sort();
        let (mut cars, mut wrong) = (0, Vec::new());
        for name in &names {
            let Ok(model) = crate::car::Car::new(name) else { continue };
            let Ok(ned) = grid_formats::game_fs::read(root.join(model.file(".ned"))) else { continue };
            let doc = grid_formats::binxml::read(&ned).unwrap();
            let mesh = car_collision::read(&doc).unwrap();
            let clearance = car_collision::ground_clearance(&doc).unwrap();
            let lift = FloorLift::new(mesh.bounds.min[1], mesh.bounds.max[1], clearance, 0.05).unwrap();
            let slabs = build(&doc, &mesh, lift, ROUND_MARGIN).unwrap();
            cars += 1;
            let mut open = 0;
            let mut turned = 0f32;
            for slab in &slabs {
                let at = |i: u32| -> V { std::array::from_fn(|k| slab.points[i as usize][k]) };
                let count = slab.points.len() as f32;
                let centre: V = std::array::from_fn(|k| slab.points.iter().map(|p| p[k]).sum::<f32>() / count);
                let mut edges = std::collections::BTreeMap::new();
                let (mut all, mut back) = (0., 0.);
                for t in &slab.triangles {
                    let [a, b, c] = t.map(at);
                    let area = cross(sub(b, a), sub(c, a));
                    all += length(area);
                    if dot(area, sub(a, centre)) > 0. {
                        back += length(area);
                    }
                    for k in 0..3 {
                        let (a, b) = (t[k], t[(k + 1) % 3]);
                        *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
                    }
                }
                // Merging corners closer than 0.05 m, as the original does,
                // can bend a face's outline so that its fan folds over.
                turned = turned.max(back / all);
                // Every edge has a neighbour, but for a narrow strip that
                // folds when its corners merge (cam, r10: three edges).
                // `m_flatten_bottom` covers the bottom several times.
                open += edges.values().filter(|n| **n < 2).count();
            }
            // The two shapes' reach in the six main directions.
            let hull: Vec<V> = mesh.points.iter().map(|p| [p[0], lift.apply(p[1]), p[2]]).collect();
            let all: Vec<V> = slabs.iter().flat_map(|s| s.points.iter().map(|p| [p[0], p[1], p[2]])).collect();
            let gaps: Vec<f32> = [[1., 0., 0.], [-1., 0., 0.], [0., 1., 0.], [0., -1., 0.], [0., 0., 1.], [0., 0., -1.]]
                .into_iter()
                .map(|n| (reach(&all, n) + ROUND_MARGIN) - (reach(&hull, n) + SKIN))
                .collect();
            println!("{name} slabs {} open {open} turned {turned:.4} gaps {gaps:.3?}", slabs.len());
            if slabs.len() != 9 || open > 3 || turned > 0.03 || gaps.iter().any(|g| g.abs() > 0.15) {
                wrong.push(format!("{name} slabs {} open {open} turned {turned:.4} gaps {gaps:.3?}", slabs.len()));
            }
        }
        assert!(cars > 40 && wrong.is_empty(), "{cars} cars, wrong: {wrong:#?}");
    }
}
