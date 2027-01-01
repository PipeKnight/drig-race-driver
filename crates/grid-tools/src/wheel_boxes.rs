//! The rounded boxes round the wheels of an open-wheel car (0xA01960, car
//! +0xDB8..+0xDC4): which cars have them, their size and where they stand in
//! the body. docs/CAR_COLLISION.md, "Open-wheel cars: boxes round the wheels".

use crate::{body_geometry::BodyGeometry, track::Track};
use grid_formats::binxml::Document;
use grid_world::{
    Error, box_contacts, contact_groups, contact_manifold::Contact, convex_distance::ContactSettings,
};

/// Added to the tyre's width (0xCF7F14); the box reaches this far inwards.
const INWARDS: f32 = 0.45;
/// Kept off the margin (0xCB0934).
const SHELL: f32 = 0.02;
/// Cars whose centres are farther apart than this cannot touch (m; authored:
/// no car reaches 4 m from its centre).
const APART: f32 = 8.;
/// The suspension context in the vehicle's words.
const CONTEXT: usize = 0x3d0;

/// One wheel's box in the body's axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelBox {
    pub centre: [f32; 3],
    /// Half extents without the margin.
    pub half: [f32; 3],
    pub margin: f32,
}

/// Whether the car's `.ned` file asks for boxes round its wheels.
pub fn required(document: &Document<'_>) -> bool {
    document
        .elements
        .iter()
        .flat_map(|element| &element.attributes)
        .any(|(key, value)| *key == "m_cs_wheels_require_boxes" && value.trim() != "0")
}

impl WheelBox {
    /// The size for a tyre of `width` and `radius`: half the radius high, as
    /// long as the wheel.
    fn sized(width: f32, radius: f32) -> Self {
        let across = (width + INWARDS) * 0.5;
        let up = radius * 0.5;
        let margin = (across.min(up) - SHELL).max(0.);
        Self { centre: [0.; 3], half: [across - margin, (radius - margin) * 0.5, radius - margin], margin }
    }
}

/// The boxes of a car from its vehicle words, as 0xA00E10 places them in
/// every step: over the upper half of the wheel, along the suspension by its
/// travel (`before`: the travel of the step before, the larger one counts)
/// and with the damage's shift of the wheel (+0x1650). The outer side stays
/// at the tyre's outer face.
pub fn place(vehicle: &[u32], before: [f32; 4]) -> Result<[WheelBox; 4], Error> {
    let f = |at: usize| vehicle.get(at / 4).map(|&w| f32::from_bits(w)).filter(|v| v.is_finite());
    let mut out = [WheelBox { centre: [0.; 3], half: [0.; 3], margin: 0. }; 4];
    for (i, slot) in out.iter_mut().enumerate() {
        let wheel = 0x1990 + i * 0x150;
        let read = |at| f(at).ok_or(Error("invalid wheel box state"));
        let (width, radius) = (read(0x1540 + i * 4)?, read(wheel + 0xe0)?);
        if width <= 0. || radius <= SHELL {
            return Err(Error("invalid wheel box size"));
        }
        let travel = read(wheel + 0x40)?.max(before[i]);
        let mut shape = WheelBox::sized(width, radius);
        for (k, value) in shape.centre.iter_mut().enumerate() {
            let axis = read(CONTEXT + i * 0x170 + 0x50 + k * 4)?;
            *value = (radius * 0.5 + travel) * axis + read(0x1650 + i * 16 + k * 4)? + read(wheel + k * 4)?;
        }
        let inwards = INWARDS * 0.5;
        shape.centre[0] += if shape.centre[0] <= 0. { inwards } else { -inwards };
        *slot = shape;
    }
    Ok(out)
}

/// The travel of the four wheels, to hand to the next step's [`place`].
pub fn travel(vehicle: &[u32]) -> [f32; 4] {
    std::array::from_fn(|i| f32::from_bits(vehicle[(0x1990 + i * 0x150 + 0x40) / 4]))
}

/// The wheel boxes of one car, kept from step to step. They are shapes of the
/// car's body like its own: same token, same damage and sounds.
#[derive(Clone)]
pub struct Boxes {
    places: [WheelBox; 4],
    parts: Vec<BodyGeometry>,
    travel: [f32; 4],
}

/// One car of a pair.
#[derive(Clone, Copy)]
pub struct Side<'a> {
    pub geometry: &'a BodyGeometry,
    pub boxes: Option<&'a Boxes>,
    pub body: &'a contact_groups::Body,
    pub index: usize,
    pub token: u32,
}

/// The material of the wheel boxes in the contact manager's list, after the
/// body's own (`CARW`, friction 0.1, against `CAR_` with 0.4).
pub const MATERIAL: u32 = 1;

impl Boxes {
    /// `directions`: the sampling table of the car's body geometry.
    pub fn new(vehicle: &[u32], directions: [[f32; 4]; 44]) -> Result<Self, Error> {
        let places = place(vehicle, [f32::MIN; 4])?;
        let parts = places.iter().map(|b| b.part(directions)).collect::<Result<_, _>>()?;
        Ok(Self { places, parts, travel: travel(vehicle) })
    }

    /// Follows the wheels, once in every step.
    pub fn step(&mut self, vehicle: &[u32]) -> Result<(), Error> {
        let next = place(vehicle, self.travel)?;
        for ((part, old), new) in self.parts.iter_mut().zip(&self.places).zip(&next) {
            if old.half == new.half {
                part.set_centre(new.centre);
            } else {
                *part = new.part(part.query().directions)?;
            }
        }
        (self.places, self.travel) = (next, travel(vehicle));
        Ok(())
    }

    /// The car was put somewhere else: the travel before no longer counts.
    pub fn forget(&mut self) {
        self.travel = [f32::MIN; 4];
    }

    /// The four boxes as shapes of the body.
    pub fn parts(&self) -> &[BodyGeometry] {
        &self.parts
    }

    /// How far the boxes reach to the car's side.
    #[cfg(test)]
    pub(crate) fn reach(&self) -> f32 {
        self.places.iter().map(|p| p.centre[0].abs() + p.half[0] + p.margin).fold(0., f32::max)
    }

    fn shape(&self, wheel: usize, body: &contact_groups::Body) -> Result<box_contacts::BoxShape, Error> {
        let WheelBox { half, margin, .. } = self.places[wheel];
        Ok(box_contacts::BoxShape { matrix: self.parts[wheel].pose(body)?, half, margin })
    }

    /// The contacts of a car's wheel boxes with the route's props, each with
    /// its prop. Neither the road nor the boundary sheet meets them.
    pub fn with_props(
        &self, track: &Track, body: &contact_groups::Body, index: usize, token: u32, room: usize,
    ) -> Result<Vec<(contact_groups::Contact, usize)>, Error> {
        let mut out = Vec::new();
        for part in &self.parts {
            let hits = track.prop_contacts(
                part.mesh(), part.pose(body)?, part.query(),
                grid_world::MAX_CONTACTS_PER_COLLISION, room - out.len(),
            )?;
            for hit in hits {
                let prop = hit.prop.ok_or(Error("prop contact without its prop"))?;
                out.push((record(&hit.contact, [index, usize::MAX], [token, hit.shape + 1], hit.limit, [MATERIAL, 0]), prop));
            }
        }
        Ok(out)
    }
}

impl WheelBox {
    fn part(&self, directions: [[f32; 4]; 44]) -> Result<BodyGeometry, Error> {
        let mut part = BodyGeometry::block(self.half, ContactSettings { margin: self.margin, directions })?;
        part.set_centre(self.centre);
        Ok(part)
    }
}

/// `hull`, a car's [`BodyGeometry::reach`], widened by everything [`pair`]
/// looks at: the boxes round its wheels and the box round its whole body.
/// None where a pose is no good, as there.
pub fn reach(
    hull: [[f32; 3]; 2], geometry: &BodyGeometry, boxes: Option<&Boxes>, body: &contact_groups::Body,
) -> Option<[[f32; 3]; 2]> {
    let around = geometry.car_box(body).ok()?;
    let margin = geometry.query().margin;
    let half = |j: usize| (0..3).map(|k| (around.half[k] * around.axes[k][j]).abs()).sum::<f32>() + margin;
    let whole = [-1., 1.].map(|side: f32| std::array::from_fn(|j| around.centre[j] + side * half(j)));
    let mut out = hull;
    let wheels = boxes.map_or(&[][..], Boxes::parts).iter().map(|part| part.reach(body));
    for other in wheels.chain([Some(whole)]) {
        let other: [[f32; 3]; 2] = other?;
        for j in 0..3 {
            out[0][j] = out[0][j].min(other[0][j]);
            out[1][j] = out[1][j].max(other[1][j]);
        }
    }
    out.iter().flatten().all(|v| v.is_finite()).then_some(out)
}

/// The contacts two cars make through their wheel boxes: the boxes of either
/// car with the box round the other one's body (car +0xDC8), and the boxes
/// with each other. A wheel box does not meet the body's own shape (layers
/// 0x16 and 0x17 against 0x14).
pub fn pair(a: Side, b: Side, room: usize) -> Result<Vec<contact_groups::Contact>, Error> {
    let mut out = Vec::new();
    // Cars far apart need no boxes placed.
    let place = |body: &contact_groups::Body, k: usize| f32::from_bits(body[0x200 / 4 + k]);
    let square: f32 = (0..3).map(|k| (place(a.body, k) - place(b.body, k)).powi(2)).sum();
    if square > APART * APART {
        return Ok(out);
    }
    for (own, other) in [(a, b), (b, a)] {
        let Some(boxes) = own.boxes else {
            continue;
        };
        let around = other.geometry.car_box(other.body)?;
        let around = box_contacts::BoxShape {
            matrix: [around.axes[0], around.axes[1], around.axes[2], around.centre],
            half: [around.half[0], around.half[1], around.half[2]],
            margin: other.geometry.query().margin,
        };
        let mut shapes = vec![(bounds(&around), around, 0)];
        // The boxes with each other once, from the first car's side.
        if own.index == a.index && let Some(theirs) = other.boxes {
            for wheel in 0..4 {
                let shape = theirs.shape(wheel, other.body)?;
                shapes.push((bounds(&shape), shape, MATERIAL));
            }
        }
        for part in &boxes.parts {
            let placed = part.placed(own.body)?;
            for (bounds, shape, material) in &shapes {
                let capacity = (room - out.len()).min(grid_world::MAX_CONTACTS_PER_COLLISION);
                for hit in part.car_contacts_box_within(&placed, shape, bounds, capacity, &mut [0.; 4])? {
                    out.push(record(&hit, [own.index, other.index], [own.token, other.token], f32::MAX, [MATERIAL, *material]));
                }
            }
        }
    }
    Ok(out)
}

/// World bounds of a box with its margin.
fn bounds(shape: &box_contacts::BoxShape) -> [[f32; 4]; 2] {
    let m = &shape.matrix;
    let reach = |k: usize| (0..3).map(|i| (shape.half[i] * m[i][k]).abs()).sum::<f32>() + shape.margin;
    let side = |sign: f32| std::array::from_fn(|k| if k == 3 { 1. } else { m[3][k] + sign * reach(k) });
    [side(-1.), side(1.)]
}

/// A contact record; `bodies[1]` is `usize::MAX` for the standing world.
fn record(hit: &Contact, bodies: [usize; 2], tokens: [u32; 2], limit: f32, materials: [u32; 2]) -> contact_groups::Contact {
    let mut c = [0; 32];
    c[1] = bodies[0] as u32 + 1;
    c[2] = if bodies[1] == usize::MAX { 0 } else { bodies[1] as u32 + 1 };
    c[0xc / 4] = 0x01000000;
    c[0x1c / 4] = u32::MAX;
    c[0x20 / 4] = u32::MAX;
    c[0x24 / 4] = 1;
    [c[0x28 / 4], c[0x2c / 4]] = tokens;
    [c[0x30 / 4], c[0x34 / 4]] = materials;
    c[0x38 / 4] = hit.penetration.to_bits();
    c[0x3c / 4] = limit.to_bits();
    c[0x50 / 4..0x60 / 4].copy_from_slice(&hit.point.map(f32::to_bits));
    c[0x60 / 4..0x70 / 4].copy_from_slice(&hit.normal.map(f32::to_bits));
    c[0x70 / 4] = (u32::from(hit.flipped) << 8) | (1 << 24);
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn car(shift: f32, travel: f32) -> Vec<u32> {
        let mut words = vec![0; 0x3000 / 4];
        let mut set = |at: usize, value: f32| words[at / 4] = value.to_bits();
        for i in 0..4 {
            let wheel = 0x1990 + i * 0x150;
            set(wheel, if i % 2 == 0 { 0.7 } else { -0.7 });
            set(wheel + 8, if i < 2 { -1.3 } else { 1.3 });
            set(wheel + 0x40, travel);
            set(wheel + 0xe0, 0.3);
            set(0x1540 + i * 4, 0.25);
            set(CONTEXT + i * 0x170 + 0x54, 1.);
            set(0x1650 + i * 16, shift);
        }
        words
    }

    #[test]
    fn a_box_covers_the_upper_half_of_its_wheel_and_reaches_inwards() {
        let boxes = place(&car(0., 0.05), [0.; 4]).unwrap();
        for (i, b) in boxes.iter().enumerate() {
            let side = if i % 2 == 0 { 1. } else { -1. };
            let reach = b.half.map(|h| h + b.margin);
            let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-5, "{a} {b}");
            // Across: from the tyre's outer face to 0.45 m behind its inner one.
            near(b.centre[0] * side + reach[0], 0.7 + 0.125);
            near(b.centre[0] * side - reach[0], 0.7 - 0.125 - 0.45);
            // Up: round the middle of the upper half, which the travel lifts.
            near(b.centre[1], 0.05 + 0.15);
            near(reach[1], (0.3 + b.margin) * 0.5);
            near(reach[2], 0.3);
            near(b.margin, 0.15 - SHELL);
        }
    }

    #[test]
    fn a_box_mesh_faces_outwards_and_stands_round_its_centre() {
        let settings = ContactSettings { margin: 0.1, directions: [[1., 0., 0., 0.]; 44] };
        let part = BodyGeometry::block([0.35, 0.09, 0.17], settings).unwrap();
        let mesh = part.mesh();
        assert_eq!(mesh.point_count(), 8);
        let points: Vec<_> = (0..8).filter_map(|i| mesh.point(i)).collect();
        for (k, half) in [0.35, 0.09, 0.17].into_iter().enumerate() {
            let sum: f32 = points.iter().map(|p| p[k]).sum();
            assert!(sum.abs() < 1e-6 && points.iter().all(|p| (p[k].abs() - half).abs() < 1e-6), "{points:?}");
        }
    }

    #[test]
    fn a_box_goes_by_the_larger_travel_and_the_wheels_shift() {
        let boxes = place(&car(0.1, 0.02), [0.06, 0., 0., 0.]).unwrap();
        assert!((boxes[0].centre[1] - 0.21).abs() < 1e-6, "{:?}", boxes[0]);
        assert!((boxes[2].centre[1] - 0.17).abs() < 1e-6, "{:?}", boxes[2]);
        let straight = place(&car(0., 0.02), [0.; 4]).unwrap();
        assert!((boxes[1].centre[0] - straight[1].centre[0] - 0.1).abs() < 1e-6);
        assert_eq!(travel(&car(0., 0.02)), [0.02; 4]);
        assert!(place(&[0; 16], [0.; 4]).is_err());
    }
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn two_shipped_cars_ask_for_boxes() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let mut with = Vec::new();
        for entry in std::fs::read_dir(root.join("cars")).unwrap() {
            let folder = entry.unwrap().path();
            let stem = folder.file_name().unwrap().to_string_lossy().into_owned();
            let Ok(ned) = grid_formats::game_fs::read(folder.join(format!("{stem}.ned"))) else {
                continue;
            };
            if required(&grid_formats::binxml::read(&ned).unwrap()) {
                with.push(stem);
            }
        }
        with.sort();
        assert_eq!(with, ["df3", "fmj"]);
    }
}
