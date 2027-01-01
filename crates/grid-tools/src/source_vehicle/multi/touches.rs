//! Each car's solved contacts as its effects need them (0x9EF360 → 0x65CA30;
//! `crate::contact_effects`). Presentation only: it reads the last tick.
use super::{MultiRuntime, Runtime};
use crate::{contact_effects::Surface, dynamic_props::PropWorld, prop_audio::part_material, track::Track};
use grid_world::contact_groups::{Body, Contact};

/// What a car's contact met.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Other {
    Car,
    /// Its route prop box where the tick recorded it.
    Prop(Option<usize>),
    /// A piece of a broken prop ([`PropWorld::pieces`]).
    Piece(usize),
    /// A part a car lost or drags ([`PropWorld::wheels`]).
    Part(usize),
    Road,
    Boundary,
}

/// One solved contact of a car with one other object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub car: usize,
    pub point: [f32; 3],
    /// Towards the car.
    pub normal: [f32; 3],
    /// The car's and the other's velocity at the point.
    pub velocities: [[f32; 3]; 2],
    /// Each side's impulse of the tick over its mass (m/s); the car's own
    /// value twice when the other has no body.
    pub strengths: [f32; 2],
    other: Other,
}

fn f(words: &[u32], offset: usize) -> f32 {
    f32::from_bits(words[offset / 4])
}
fn three(words: &[u32], offset: usize) -> [f32; 3] {
    std::array::from_fn(|k| f(words, offset + 4 * k))
}

/// A697C0: a body's velocity at a world point.
fn velocity_at(body: &Body, point: [f32; 3]) -> [f32; 3] {
    let (linear, turning, centre) = (three(body, 0x220), three(body, 0x210), three(body, 0x1c0));
    let lever: [f32; 3] = std::array::from_fn(|k| point[k] - centre[k]);
    std::array::from_fn(|k| {
        let (i, j) = ((k + 1) % 3, (k + 2) % 3);
        linear[k] + turning[i] * lever[j] - turning[j] * lever[i]
    })
}

/// The last tick's solved contacts. Body k is car k below `cars.len()`.
struct World<'a> {
    contacts: &'a [Contact],
    bodies: &'a [Body],
    /// The world shape of each car's body.
    cars: Vec<u32>,
    track: &'a Track,
    props: Option<&'a PropWorld>,
    /// The prop box of a contact slot.
    slots: &'a [(usize, usize)],
}

impl World<'_> {
    /// The body of a shape that is a car's or a loose thing's.
    fn owner(&self, token: u32) -> Option<(usize, Other)> {
        if let Some(car) = self.cars.iter().position(|&t| t == token) {
            return Some((car, Other::Car));
        }
        let props = self.props?;
        if let Some(k) = props.pieces.iter().position(|p| p.token == token) {
            return Some((props.pieces[k].body, Other::Piece(k)));
        }
        let k = props.wheels.iter().position(|p| p.token == token)?;
        Some((props.wheels[k].body, Other::Part(k)))
    }

    /// The contacts within `near`, the first car's first.
    fn touches(&self, near: impl Fn([f32; 3]) -> bool) -> Vec<Touch> {
        let sides = |c: &Contact| [c[0x28 / 4], c[0x2c / 4]];
        let solved = |c: &Contact| f(c, 0x3c).is_finite() && f(c, 0x3c) != f32::MAX;
        if !self.contacts.iter().any(|c| solved(c) && sides(c).iter().any(|t| self.cars.contains(t))) {
            return Vec::new();
        }
        let owners: Vec<_> = (self.contacts.iter())
            .map(|c| {
                let car = solved(c) && sides(c).iter().any(|t| self.cars.contains(t));
                if car { sides(c).map(|t| self.owner(t)) } else { [None; 2] }
            })
            .collect();
        // A69930 reads the accumulator +0x240, to which B0FC00 adds every
        // solved contact's +0x3C times its normal. As in `collision_audio`, a
        // car's is summed here from the contacts of its body.
        let mut impulses = vec![[0f32; 3]; self.cars.len()];
        for (c, owners) in self.contacts.iter().zip(&owners) {
            for (owner, sign) in owners.iter().zip([1., -1.]) {
                if let Some((car, Other::Car)) = *owner
                    && let Some(sum) = impulses.get_mut(car)
                {
                    (0..3).for_each(|k| sum[k] += sign * f(c, 0x3c) * f(c, 0x60 + 4 * k));
                }
            }
        }
        let strength = |body: usize| {
            let words = &self.bodies[body];
            let sum = impulses.get(body).copied().unwrap_or_else(|| three(words, 0x240));
            let mass = f(words, 0x3f0);
            let x = sum.iter().map(|v| v * v).sum::<f32>().sqrt() / mass;
            if x.is_finite() { x } else { 0. }
        };
        let mut out = Vec::new();
        for (slot, (c, owners)) in self.contacts.iter().zip(&owners).enumerate() {
            for (side, sign) in [(0, 1.), (1, -1.)] {
                let Some((car, Other::Car)) = owners[side] else { continue };
                let point = three(c, 0x50);
                if car >= self.bodies.len() || !near(point) {
                    continue;
                }
                let token = sides(c)[1 - side];
                let met = owners[1 - side].filter(|&(body, _)| body < self.bodies.len());
                let other = match met {
                    Some((_, other)) => other,
                    None if self.track.is_chunk_token(token) => Other::Road,
                    None if self.track.is_props_token(token) => {
                        Other::Prop(self.slots.iter().find(|s| s.0 == slot).map(|s| s.1))
                    }
                    None => Other::Boundary,
                };
                let own = strength(car);
                out.push(Touch {
                    car,
                    point,
                    normal: three(c, 0x60).map(|n| sign * n),
                    velocities: [
                        velocity_at(&self.bodies[car], point),
                        met.map_or([0.; 3], |(body, _)| velocity_at(&self.bodies[body], point)),
                    ],
                    strengths: [own, met.map_or(own, |(body, _)| strength(body))],
                    other,
                });
            }
        }
        out.sort_by_key(|t| t.car);
        out
    }

    /// The physical material of what the car met. The road's is looked up
    /// again under the point: a solved contact keeps no triangle.
    fn surface(&self, touch: &Touch) -> Option<Surface> {
        let boxes = self.track.props().map(|p| &p.boxes);
        let code = match touch.other {
            Other::Car => *b"CAR_",
            Other::Prop(Some(k)) => boxes?.get(k)?.material,
            Other::Prop(None) => self.track.props()?.box_at(touch.point)?.material,
            // [I]: a piece has the material of the whole prop.
            Other::Piece(k) => {
                let props = self.props?;
                let entity = props.catalog.breakables.get(props.pieces.get(k)?.breakable)?;
                boxes?.get(*entity.intact.first()?)?.material
            }
            Other::Part(k) => {
                let part = self.props?.wheels.get(k)?;
                return part_material(part.panel, part.caliper).map(Surface::Named);
            }
            Other::Road => self.track.code_at(touch.point, touch.normal)?,
            Other::Boundary => self.track.boundary_code_at(touch.point)?,
        };
        Some(Surface::Code(code))
    }
}

impl MultiRuntime {
    fn contact_world(&self) -> Option<World<'_>> {
        let contacts = &self.world.groups.contacts;
        Some(World {
            contacts: &contacts[..self.last_active.min(contacts.len())],
            bodies: &self.world.groups.bodies,
            cars: (0..self.cars.len()).map(|i| self.token(i)).collect(),
            track: &self.cars.first()?.track,
            props: self.props.as_ref(),
            slots: &self.prop_slots,
        })
    }

    /// The solved contacts of every car's body in the last tick whose points
    /// are `near`, the player's first; also those of [`Self::show_touch`].
    pub fn touches(&self, near: impl Fn([f32; 3]) -> bool) -> Vec<Touch> {
        let mut touches = self.contact_world().map_or_else(Vec::new, |w| w.touches(&near));
        let bodies = &self.world.groups.bodies;
        for car in (0..self.cars.len()).filter(|_| !self.shown.is_empty()) {
            touches.extend(self.shown_of(car).filter(|(impact, _)| near(impact.point)).map(|(impact, other)| {
                let sides = [car, other];
                Touch {
                    car,
                    point: impact.point,
                    normal: impact.normal,
                    velocities: sides.map(|b| velocity_at(&bodies[b], impact.point)),
                    strengths: sides.map(|b| impact.impact / f(&bodies[b], 0x3f0)),
                    other: Other::Car,
                }
            }));
        }
        touches.sort_by_key(|t| t.car);
        touches
    }

    /// What `touch` of the last tick met.
    pub fn touched_surface(&self, touch: &Touch) -> Option<Surface> {
        self.contact_world()?.surface(touch)
    }
}

impl Runtime {
    fn contact_world(&self) -> World<'_> {
        let contacts = &self.state.world.groups.contacts;
        World {
            contacts: &contacts[..self.last_active_contacts.min(contacts.len())],
            bodies: &self.state.world.groups.bodies,
            cars: vec![1],
            track: &self.track,
            props: self.props.as_ref(),
            slots: &[],
        }
    }

    /// [`MultiRuntime::touches`] of a car that drives alone.
    pub fn touches(&self, near: impl Fn([f32; 3]) -> bool) -> Vec<Touch> {
        self.contact_world().touches(near)
    }

    /// [`MultiRuntime::touched_surface`] of a car that drives alone.
    pub fn touched_surface(&self, touch: &Touch) -> Option<Surface> {
        self.contact_world().surface(touch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contact(bodies: [u32; 2], shapes: [u32; 2], impact: f32, normal: [f32; 3]) -> Contact {
        let mut c: Contact = [0; 32];
        (c[1], c[2]) = (bodies[0], bodies[1]);
        (c[0x28 / 4], c[0x2c / 4]) = (shapes[0], shapes[1]);
        c[0x3c / 4] = impact.to_bits();
        c[0x50 / 4] = 2f32.to_bits();
        (0..3).for_each(|k| c[0x60 / 4 + k] = normal[k].to_bits());
        c
    }

    fn body(mass: f32, velocity: [f32; 3], turning: [f32; 3]) -> Body {
        let mut b: Body = [0; std::mem::size_of::<Body>() / 4];
        b[0x3f0 / 4] = mass.to_bits();
        for k in 0..3 {
            b[0x220 / 4 + k] = velocity[k].to_bits();
            b[0x210 / 4 + k] = turning[k].to_bits();
        }
        b
    }

    #[test]
    fn both_cars_of_a_contact_report_it_with_their_own_side() {
        let track = Track::empty();
        let bodies = [body(1000., [10., 0., 0.], [0.; 3]), body(500., [0.; 3], [0., 1., 0.])];
        let contacts = [
            contact([1, 2], [1, 9], 3000., [1., 0., 0.]),
            contact([1, 2], [1, 9], 1000., [1., 0., 0.]),
            contact([1, 0], [1, 7], f32::MAX, [0., 1., 0.]),
        ];
        let world =
            World { contacts: &contacts, bodies: &bodies, cars: vec![1, 9], track: &track, props: None, slots: &[] };
        let touches = world.touches(|_| true);
        assert_eq!(touches.iter().map(|t| t.car).collect::<Vec<_>>(), [0, 0, 1, 1]);
        // The impulses of the tick add up for each body.
        assert_eq!((touches[0].strengths, touches[2].strengths), ([4., 8.], [8., 4.]));
        assert_eq!((touches[0].normal[0], touches[2].normal[0]), (1., -1.));
        // The second car turns: its side at x = 2 moves along -z.
        assert_eq!(touches[0].velocities, [[10., 0., 0.], [0., 0., -2.]]);
        assert_eq!(touches[2].velocities, [[0., 0., -2.], [10., 0., 0.]]);
        assert_eq!(world.surface(&touches[0]), Some(Surface::Code(*b"CAR_")));
        assert!(world.touches(|_| false).is_empty());
    }

    #[test]
    fn what_has_no_body_counts_with_the_cars_own_strength() {
        let track = Track::empty();
        let bodies = [body(1000., [0., 0., 20.], [0.; 3])];
        let contacts = [contact([1, 0], [1, 7], 500., [0., 1., 0.])];
        let world =
            World { contacts: &contacts, bodies: &bodies, cars: vec![1], track: &track, props: None, slots: &[] };
        let touches = world.touches(|_| true);
        assert_eq!(touches.len(), 1);
        assert_eq!((touches[0].strengths, touches[0].velocities[1]), ([0.5; 2], [0.; 3]));
    }

    /// Every boundary sheet and nearly every prop of three routes has a
    /// particle material, so no kind of wall is silently without effects.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn the_games_walls_and_props_have_particle_materials() {
        use crate::{contact_effects::Materials, entity_geometry::Props, route::Route};
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let materials = Materials::load(&root).unwrap();
        let (mut sheets, mut stack) = (0, vec![root.join("tracks")]);
        while let Some(dir) = stack.pop() {
            for entry in grid_formats::game_fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.file_name().is_some_and(|n| n.eq_ignore_ascii_case("boundarylines.cqtc")) {
                    let sheet = crate::cqtc_geometry::Geometry::read(&grid_formats::game_fs::read(&path).unwrap());
                    let sheet = sheet.unwrap();
                    sheets += 1;
                    let [a, b, c] = sheet.triangles[sheet.triangles.len() / 2].map(|i| sheet.positions[i as usize]);
                    let middle = std::array::from_fn(|k| (a[k] + b[k] + c[k]) / 3.);
                    let code = sheet.code_at(middle).unwrap();
                    assert!(materials.surface(Surface::Code(code)).is_some(), "{path:?} {:?}", sheet.material_keys);
                }
            }
        }
        assert!(sheets > 40, "{sheets}");
        for route in [crate::route::MILAN, "tracks/usa/detroit/route_0", "tracks/europe/donington/route_0"] {
            let props = Props::read_route(&root, &Route::new(route).unwrap()).unwrap();
            let mut count = std::collections::BTreeMap::new();
            for b in props.boxes.iter() {
                *count.entry(String::from_utf8_lossy(&b.material).into_owned()).or_insert(0) += 1;
            }
            println!("{route} {count:?}");
            assert!(props.boxes.iter().all(|b| materials.surface(Surface::Code(b.material)).is_some()), "{route}");
            let b = &props.boxes[0];
            let centre = std::array::from_fn(|k| 0.5 * (b.bounds[k] + b.bounds[k + 3]));
            assert_eq!(props.box_at(centre).unwrap().template, b.template);
        }
    }

    /// The player drives into the tyre wall of `a_car_driven_through_a_tyre_wall`:
    /// every contact, with its loose pieces too, reports its material.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn a_car_in_a_tyre_wall_reports_what_it_touches() {
        use crate::{route::Route, source_vehicle::Controls};
        let run = || {
            let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
            let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
            let events = crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS")).unwrap();
            let route = Route::new("tracks/europe/donington/route_0").unwrap();
            let slots = ["slot_00", "slot_01"];
            let directions = read("GRID_CONTACT_DIRECTIONS");
            let mut m = MultiRuntime::lacetti_on(&root, &route, &slots, &directions, Some(events)).unwrap();
            m.enable_dynamic_props(&root).unwrap();
            let at = m.props.as_ref().unwrap().catalog.breakables[167].placement;
            let z = [at[8], at[9], at[10]];
            m.place_at_rest(0, std::array::from_fn(|k| at[12 + k] + 80. * z[k]), z.map(|v| -v)).unwrap();
            let (mut seen, mut strongest) = (std::collections::BTreeMap::new(), 0f32);
            for _ in 0..600 {
                m.tick(&[Controls { throttle: 1., ..Controls::default() }, Controls::default()]).unwrap();
                let touches = m.touches(|_| true);
                assert_eq!(touches.iter().filter(|t| t.car == 0).count(), m.contact_impacts(0).len());
                for t in &touches {
                    *seen.entry(format!("{:?}", m.touched_surface(t))).or_insert(0) += 1;
                    assert!((t.normal.iter().map(|n| n * n).sum::<f32>() - 1.).abs() < 0.01);
                    strongest = strongest.max(t.strengths[0]);
                }
            }
            // A contact that another world solved is there for one tick, for both cars.
            let before = (m.touches(|_| true).len(), [0, 1].map(|i| m.contact_impacts(i).len()));
            m.show_touch(0, 1, [0.9, 0.2, 1.], [-0.5, 0., 0.]);
            let after = (m.touches(|_| true).len(), [0, 1].map(|i| m.contact_impacts(i).len()));
            assert_eq!(after, (before.0 + 2, before.1.map(|n| n + 1)));
            let mine = *m.touches(|_| true).iter().rfind(|t| t.car == 0).unwrap();
            assert!((mine.strengths[0] - 0.5).abs() < 1e-3 && mine.normal == [-1., 0., 0.], "{mine:?}");
            assert_eq!(m.touched_surface(&mine), Some(Surface::Code(*b"CAR_")));
            let place = m.cars[0].pose();
            assert!((0..3).map(|k| (mine.point[k] - place[12 + k]).powi(2)).sum::<f32>() < 4., "{mine:?}");
            m.tick(&[Controls::default(); 2]).unwrap();
            assert!(m.shown.is_empty());
            println!("strongest {strongest} {seen:?}");
            assert!(strongest > 4., "{strongest}");
            assert!(seen.contains_key(&format!("{:?}", Some(Surface::Code(*b"PLAS")))), "{seen:?}");
            assert!(!seen.contains_key("None"), "{seen:?}");
        };
        std::thread::Builder::new().stack_size(64 << 20).spawn(run).unwrap().join().unwrap();
    }
}
