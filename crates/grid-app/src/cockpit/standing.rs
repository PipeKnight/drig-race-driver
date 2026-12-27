//! Loose pieces of the exterior shell that stand in the driver's view.
//!
//! The port adds the exterior shell to the cockpit so that wide and turned
//! views have no holes (docs/COCKPIT.md "Earlier visibility and shadow
//! experiments"); the original never draws it there. Some shells also hold
//! small separate pieces, such as a wing mirror housing or the wipers, for
//! which the interior file has its own copy at its own place. The cockpit
//! then showed both. Such pieces close no hole, so they get a joint of their
//! own, which the cockpit's list does not name; every other view draws them
//! as before.
use crate::scene_load::Part;
use bevy::{
    mesh::{Indices, VertexAttributeValues},
    prelude::*,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Added to the joint of the split pieces.
const SUFFIX: &str = ".standing";
/// The largest diagonal of a loose piece, metres (AUTHORED): above every
/// mirror housing and wiper arm of the 44 cars, below the panels that span a
/// side or the whole width of a car.
const LARGEST: f32 = 1.;

/// The authored head-cam's picture (16:9), in the car's frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Picture {
    eye: Vec3,
    /// Sine and cosine of the tilt.
    tilt: Vec2,
    half: Vec2,
}

impl Picture {
    pub(crate) fn new(eye: Vec3, tilt_degrees: f32, fov_degrees: f32) -> Self {
        let (sin, cos) = tilt_degrees.to_radians().sin_cos();
        let half = (fov_degrees.to_radians() * 0.5).tan();
        Self { eye, tilt: Vec2::new(sin, cos), half: Vec2::new(half * 16. / 9., half) }
    }

    pub(crate) fn of(views: &crate::camera::Views) -> Option<Self> {
        views.0.iter().find_map(|v| match &v.rig {
            crate::camera::Rig::Head(h) if v.ident == "head-cam" => {
                Some(Self::new(h.position + Vec3::Y * h.body_length, h.tilt, h.fov))
            }
            _ => None,
        })
    }

    /// Whether the point lies inside the picture (+Z ahead, +X left).
    fn holds(&self, point: Vec3) -> bool {
        let v = point - self.eye;
        let depth = v.y * self.tilt.x + v.z * self.tilt.y;
        let up = v.y * self.tilt.y - v.z * self.tilt.x;
        depth > 0.05 && v.x.abs() < depth * self.half.x && up.abs() < depth * self.half.y
    }
}

/// Splits the standing pieces off the shell's draws. Returns the number of
/// pieces and of their triangles.
pub(super) fn split(parts: &mut Vec<Part>, shell: &BTreeSet<String>, anchor: Mat4, picture: &Picture) -> (usize, usize) {
    let (mut added, mut total) = (Vec::new(), (0, 0));
    for part in parts.iter_mut() {
        // A lamp's draw is known to the lamp tables by its joint.
        let shell = part.joint.split_once('_').is_some_and(|(_, joint)| shell.contains(joint));
        if !shell || !part.material.starts_with("car0/") || part.material.contains("Light") || part.wheel.is_some() {
            continue;
        }
        let Some(&matrix) = part.matrices.first() else { continue };
        let Some((standing, rest, pieces)) = divide(&part.mesh, anchor.inverse() * matrix, picture) else { continue };
        total.0 += pieces;
        total.1 += standing.len() / 3;
        let mut mesh = part.mesh.clone();
        mesh.insert_indices(Indices::U32(standing));
        // A draw that has nothing else moves over whole.
        if rest.is_empty() {
            part.joint.push_str(SUFFIX);
            continue;
        }
        part.mesh.insert_indices(Indices::U32(rest));
        added.push(Part {
            name: format!("{}{SUFFIX}", part.name),
            joint: format!("{}{SUFFIX}", part.joint),
            material: part.material.clone(),
            mesh,
            matrices: part.matrices.clone(),
            wheel: None,
        });
    }
    parts.extend(added);
    total
}

/// The indices of the standing pieces, those of the rest, and the number of
/// pieces; `None` without one.
fn divide(mesh: &Mesh, to_car: Mat4, picture: &Picture) -> Option<(Vec<u32>, Vec<u32>, usize)> {
    let Some(VertexAttributeValues::Float32x3(positions)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
        return None;
    };
    let indices: Vec<u32> = mesh.indices()?.iter().map(|i| i as u32).collect();
    let points: Vec<Vec3> = positions.iter().map(|&p| to_car.transform_point3(Vec3::from(p))).collect();
    // Vertices at one place (within 0.1 mm) are one: seams split them.
    let mut places = HashMap::new();
    let place: Vec<usize> = points
        .iter()
        .map(|p| {
            let next = places.len();
            *places.entry((*p * 1e4).round().as_ivec3()).or_insert(next)
        })
        .collect();
    let mut parent: Vec<usize> = (0..places.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for t in indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| root(&mut parent, place[i as usize]));
        parent[a] = b;
        let b = root(&mut parent, b);
        parent[b] = root(&mut parent, c);
    }
    // Each piece's bounds, and whether the picture shows any of it.
    let mut pieces: BTreeMap<usize, (Vec3, Vec3, bool)> = BTreeMap::new();
    for &i in &indices {
        let p = points[i as usize];
        let piece = pieces.entry(root(&mut parent, place[i as usize])).or_insert((p, p, false));
        *piece = (piece.0.min(p), piece.1.max(p), piece.2 || picture.holds(p));
    }
    pieces.retain(|_, (min, max, seen)| *seen && min.distance(*max) < LARGEST);
    if pieces.is_empty() {
        return None;
    }
    let (standing, rest): (Vec<&[u32; 3]>, Vec<&[u32; 3]>) =
        indices.as_chunks::<3>().0.iter().partition(|t| pieces.contains_key(&root(&mut parent, place[t[0] as usize])));
    let flat = |t: Vec<&[u32; 3]>| t.into_iter().flatten().copied().collect();
    Some((flat(standing), flat(rest), pieces.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology};

    fn part(joint: &str, material: &str, triangles: &[[Vec3; 3]]) -> Part {
        let points: Vec<_> = triangles.iter().flatten().map(|p| p.to_array()).collect();
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        mesh.insert_indices(Indices::U32((0..points.len() as u32).collect()));
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, points);
        let (name, joint, material) = ("shell".into(), joint.into(), material.into());
        Part { name, joint, material, mesh, matrices: vec![Mat4::from_translation(Vec3::X * 9.)], wheel: None }
    }

    /// Only a small piece in the authored picture leaves the shell.
    #[test]
    fn a_loose_piece_in_the_picture_leaves_the_shell() {
        let picture = Picture::new(Vec3::new(0.4, 1., -0.3), -10., 48.);
        assert!(picture.holds(Vec3::new(0.4, 0.9, 0.7)) && !picture.holds(Vec3::new(0.4, 1., -1.)));
        let at = |x: f32, y: f32, z: f32, size: f32| {
            let p = Vec3::new(x, y, z);
            [p, p + Vec3::X * size, p + Vec3::Y * size]
        };
        let arm = at(0.3, 0.8, 0.7, 0.1);
        // The second triangle of the arm shares two places with the first.
        let second = [arm[1], arm[2], arm[1] + Vec3::Y * 0.1];
        let (behind, roof) = (at(0.3, 0.8, -1.5, 0.1), at(-0.7, 0.9, 0.7, 1.4));
        let shell = BTreeSet::from(["main_body".to_owned()]);
        let mut parts = vec![
            part("x0_main_body", "car0/Matt", &[arm, behind, second, roof]),
            part("x0_main_body", "car0/Head Lights Pod", &[arm]),
            part("x0_bonnet", "car0/Matt", &[arm]),
            part("x0_main_body", "car1/Matt", &[arm]),
            part("x1_main_body", "car0/Cabin", &[arm]),
        ];
        let anchor = Mat4::from_translation(Vec3::X * 9.);
        assert_eq!(split(&mut parts, &shell, anchor, &picture), (2, 3));
        let list = |p: &Part| p.mesh.indices().unwrap().iter().collect::<Vec<_>>();
        assert_eq!(list(&parts[0]), [3, 4, 5, 9, 10, 11]);
        assert_eq!(parts[4].joint, "x1_main_body.standing");
        assert_eq!((parts.len(), parts[5].joint.as_str()), (6, "x0_main_body.standing"));
        assert_eq!(list(&parts[5]), [0, 1, 2, 6, 7, 8]);
        // The cockpit's list names the shell, not the pieces.
        let active = ["main_body".to_owned()];
        let shows = |view: crate::camera::OwnCar, p: &Part| {
            view.shows(false, crate::damage_parts::Joint::new(&p.joint).name(), &active)
        };
        use crate::camera::OwnCar::{Interior, Whole};
        assert!(shows(Interior, &parts[0]) && !shows(Interior, &parts[5]) && shows(Whole, &parts[5]));
    }
}
