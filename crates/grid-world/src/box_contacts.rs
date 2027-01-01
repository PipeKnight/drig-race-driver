//! AE8AD0 for a moving collision mesh (shape kind 7: a car or piece hull)
//! against a static box primitive (kind 0: route prop boxes). The original
//! world constructor B18E70 dispatches every pair of convex kinds {0, 3..7}
//! to AE8AD0: one B7F740/B7F520 query over the whole box (B7EA60 distance,
//! B7ED10 sampled penetration), AEE640 orientation and the AE2FA0 manifold
//! with the box face of B3D890. Packed road chunks (kind 11) instead go
//! triangle by triangle through AEA1F0 (`packed_contacts`).
//!
//! The box takes the packed path's static role (shape B of the query, second
//! manifold feature), so the published records keep the packed convention:
//! the normal pushes the mesh. AE8AD0 itself runs with the mesh as A; the two
//! assignments differ only in signs and witness order, which AEE640 and
//! AE2FA0 treat symmetrically. B7F740 expresses the box in the mesh's frame
//! for the distance and penetration queries, so the 44 sampled directions
//! stay in that frame, and the witnesses go back to the world.
use crate::{
    Error,
    contact_manifold::{self, Contact, Face, Settings},
    convex_distance::{ContactSettings, Context, Extra, Hull},
    physical_pose::Matrix,
};

type V = [f32; 4];
fn dot(a: V, b: V) -> f32 {
    (a[0] * b[0] + a[1] * b[1]) + (a[2] * b[2] + a[3] * b[3])
}
fn sub(a: V, b: V) -> V {
    std::array::from_fn(|j| a[j] - b[j])
}

/// B7F740's frame change for a rigid pose `matrix` (unit axes in rows 0..2,
/// origin in row 3): a world point or direction (`w` = 0) in the pose's
/// frame, and back. The distance loop then works near the moving body, not
/// a few kilometres from the origin.
pub(crate) fn to_frame(matrix: &Matrix, p: V) -> V {
    let d = if p[3] == 0. { p } else { sub(p, matrix[3]) };
    let local = |k: usize| (d[0] * matrix[k][0] + d[1] * matrix[k][1]) + d[2] * matrix[k][2];
    [local(0), local(1), local(2), p[3]]
}
pub(crate) fn from_frame(matrix: &Matrix, p: V) -> V {
    std::array::from_fn(|j| {
        if j == 3 {
            p[3]
        } else {
            (p[0] * matrix[0][j] + p[1] * matrix[1][j]) + (p[2] * matrix[2][j] + p[3] * matrix[3][j])
        }
    })
}
/// B7F740: a cached direction shorter than 1e-3 starts along world +x.
pub(crate) fn cold_start(direction: V) -> V {
    if dot(direction, direction) < 1e-6 { [1., 0., 0., 0.] } else { direction }
}
pub(crate) const IDENTITY: Matrix = [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.]];

/// A box primitive: unit axes in rows 0..2, centre in row 3, half extents
/// along the axes and the shape margin (TEMPLATESHAPEBOX `shell`).
#[derive(Clone, Debug)]
pub struct BoxShape {
    pub matrix: Matrix,
    pub half: [f32; 3],
    pub margin: f32,
}

impl BoxShape {
    /// The segment query's callback B40F50 with its clip ADF0F0: where the
    /// segment from `start` by `delta` enters the box
    /// ([`crate::round_contacts::Entry`]). The margin does not count.
    pub fn entry(&self, start: V, delta: V) -> Option<crate::round_contacts::Entry> {
        let m = &self.matrix;
        let along = |v: V, k: usize| (0..3).map(|j| v[j] * m[k][j]).sum::<f32>();
        let offset: V = std::array::from_fn(|j| start[j] - m[3][j]);
        let (mut enter, mut leave, mut face) = (0f32, 1f32, None);
        // From inside: the face nearest to the start.
        let (mut nearest, mut inner) = (f32::MAX, (0, 1.));
        for k in 0..3 {
            let (o, d, half) = (along(offset, k), along(delta, k), self.half[k]);
            if half - o.abs() < nearest {
                (nearest, inner) = (half - o.abs(), (k, f32::copysign(1., o)));
            }
            if d == 0. {
                if o.abs() > half {
                    return None;
                }
                continue;
            }
            let side = f32::copysign(1., d);
            let (near, far) = ((-side * half - o) / d, (side * half - o) / d);
            if near > enter {
                (enter, face) = (near, Some((k, -side)));
            }
            leave = leave.min(far);
        }
        if enter > leave {
            return None;
        }
        let (k, side) = face.unwrap_or(inner);
        Some(crate::round_contacts::Entry { fraction: enter, normal: m[k].map(|v| v * side) })
    }

    /// Corner `i` has local sign bits (x, y, z) = bits 0, 1, 2 of `i`.
    fn corner(&self, sign: [f32; 3]) -> V {
        let m = &self.matrix;
        let mut p = m[3];
        for k in 0..3 {
            let h = sign[k] * self.half[k];
            for (j, value) in p.iter_mut().enumerate().take(3) {
                *value += h * m[k][j];
            }
        }
        p[3] = 1.;
        p
    }
    pub(crate) fn corners(&self) -> [V; 8] {
        std::array::from_fn(|i| {
            self.corner(std::array::from_fn(
                |k| {
                    if i >> k & 1 == 0 { -1. } else { 1. }
                },
            ))
        })
    }

    /// B3D890: the face along the dominant local axis of `direction` (x on
    /// ties, then y), oriented when that component exceeds 0.99, four
    /// vertices in cyclic order.
    fn face(&self, direction: V) -> (V, [V; 4], bool) {
        let local: [f32; 3] = std::array::from_fn(|k| dot(direction, self.matrix[k]));
        let [x, y, z] = local.map(f32::abs);
        let k = if x < y || x < z {
            if z <= y { 1 } else { 2 }
        } else {
            0
        };
        let (i, j) = match k {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        let side = if local[k] <= 0. { -1. } else { 1. };
        let vertex = |si: f32, sj: f32| {
            let mut sign = [0.; 3];
            sign[k] = side;
            sign[i] = si;
            sign[j] = sj;
            self.corner(sign)
        };
        let normal = self.matrix[k].map(|v| side * v);
        let vertices = [
            vertex(1., 1.),
            vertex(1., -1.),
            vertex(-1., -1.),
            vertex(-1., 1.),
        ];
        (
            [normal[0], normal[1], normal[2], 0.],
            vertices,
            f32::from_bits(0x3f7d_70a4) < local[k].abs(),
        )
    }

    fn valid(&self) -> bool {
        self.matrix
            .iter()
            .flatten()
            .all(|v| v.is_finite() && v.abs() <= 1e5)
            && self.matrix[3][3] == 1.
            && self.matrix[..3].iter().all(|r| r[3] == 0.)
            && self
                .half
                .iter()
                .all(|h| h.is_finite() && *h > 0. && *h < 1e3)
            && self.margin.is_finite()
            && (0. ..=1.).contains(&self.margin)
    }
}

/// Contacts of `mesh` at `matrix` (margin `query.margin`, sampled directions
/// in the mesh frame) against `shape`, at most `capacity` (<= [`crate::MAX_CONTACTS_PER_COLLISION`]). Empty when
/// the shapes are farther apart than their margins. A pair met for the first
/// time: see [`contacts_cached`].
pub fn contacts<'m>(
    mesh: impl Into<Hull<'m>>,
    matrix: Matrix,
    shape: &BoxShape,
    query: &ContactSettings,
    capacity: usize,
) -> Result<Vec<Contact>, Error> {
    contacts_cached(mesh, matrix, shape, query, capacity, &mut [0.; 4])
}

/// [`contacts`] with the pair's cached direction (world space): B39500 hands
/// AE8AD0 the broadphase pair's +0x10, and B7F740 starts there (zero: +x),
/// rotated into the mesh's frame, and stores the final distance direction
/// back in world space, hit or miss: a body sliding along a wall starts each
/// tick from the last tick's direction. Unchanged when the query fails.
pub fn contacts_cached<'m>(
    mesh: impl Into<Hull<'m>>,
    matrix: Matrix,
    shape: &BoxShape,
    query: &ContactSettings,
    capacity: usize,
    direction: &mut V,
) -> Result<Vec<Contact>, Error> {
    let mesh = mesh.into();
    if capacity > crate::MAX_CONTACTS_PER_COLLISION || !shape.valid() {
        return Err(Error("invalid box contact controls"));
    }
    if capacity == 0 {
        return Ok(Vec::new());
    }
    let answer = answer(mesh, matrix, shape, query, capacity, direction);
    Ok(crate::unanswered::or_none(&[&matrix], answer)?.unwrap_or_default())
}

fn answer(
    mesh: Hull<'_>,
    matrix: Matrix,
    shape: &BoxShape,
    query: &ContactSettings,
    capacity: usize,
    direction: &mut V,
) -> Result<Vec<Contact>, Error> {
    let mut context = Context::new();
    let Touch::Deep(normal, witnesses, depth) =
        witness(&mut context, mesh, matrix, shape, query, direction)?
    else {
        return Ok(Vec::new());
    };
    let s = Settings {
        margin: query.margin,
        shape_margin: shape.margin,
        normal,
        fallback_point: witnesses[1],
        fallback_depth: depth,
        capacity,
    };
    let (box_normal, box_vertices, oriented) = shape.face(normal);
    let box_face = Face {
        normal: box_normal,
        vertices: &box_vertices,
        oriented,
        margin: shape.margin,
    };
    let Hull::Mesh(mesh) = mesh else {
        // A round piece: its B47590 feature (or a sphere's fallback).
        return crate::round_contacts::moving_round_polygon(mesh, matrix, box_face, &s, &[]);
    };
    let (mesh_feature, _) = contact_manifold::mesh_feature(&mut context, mesh, matrix, &s)?;
    contact_manifold::assemble_faces([mesh_feature.face(), box_face], &s, &[])
}

/// The B7F740 half of AE8AD0 (see [`witness`]).
pub(crate) enum Touch {
    /// No witnesses: farther apart than the margins.
    Apart,
    /// Witnesses at most 1e-3 apart: AE8AD0 makes no contact and AE34B0
    /// neither a record nor a ray cast.
    Within,
    /// The oriented normal that pushes the mesh, the witnesses, their distance.
    Deep(V, [V; 2], f32),
}

/// The B7F740 half of AE8AD0, shared with the swept test AE34B0
/// (`continuous::sweep_fixed`): the oriented normal that pushes the mesh,
/// the witnesses and their distance, unless the shapes are apart or the
/// distance is at most 1e-3. Updates the pair's cached `direction`.
pub(crate) fn witness(
    context: &mut Context,
    mesh: Hull<'_>,
    matrix: Matrix,
    shape: &BoxShape,
    query: &ContactSettings,
    direction: &mut V,
) -> Result<Touch, Error> {
    points_witness(
        context,
        mesh,
        matrix,
        &shape.corners(),
        &shape.matrix,
        shape.margin,
        query,
        direction,
    )
}

/// [`witness`] for any convex point set (world `points`, shape B, margin
/// `margin`) posed by `frame` (its axes give B7ED10's extra samples, its
/// translation orients the normal): a box's corners, or another body's
/// collision hull (AE34B0 between bodies, `continuous::sweep_fixed`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn points_witness(
    context: &mut Context,
    mesh: Hull<'_>,
    matrix: Matrix,
    points: &[V],
    frame: &Matrix,
    margin: f32,
    query: &ContactSettings,
    direction: &mut V,
) -> Result<Touch, Error> {
    // B7F740: the shape in the mesh's frame; the directions already are.
    let (mut few, mut many) = ([[0.; 4]; 8], Vec::new());
    let corners: &[V] = if let Some(few) = few.get_mut(..points.len()) {
        for (corner, &c) in few.iter_mut().zip(points) {
            *corner = to_frame(&matrix, c);
        }
        few
    } else {
        many.extend(points.iter().map(|&c| to_frame(&matrix, c)));
        &many
    };
    let axes = [0, 1, 2].map(|k| to_frame(&matrix, frame[k]));
    let local = context.contact_points(
        mesh,
        IDENTITY,
        corners,
        margin,
        Extra::Axes(axes),
        to_frame(&matrix, cold_start(*direction)),
        query,
    )?;
    *direction = from_frame(&matrix, local.direction);
    let Some(witnesses) = local.witnesses else {
        return Ok(Touch::Apart);
    };
    let witnesses = witnesses.map(|w| from_frame(&matrix, w));
    // AE8AD0: depth is the witness distance; nothing at or below 1e-3.
    let difference = sub(witnesses[0], witnesses[1]);
    let square = dot(difference, difference);
    let depth = if square == 0. {
        0.
    } else {
        let seed = crate::spawn::reference_seed(square, false)?;
        let product = seed * square;
        ((1. - product * seed) * product) * 0.5 + product
    };
    if depth <= f32::from_bits(0x3a83_126f) {
        return Ok(Touch::Within);
    }
    let inverse = 1. / depth;
    let normal = difference.map(|x| inverse * x);
    let (normal, witnesses) =
        contact_manifold::orient(frame[3], matrix[3], normal, witnesses)?;
    Ok(Touch::Deep(normal, witnesses, depth))
}

#[cfg(test)]
mod tests {

    use grid_math::SimMath;
    use super::*;
    use crate::collision_mesh::Mesh;

    fn cube(half: f32) -> Mesh {
        let points: Vec<V> = (0..8)
            .map(|i| {
                [
                    if i & 1 == 0 { -half } else { half },
                    if i & 2 == 0 { -half } else { half },
                    if i & 4 == 0 { -half } else { half },
                    1.,
                ]
            })
            .collect();
        let faces = [
            [0, 2, 3],
            [0, 3, 1],
            [4, 5, 7],
            [4, 7, 6],
            [0, 1, 5],
            [0, 5, 4],
            [2, 6, 7],
            [2, 7, 3],
            [0, 4, 6],
            [0, 6, 2],
            [1, 3, 7],
            [1, 7, 5],
        ];
        crate::collision_mesh::build(&points, &faces, 0).unwrap()
    }

    fn at(x: f32, y: f32, z: f32) -> Matrix {
        [
            [1., 0., 0., 0.],
            [0., 1., 0., 0.],
            [0., 0., 1., 0.],
            [x, y, z, 1.],
        ]
    }

    fn settings() -> ContactSettings {
        // An icosahedron-like spread is not needed: the six axes plus the
        // box axes B7ED10 adds already contain every face normal.
        let axes = [
            [1., 0., 0., 0.],
            [-1., 0., 0., 0.],
            [0., 1., 0., 0.],
            [0., -1., 0., 0.],
            [0., 0., 1., 0.],
            [0., 0., -1., 0.],
        ];
        ContactSettings {
            margin: 0.02,
            directions: std::array::from_fn(|i| axes[i % 6]),
        }
    }

    /// A wide, low box (a tyre wall lying on the road) and a mesh pushed 0.6 m
    /// into its side but only 0.1 m below its top: every contact pushes the
    /// mesh up out of the top, none down through the bottom face, as the
    /// per-triangle path did for Nuerburgring tyre wall 1508 (seed 1087).
    #[test]
    fn a_mesh_deep_in_a_box_side_is_never_pushed_down() {
        let mesh = cube(0.5);
        let wall = BoxShape {
            matrix: at(0., 0.5, 0.),
            half: [2., 0.5, 2.],
            margin: 0.02,
        };
        let hits = contacts(&mesh, at(-2.5 + 0.6 + 0.5, 1.4, 0.), &wall, &settings(), 16).unwrap();
        assert!(!hits.is_empty());
        for c in &hits {
            assert!(c.normal[1] > 0.99, "{c:?}");
        }
    }

    #[test]
    fn separated_shapes_give_nothing_and_margins_touch() {
        let mesh = cube(0.5);
        let block = BoxShape {
            matrix: at(0., 0., 0.),
            half: [0.5, 0.5, 0.5],
            margin: 0.02,
        };
        assert!(
            contacts(&mesh, at(0., 1.1, 0.), &block, &settings(), 16)
                .unwrap()
                .is_empty()
        );
        // 0.03 apart, inside the summed 0.04 margins: face contacts upward.
        let hits = contacts(&mesh, at(0., 1.03, 0.), &block, &settings(), 16).unwrap();
        assert!(!hits.is_empty());
        for c in &hits {
            assert!((c.normal[1] - 1.).abs() < 1e-4, "{c:?}");
            assert!(c.penetration > 0. && c.penetration < 0.02, "{c:?}");
        }
        assert_eq!(
            contacts(&mesh, at(0., 1.03, 0.), &block, &settings(), 1)
                .unwrap()
                .len(),
            1
        );
        assert!(contacts(&mesh, at(0., 1.03, 0.), &block, &settings(), crate::MAX_CONTACTS_PER_COLLISION + 1).is_err());
    }

    /// Le Mans route 0, 8,689 m (BARRIER_COLLISION §5.3): a car sliding along
    /// an 80 m, 8.5 cm armco plate 2.5 km from the origin, its core a few
    /// millimetres from the plate. The f32 distance loop can stop there with
    /// a direction tens of degrees off the plate's normal, along which the
    /// shapes overlap by metres; the far face and a 4 m deep manifold
    /// followed, in world coordinates or the mesh's frame, cold or cached.
    /// With such results sent to the sampled penetration path (and that
    /// path's own runs checked the same way; the two negative gaps overlap
    /// the cores) every contact pushes the mesh straight out of the near
    /// face, and stays shallow.
    #[test]
    fn a_mesh_beside_a_long_thin_plate_far_from_the_origin_is_pushed_out_of_its_near_face() {
        let mesh = cube(1.);
        let u = [0.864_399, 0., 0.502_806, 0.];
        let n = [-0.502_806, 0., 0.864_399, 0.];
        let centre = [712.8, 14.2, 2498.1, 1.];
        let plate = BoxShape {
            matrix: [u, [0., 1., 0., 0.], n, centre],
            half: [39.98, 0.459, 0.0428],
            margin: 0.01,
        };
        let yaw = u[2].sim_atan2(u[0]);
        let mut checked = 0;
        let mut worst = (1f32, 0f32);
        let mut failed = Vec::new();
        for k in 0..41 {
            let angle = yaw + (k as f32 - 20.) * 0.015;
            let (sin, cos) = angle.sim_sin_cos();
            let x = [cos, 0., -sin, 0.];
            let z = [sin, 0., cos, 0.];
            let extent = dot(x, n).abs() + dot(z, n).abs();
            for along in [-30., -17., -3., 9., 26.] {
                for gap in [-0.015, -0.004, 0.0003, 0.0009, 0.0018, 0.004, 0.008] {
                    let offset = plate.half[2] + extent + gap;
                    let origin: V = std::array::from_fn(|j| {
                        if j == 3 { 1. } else { centre[j] + along * u[j] + offset * n[j] + if j == 1 { 0.3 } else { 0. } }
                    });
                    let matrix = [x, [0., 1., 0., 0.], z, origin];
                    // The pair's direction from the ticks before, approaching
                    // from 5 cm in 1 cm steps (the car's lateral speed is far
                    // lower; the plate is met at least this gradually).
                    let mut direction = [0.; 4];
                    for step in (1..=5).rev() {
                        let mut earlier = matrix;
                        for j in 0..3 {
                            earlier[3][j] += n[j] * 0.01 * step as f32;
                        }
                        contacts_cached(&mesh, earlier, &plate, &settings(), 16, &mut direction).unwrap();
                    }
                    let cached = contacts_cached(&mesh, matrix, &plate, &settings(), 16, &mut direction).unwrap();
                    let cold = contacts(&mesh, matrix, &plate, &settings(), 16).unwrap();
                    for c in cached.iter().chain(&cold) {
                        worst.0 = worst.0.min(dot(c.normal, n));
                        worst.1 = worst.1.max(c.penetration);
                        if dot(c.normal, n) < 0.99 || c.penetration >= 0.05 {
                            failed.push(format!("angle {angle} along {along} gap {gap}: {c:?}"));
                        }
                        checked += 1;
                    }
                }
            }
        }
        eprintln!("plate contacts {checked}, least alignment {}, deepest {}, failed {}", worst.0, worst.1, failed.len());
        assert!(failed.is_empty(), "{}", failed[..failed.len().min(5)].join("
"));
        assert!(checked > 1000, "{checked}");
    }

    /// A rounded car-sized hull (half extents 0.95, 0.65, 2.3): six rings of
    /// eight points between two poles on the long axis. Like every shipped
    /// car hull it is not convex:
    /// two points in five 0.2 m further in.
    fn car() -> Mesh {
        car_and(&[])
    }

    /// [`car`] with more points that no face uses.
    fn car_and(strays: &[V]) -> Mesh {
        let (rings, sides) = (6usize, 8usize);
        let mut points: Vec<V> = Vec::new();
        for r in 0..rings {
            let t = std::f32::consts::PI * (r as f32 + 1.) / (rings as f32 + 1.);
            for k in 0..sides {
                let a = std::f32::consts::TAU * (k as f32 + 0.5 * (r % 2) as f32) / sides as f32;
                let dent = if (r + 3 * k) % 5 < 2 { 0.2 } else { 0. };
                points.push([(0.95 - dent) * t.sim_sin() * a.sim_cos(), (0.65 - dent) * t.sim_sin() * a.sim_sin(), (dent - 2.3) * t.sim_cos(), 1.]);
            }
        }
        let (first, last) = (points.len(), points.len() + 1);
        points.push([0., 0., -2.3, 1.]);
        points.push([0., 0., 2.3, 1.]);
        let mut faces = Vec::new();
        for k in 0..sides {
            let n = (k + 1) % sides;
            faces.push([first, n, k].map(|v| v as u32));
            let top = (rings - 1) * sides;
            faces.push([last, top + k, top + n].map(|v| v as u32));
            for r in 0..rings - 1 {
                let (a, b) = (r * sides, (r + 1) * sides);
                // An odd ring is turned half a side forward.
                if r % 2 == 0 {
                    faces.push([a + k, a + n, b + k].map(|v| v as u32));
                    faces.push([a + n, b + n, b + k].map(|v| v as u32));
                } else {
                    faces.push([a + k, b + n, b + k].map(|v| v as u32));
                    faces.push([a + k, a + n, b + n].map(|v| v as u32));
                }
            }
        }
        points.extend(strays);
        crate::collision_mesh::build(&points, &faces, 0).unwrap()
    }

    /// The hull of `gtr` has a point without a face, low at its nose
    /// (`body_geometry::every_cars_hull_makes_contacts_from_every_side`). The
    /// search for the farthest point took it, no face was found there, and
    /// the error took cars out of the race (San Francisco, Pro Tuned and Pro
    /// Muscle). Such points change nothing.
    #[test]
    fn a_point_without_a_face_is_no_part_of_the_hull() {
        let strays = [[0., 0.9, 0., 1.], [1.1, 0., 0.5, 1.], [-1.1, 0.2, -1., 1.], [0., 0., 2.6, 1.], [0., -0.9, 0., 1.]];
        let (plain, mesh) = (car(), car_and(&strays));
        let n = plain.point_count();
        assert!((0..n).all(|i| mesh.on_a_face(i)) && (n..n + strays.len()).all(|i| !mesh.on_a_face(i)));
        let query = spread();
        let shape = BoxShape { matrix: at(0., 0., 0.), half: [1., 1., 1.], margin: 0.02 };
        let mut touching = 0;
        for i in 0..40 {
            for j in 0..7 {
                let pose = |d: f32| {
                    let (yaw, pitch) = (i as f32 * 0.157, j as f32 * 0.3 - 0.9);
                    turned(yaw * 3., pitch * 0.5, [d * yaw.sim_cos() * pitch.sim_cos(), d * pitch.sim_sin(), d * yaw.sim_sin() * pitch.sim_cos()])
                };
                for d in [1.2, 1.6, 2., 2.4, 2.8, 3.2] {
                    let without = contacts(&plain, pose(d), &shape, &query, 16).unwrap();
                    assert_eq!(contacts(&mesh, pose(d), &shape, &query, 16).unwrap(), without, "{i} {j} {d}");
                    touching += usize::from(!without.is_empty());
                }
            }
        }
        assert!(touching > 500, "{touching}");
        // Should the search return one all the same, a face stands in.
        let s = Settings { margin: 0.02, shape_margin: 0.02, normal: [0., -1., 0., 0.], fallback_point: [0., 0., 0., 1.], fallback_depth: 0.1, capacity: 4 };
        assert!(contact_manifold::mesh_feature(&mut Context::new(), &mesh, at(0., 0., 0.), &s).is_ok());
    }

    /// 44 even directions (a Fibonacci sphere), like the original's table.
    fn spread() -> ContactSettings {
        ContactSettings {
            margin: 0.02,
            directions: std::array::from_fn(|i| {
                let y = 1. - 2. * (i as f32 + 0.5) / 44.;
                let (r, a) = ((1. - y * y).sqrt(), 2.399_963 * i as f32);
                [r * a.sim_cos(), y, r * a.sim_sin(), 0.]
            }),
        }
    }

    fn turned(yaw: f32, pitch: f32, origin: [f32; 3]) -> Matrix {
        let ((s, c), (sp, cp)) = (yaw.sim_sin_cos(), pitch.sim_sin_cos());
        [[c, 0., -s, 0.], [s * sp, cp, c * sp, 0.], [s * cp, -sp, c * cp, 0.], [origin[0], origin[1], origin[2], 1.]]
    }

    /// A car always touches what it overlaps. Its hull is not convex, and the
    /// climbing support search stopped short on it: some overlapping
    /// poses had no contact, tick after tick. The shapes are the two that
    /// showed it: Jarama route 1's armco rail 823 (soak seed 20410: the car
    /// drove into it and was then pushed 1.1 m down through the road) and a
    /// triangle of Okutama route 2's 100 m high boundary sheet (the car passed
    /// through it).
    #[test]
    fn an_overlapping_car_always_touches_a_long_rail_and_a_high_sheet() {
        assert!(cube(1.).is_convex());
        let mesh = car();
        assert!(!mesh.is_convex());
        let query = spread();
        let rail = BoxShape {
            matrix: [
                [0.144_488_68, -0.054_498_29, 0.988_004_57, 0.],
                [0.021_711_983, 0.998_416_4, 0.051_895_77, 0.],
                [-0.989_268_7, 0.013_960_553, 0.145_439_1, 0.],
                [262.4828, -8.423_584, -182.072_14, 1.],
            ],
            half: [3.279_999, 0.480_000_05, 0.205_004_53],
            margin: 0.02,
        };
        let sheet = [
            [289.990_66, -0.000_619_515_8, -899.278_93, 1.],
            [304.001_16, -0.000_619_515_8, -891.2134, 1.],
            [304.001_16, 99.999_084, -891.2134, 1.],
        ];
        // The sheet's plane, and whether a world point of it at height y >= 0
        // lies inside the triangle.
        let n = [-0.498_9f32, 0., 0.866_6, 0.];
        let side = |p: [f32; 3]| n[0] * (p[0] - sheet[0][0]) + n[2] * (p[2] - sheet[0][2]);
        let inside = |p: [f32; 3]| {
            let t = (p[0] - sheet[0][0]) / (sheet[1][0] - sheet[0][0]);
            t < 1. && p[1] > 0. && p[1] < t * 100.
        };
        let points: Vec<V> = (0..mesh.point_count()).filter_map(|i| mesh.point(i)).collect();
        let world = |m: &Matrix, p: V| -> [f32; 3] {
            std::array::from_fn(|k| p[0] * m[0][k] + p[1] * m[1][k] + p[2] * m[2][k] + m[3][k])
        };
        let mut poses = [0; 2];
        let mut missed = [Vec::new(), Vec::new()];
        for i in 0..90 {
            for j in 0..90 {
                let (yaw, pitch) = (i as f32 * 0.07, (j % 7) as f32 * 0.03 - 0.09);
                let (u, w) = ((j % 15) as f32 * 0.35 - 2.45, (j / 15) as f32 * 0.5 - 1.25);
                let m = rail.matrix;
                let at: [f32; 3] = std::array::from_fn(|k| m[3][k] + u * m[0][k] + w * m[2][k]);
                let pose = turned(yaw, pitch, at);
                // A hull point 5 cm inside the rail: they overlap.
                let deep = points.iter().any(|&p| {
                    let p = world(&pose, p);
                    let d = [p[0] - m[3][0], p[1] - m[3][1], p[2] - m[3][2], 0.];
                    (0..3).all(|k| dot(d, m[k]).abs() < rail.half[k] - 0.05)
                });
                if deep {
                    poses[0] += 1;
                    if contacts(&mesh, pose, &rail, &query, 16).unwrap().is_empty() {
                        missed[0].push(format!("yaw {yaw} pitch {pitch} u {u} w {w}"));
                    }
                }
                let depth = j as f32 * 0.05 - 2.25;
                let foot = [298. + 0.03 * i as f32, 23.9];
                let z = sheet[0][2] + (foot[0] - sheet[0][0]) * 0.575_67;
                let at = [foot[0] + depth * n[0], foot[1], z + depth * n[2]];
                let pose = turned(yaw, pitch, at);
                // The segment from the centre to a hull point 10 cm past the
                // plane crosses the triangle: they overlap.
                let deep = points.iter().any(|&p| {
                    let p = world(&pose, p);
                    let (a, b) = (side(at), side(p));
                    let t = a / (a - b);
                    a * b < 0. && b.abs() > 0.1 && inside(std::array::from_fn(|k| at[k] + t * (p[k] - at[k])))
                });
                if deep {
                    poses[1] += 1;
                    let hit = Context::new()
                        .contact_triangle(&mesh, pose, sheet, 0., [1., 0., 0., 0.], &query)
                        .unwrap();
                    match hit.witnesses {
                        Some([a, b]) => {
                            let d = sub(a, b);
                            assert!(dot(d, d) < 9., "sheet yaw {yaw} depth {depth}: {a:?} {b:?}");
                        }
                        None => missed[1].push(format!("yaw {yaw} pitch {pitch} depth {depth}")),
                    }
                }
            }
        }
        let [r, s] = &missed;
        eprintln!("overlapping rail and sheet poses {poses:?}, missed {} and {}", r.len(), s.len());
        assert!(poses.iter().all(|&n| n > 1000), "{poses:?}");
        assert!(r.is_empty() && s.is_empty(), "{:?} {:?}", r.first(), s.first());
    }

    #[test]
    fn box_faces_follow_the_dominant_local_axis() {
        let b = BoxShape {
            matrix: at(1., 2., 3.),
            half: [1., 2., 3.],
            margin: 0.,
        };
        let (n, v, oriented) = b.face([0., -1., 0., 0.]);
        assert_eq!(n, [0., -1., 0., 0.]);
        assert!(oriented);
        assert!(v.iter().all(|p| p[1] == 0.));
        let (n, _, oriented) = b.face([0.7, 0.7, 0., 0.]);
        assert_eq!(n, [1., 0., 0., 0.]);
        assert!(!oriented);
    }
}
