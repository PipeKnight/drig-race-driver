//! A cheap answer for the road triangles a hull stays clear of. AUTHORED.
//!
//! The distance query and the ray cast of a hull against a triangle take some
//! thousand cycles each, and on an ordinary road nearly all of them end
//! without a contact: the floor of a car is some 15 cm above the triangles
//! its bounds reach. Here the hull's own box has to stay on one side of the
//! triangle's plane, with room to spare, from the start to the end of the
//! step. The callers skip their queries only when every triangle is clear, so
//! what one query leaves for the next is the same as before.
use crate::{collision_mesh::Mesh, physical_pose::Matrix};

type P = [f32; 3];

/// Room beyond the margins, in metres: the distance query looks 1 cm further
/// than its margins.
const SPARE: f32 = 0.02;
/// The ray cast stops within a thousandth of its largest point difference.
const RELATIVE: f32 = 2e-3;
/// Above this the queries refuse a coordinate.
const DOMAIN: f32 = 1e5;

/// The box of a hull at the start of a step, and the step.
pub(crate) struct Moving {
    centre: P,
    /// The box's half edges in the world.
    edges: [P; 3],
    step: P,
    /// At least the distance from the centre to any point of the moving box.
    size: f32,
}

fn sub(a: P, b: P) -> P {
    std::array::from_fn(|j| a[j] - b[j])
}
fn dot(a: P, b: P) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn absolute(a: P) -> f32 {
    a[0].abs() + a[1].abs() + a[2].abs()
}

impl Moving {
    /// None where a query would refuse the pose.
    pub(crate) fn new(mesh: &Mesh, start: &Matrix, end: &Matrix) -> Option<Self> {
        if !start.iter().chain(end).flatten().all(|v| v.abs() <= DOMAIN) {
            return None;
        }
        let [low, high] = mesh.extent();
        let edges = std::array::from_fn(|k| {
            let half = 0.5 * (high[k] - low[k]);
            std::array::from_fn(|j| half * start[k][j])
        });
        let centre = std::array::from_fn(|j| {
            (0..3).fold(start[3][j], |sum, k| sum + 0.5 * (low[k] + high[k]) * start[k][j])
        });
        let step = std::array::from_fn(|j| end[3][j] - start[3][j]);
        let size = edges.iter().fold(absolute(step), |sum, &e| sum + absolute(e));
        Some(Self { centre, edges, step, size })
    }

    /// Whether the hull stays further than `margin` from the triangle's plane,
    /// on one side of it, for the whole step.
    pub(crate) fn clear(&self, triangle: [P; 3], margin: f32) -> bool {
        let [a, b, c] = triangle;
        let (first, second) = (sub(b, a), sub(c, a));
        let normal = [
            first[1] * second[2] - first[2] * second[1],
            first[2] * second[0] - first[0] * second[2],
            first[0] * second[1] - first[1] * second[0],
        ];
        let length = dot(normal, normal).sqrt();
        let away = sub(self.centre, a);
        let reach = self.size + absolute(away) + absolute(first).max(absolute(second));
        let gap = (margin + SPARE + RELATIVE * reach) * length;
        let half = self.edges.iter().fold(0., |sum, &e| sum + dot(normal, e).abs());
        let (from, along) = (dot(normal, away), dot(normal, self.step));
        // Comparisons with a NaN are false: the queries look at the triangle.
        let apart = from.min(from + along) - half > gap || from.max(from + along) + half < -gap;
        apart && length > 1e-6 && triangle.iter().flatten().all(|v| v.abs() <= DOMAIN)
    }
}

/// `GRID_GAP_AUDIT=1` asks the queries all the same and panics where one finds
/// something.
pub(crate) fn audit() -> bool {
    static AUDIT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *AUDIT.get_or_init(|| std::env::var("GRID_GAP_AUDIT").is_ok_and(|v| v == "1"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{continuous, convex_distance};

    /// Flat boxes at random poses and steps against random triangles: where
    /// the box stays clear, neither the distance query nor the ray cast finds
    /// anything; and most boxes above a road are found clear.
    #[test]
    fn a_clear_triangle_has_no_contact() {
        let half = [0.9, 0.3, 2.2];
        let points: Vec<[f32; 4]> = (0..8)
            .map(|i| {
                let side = |k: usize| if i >> k & 1 == 0 { -half[k] } else { half[k] };
                [side(0), side(1) + 0.5, side(2), 1.]
            })
            .collect();
        let faces = [
            [0, 2, 3], [0, 3, 1], [4, 5, 7], [4, 7, 6], [0, 1, 5], [0, 5, 4],
            [2, 6, 7], [2, 7, 3], [0, 4, 6], [0, 6, 2], [1, 3, 7], [1, 7, 5],
        ];
        let mesh = crate::collision_mesh::build(&points, &faces, 0).unwrap();
        // Any unit directions do for the samples of a deep overlap.
        let directions = std::array::from_fn(|i| {
            let d = [(i % 5) as f32 - 2., (i % 7) as f32 - 3., (i % 11) as f32 - 4.5];
            let inverse = 1. / dot(d, d).sqrt();
            [d[0] * inverse, d[1] * inverse, d[2] * inverse, 0.]
        });
        let query = convex_distance::ContactSettings { margin: 0.02, directions };
        let mut seed = 7u32;
        let mut random = |size: f32| {
            seed = seed.wrapping_mul(0x41c6_4e6d).wrapping_add(0x3039);
            ((seed >> 8) as f32 / 8_388_608. - 1.) * size
        };
        let (mut clear, mut road, mut met) = (0, 0, 0);
        for round in 0..60_000 {
            // Every second triangle is a road under the box.
            let flat = round % 2 == 0;
            let tilt = if flat { 0.03 } else { 1. };
            let axes = crate::pose::predict(
                [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.]],
                crate::dynamics::BodyState {
                    linear: [0.; 4],
                    angular: [random(tilt) * 10., random(1.) * 10., random(tilt) * 10., 0.],
                    position: [0., 0., 0., 1.],
                },
                0.1,
            )
            .unwrap();
            let mut start = axes;
            let corner: [f32; 3] = if flat { [random(900.), 0., random(900.)] } else { [random(3.), random(3.), random(3.)] };
            start[3] = [corner[0] + random(3.), corner[1] + random(0.3), corner[2] + random(3.), 1.];
            let mut end = start;
            for (j, size) in [1.2, if flat { 0.02 } else { 1. }, 1.2].into_iter().enumerate() {
                end[3][j] += random(size);
            }
            let wide = if flat { 30. } else { 4. };
            let triangle: [P; 3] = std::array::from_fn(|_| {
                [corner[0] + random(wide), corner[1] + random(if flat { 0.02 } else { wide }), corner[2] + random(wide)]
            });
            let found = Moving::new(&mesh, &start, &end).unwrap().clear(triangle, 0.04);
            road += usize::from(flat && found);
            let corners = triangle.map(|p| [p[0], p[1], p[2], 1.]);
            let mut rotation = start;
            rotation[3] = [0., 0., 0., 1.];
            let touch = convex_distance::Context::new().contact_triangle(&mesh, start, corners, 0.02, [1., 0., 0., 0.], &query);
            let hit = continuous::ray_cast(continuous::triangle_support(corners), (&mesh).into(), rotation, start[3], end[3]);
            let something = touch.unwrap().witnesses.is_some() || hit.unwrap().is_some_and(|h| h.0 > 0.);
            clear += usize::from(found);
            met += usize::from(something);
            assert!(!(found && something), "round {round}: {triangle:?} {start:?} {end:?}");
        }
        println!("clear {clear}, road {road}, met {met}");
        assert!(clear > 20_000 && road > 10_000 && met > 5_000, "clear {clear}, road {road}, met {met}");
    }
}
