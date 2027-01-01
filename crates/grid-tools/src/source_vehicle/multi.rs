//! Several source cars in one shared physical world (opponents). Each car keeps
//! its own source state, wheel query cache and lap timing; per tick every car
//! manager runs with its own controls and track queries, its wheel contacts are
//! re-identified to its world body and car shape, and one common advance solves
//! all bodies with track, route-prop and car-to-car body contacts together.
//! Body events dispatch to both cars of a car contact, each on its own side
//! with the other car's registration (9EF360 via A726B0). Optional per-car
//! deformation runs only for a car alone in its contact group (static peers);
//! groups of touching cars solve without deformation phases.
use super::*;
use std::sync::Arc;

mod touches;
#[cfg(test)]
mod wheel_boxes;
pub use touches::Touch;

use grid_world::{
    body_impact, contact_groups, deformation_callback_state, deformation_contact_limit,
    deformation_world, near_cars, physical_world, wheel_contacts,
};

/// Private deformation parameters shared by every car (DF01).
pub type DeformationParameters = (
    deformation_contact_limit::Parameters,
    deformation_callback_state::Parameters,
);

/// Cloning copies the live world; the start world and each car's body
/// geometry (replaced whole when a publication rebuilds it) are shared.
#[derive(Clone)]
pub struct MultiRuntime {
    pub cars: Vec<Runtime>,
    /// The field's formation stream after its last placement: Restart Race
    /// continues it ([`Self::regrid`]).
    formation: super::Formation,
    geometry: Vec<Arc<crate::body_geometry::BodyGeometry>>,
    world: grouped_physical_frame::Output,
    shapes: Vec<contact_groups::Shape>,
    statics: usize,
    initial_world: Arc<grouped_physical_frame::Output>,
    pub ticks: u64,
    /// The player's car: the rivals' mass and the cars that give way in a
    /// crash go by their place around it (`rival_mass`, `near_cars`). Always
    /// 0 in the game; a race program may let another car stand in.
    pub player: usize,
    /// The rivals' mass scales for this kind of event.
    pub rival_mass: grid_world::rival_mass::Rule,
    /// Track/prop/boundary body records and car-to-car records of the last tick.
    pub last_body_contacts: usize,
    pub last_car_contacts: usize,
    /// Active contact slots of the last tick (wheel, body and car records).
    last_active: usize,
    /// Contacts of the last tick that another world solved
    /// ([`Self::show_touch`]): the cars and the first one's side of it.
    shown: Vec<([usize; 2], crate::body_impacts::Impact)>,
    /// Contact pool use since the start or the last reset.
    pub pool: PoolUse,
    /// Per car: the last tick's obstruction sum (see [`Self::obstruction`]).
    obstructions: Vec<[f32; 3]>,
    /// Per car: track, prop and car body records of the last tick.
    body_counts: Vec<usize>,
    /// Body-to-prop records of the last tick: (contact slot, route prop box).
    prop_slots: Vec<(usize, usize)>,
    /// Opt-in breakable route props; pieces are bodies after the cars.
    props: Option<crate::dynamic_props::PropWorld>,
    /// The kept contact directions of the pairs with a piece.
    piece_directions: std::sync::Arc<crate::dynamic_props::PieceDirections>,
    /// Parking around the player (on in the game; tests measuring a pile
    /// near the player switch it off).
    parking: bool,
    /// Time each detached panel's body has been turned over (loose_panel::settle).
    panel_tipping: std::collections::BTreeMap<usize, crate::loose_panel::Tipping>,
    initial_shapes: Arc<Vec<contact_groups::Shape>>,
    /// Per car: why and since when it is out of the shared world.
    retired: Vec<Option<Retirement>>,
    /// Cars retired by the last tick.
    newly_retired: Vec<usize>,
    spares: Spares,
    /// Per car: a reset car that other cars pass through (the original's
    /// collision layer 0xE, 0x5EBF90; [`Self::set_ghost`]).
    ghost: Vec<bool>,
    /// The last cars are civilian traffic: they load off the road and come
    /// and go during the race ([`Self::enter`], [`Self::leave`]).
    traffic: usize,
    /// Per car: off the road (0x9DE090(0): far away, no step, no contact).
    hidden: Vec<bool>,
    /// The route's reset-line mesh (`resetlines.cqtc`, Haruna only), each
    /// car's last tested position and the last tick's crossings
    /// ([`Self::reset_line_crossings`]).
    reset_lines: Option<Arc<crate::reset_line_crossing::ResetLines>>,
    reset_tracker: crate::reset_line_crossing::Tracker,
    reset_crossings: Vec<crate::reset_line_crossing::Crossing>,
    /// Independent per-car stages run on the shared compute pool
    /// ([`crate::parallel`]); results are identical either way.
    pub parallel: bool,
    /// Cars the current retry of a failed step holds still.
    sitting_out: Vec<bool>,
    /// Per car: steps in a row it had to sit out.
    sat_out: Vec<u32>,
    /// Steps in a row in which nothing moved.
    skipped: u32,
    /// What the last tick left out after its step failed.
    contained: Option<Contained>,
    #[cfg(test)]
    fail_lap_timing: Option<(usize, u64)>,
    /// (body, first tick): the shared step fails while this body takes part;
    /// `usize::MAX`: always.
    #[cfg(test)]
    fail_body: Option<(usize, u64)>,
}

/// A failed shared step the race went on from (see [`MultiRuntime::tick`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Contained {
    pub tick: u64,
    pub error: Error,
    pub left_out: LeftOut,
}

/// What a contained step ran without.
#[derive(Clone, Debug, PartialEq)]
pub enum LeftOut {
    /// These pieces, wheels or panels (world bodies) are pinned for good.
    Pieces(Vec<usize>),
    /// This car was held still for the step.
    Car(usize),
    /// Nothing moved.
    Step,
}

/// Steps in a row a car may sit out before it is retired (1 s).
const SIT_OUT_LIMIT: u32 = 62;
/// Steps in a row that may be skipped whole before the tick fails (5 s).
const SKIP_LIMIT: u32 = 312;

/// What a car body record touched (see [`MultiRuntime::contact_impacts`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contacted {
    /// Route prop box index.
    Prop(usize),
    /// Another car of the shared world.
    Car(usize),
    /// A packed track collision chunk (`qt_*.vcqtc`, shape kind 11: road,
    /// kerbs, verges).
    Track,
    /// The boundary sheet or other static geometry.
    Static,
}

/// Ticks (60 Hz) within which a woken body without support falls the
/// 0.2 m of [`MultiRuntime::unsupported`]: from rest, free fall covers
/// 0.2 m in 12 ticks and 1.2 m in 30. A body that slept balanced, for
/// example a tyre on its rim on a pile (asleep under the original's
/// stationary thresholds, BODY_SLEEPING.md), tips over only seconds after
/// it is woken and is not missing support (F817).
pub const FALLS_AT_ONCE_TICKS: usize = 30;

/// A body [`MultiRuntime::unsupported`] found asleep or parked without
/// support, or a held car.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unsupported {
    pub body: usize,
    pub asleep: bool,
    pub parked: bool,
    /// A retired car, held at its last pose.
    pub held: bool,
    /// How far it fell in the woken clone (m).
    pub drop: f32,
    /// Height of its centre above the track surface below it.
    pub gap: Option<f32>,
}

/// A car taken out after its own pipeline failed (see [`MultiRuntime::tick`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Retirement {
    /// Shared-world tick whose step failed for this car.
    pub tick: u64,
    pub error: Error,
    /// Held body kinematics: the last committed record, velocities zeroed.
    kinematics: [u32; KINEMATIC_WORDS],
}

/// Body words 0x1C0..0x230: mass centre, pose, angular and linear velocity.
const KINEMATICS: usize = 0x1c0 / 4;
const KINEMATIC_WORDS: usize = (0x230 - 0x1c0) / 4;
const VELOCITIES: std::ops::Range<usize> = (0x210 - 0x1c0) / 4..KINEMATIC_WORDS;

fn held_kinematics(body: &contact_groups::Body) -> [u32; KINEMATIC_WORDS] {
    let mut held: [u32; KINEMATIC_WORDS] = std::array::from_fn(|k| body[KINEMATICS + k]);
    held[VELOCITIES].fill(0);
    held
}

fn hold(body: &mut contact_groups::Body, held: &[u32; KINEMATIC_WORDS]) {
    body[KINEMATICS..KINEMATICS + KINEMATIC_WORDS].copy_from_slice(held);
}

/// Each car's state of the tick before the last, for its memory only: a tick
/// works on a copy of the state (some 150 KB a car), and this is where the
/// next copy goes.
#[derive(Default)]
struct Spares(Vec<std::sync::Mutex<Option<vehicle_manager::State>>>);

impl Clone for Spares {
    /// A checkpoint needs none.
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl Spares {
    fn take(&self, car: usize) -> Option<vehicle_manager::State> {
        self.0.get(car)?.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    fn keep(&mut self, car: usize, state: vehicle_manager::State) {
        if self.0.len() <= car {
            self.0.resize_with(car + 1, Default::default);
        }
        *self.0[car].get_mut().unwrap_or_else(|e| e.into_inner()) = Some(state);
    }
}

/// One car's vehicle stage, staged before the common advance.
struct Staged {
    state: vehicle_manager::State,
    cache: rectangle_cull::Cache,
    contacts: Vec<contact_groups::Contact>,
    published: Option<crate::body_geometry::BodyGeometry>,
    registration: Option<deformation_world::Registration>,
}

/// Controls, track queries and the vehicle manager of one car against its
/// body record from the previous world.
#[allow(clippy::too_many_arguments)] // One call, from the step.
fn vehicle_stage(
    car: &Runtime,
    base: &crate::body_geometry::BodyGeometry,
    controls: Controls,
    physical: contact_groups::Body,
    delta: f32,
    pool: &wheel_contacts::Pool,
    density: f32,
    spare: Option<vehicle_manager::State>,
) -> Result<Staged, Error> {
    let mut state = car.staged_car(controls, spare)?;
    state.owner.physical = physical;
    state.owner.vehicle.front_mut()[0x21c4 / 4] = density.to_bits();
    state
        .frame
        .body
        .copy_from_slice(&state.owner.vehicle[..vehicle_force::BODY_WORDS]);
    let mut cache = car.cache;
    let query = |_, ray: grid_world::contact_ray::Ray| {
        car.track
            .query(ray.start, ray.end, &mut cache)?
            .hit
            .map(|h| {
                let (index, material) = car
                    .surfaces
                    .contact(h.contact.material)
                    .map_err(|_| Error("missing source mechanics"))?;
                Ok(suspension_prepare::Contact {
                    normal: h.contact.normal,
                    fraction: h.contact.fraction,
                    material,
                    tokens: [index as u32 + 1, h.shape + 1, 1],
                })
            })
            .transpose()
    };
    let material = |token| car.surfaces.joined(token);
    let mut published = None;
    let mut registration = None;
    let manager = if car.deformation_enabled {
        let vehicle = &car.state.car.owner.vehicle;
        // The body geometry is copied only when a publication rebuilds it.
        let mut rebuilt: Option<crate::body_geometry::BodyGeometry> = None;
        let mut manager = vehicle_manager::calculate_with_world_publication_staged(
            state,
            pool,
            car.pair,
            delta,
            GRAVITY,
            None,
            query,
            material,
            &mut |owner, delta| {
                let (geometry, mut next) = rebuilt
                    .as_ref()
                    .unwrap_or(base)
                    .deformation_publication_owned(owner, delta)?;
                // The wheel damage check follows inside the job.
                car.rigid_dents.hide(next.vehicle.tick_mut(), vehicle, geometry.is_some())?;
                if geometry.is_some() {
                    rebuilt = geometry;
                }
                Ok(next)
            },
        )?;
        published = rebuilt;
        // The job read a centre shift without the far dents; this is the car's own.
        let shift = super::CENTRE_SHIFT;
        manager.job.state.owner.vehicle.tick_mut()[shift.clone()].copy_from_slice(&vehicle[shift]);
        if let Some(current) = &car.deformation_registration {
            registration = Some(deformation_world::Registration {
                // Moved, not copied: the staged state's vehicle is not read
                // again before the body events take the registration's back.
                owner: std::mem::take(&mut manager.job.state.owner.vehicle),
                limit: current.limit,
                bulk: current.bulk.clone(),
                random_seed: current.random_seed,
                bulk_calls: current.bulk_calls,
                records: current.records,
                owner_toggle: current.owner_toggle,
                rigid: current.rigid,
            });
        }
        manager
    } else {
        vehicle_manager::calculate_with_world_contacts_staged(
            state, pool, car.pair, delta, GRAVITY, None, query, material,
        )?
    };
    Ok(Staged {
        contacts: manager.contacts.slots[..manager.contacts.used].to_vec(),
        state: manager.job.state,
        cache,
        published,
        registration,
    })
}

/// Body events of one car's solved contacts (owned damage RNG).
fn body_events(
    state: &mut vehicle_manager::State,
    parameters: body_impact::Parameters,
    contacts: &[contact_groups::Contact],
    token: u32,
    parameter: f32,
) -> Result<(), Error> {
    for contact in contacts {
        let side = match [contact[0x28 / 4] == token, contact[0x2c / 4] == token] {
            [true, false] => 0,
            [false, true] => 1,
            _ => continue,
        };
        let random = state
            .owner
            .damage_random_state
            .ok_or(Error("body impact requires owned damage RNG"))?;
        // In place: an error discards this car's staged state.
        let (random, _) = body_impact::calculate_in_place(
            &mut state.owner,
            body_impact::Event {
                point: std::array::from_fn(|j| f32::from_bits(contact[0x50 / 4 + j])),
                normal: std::array::from_fn(|j| f32::from_bits(contact[0x60 / 4 + j])),
                impact: f32::from_bits(contact[0x3c / 4]),
                parameter,
                // Car-to-car: the other car's world body identity
                // (A726B0 passes the peer side's registration).
                other_registration: if contact[0xc / 4] & 0xff == 0 && contact[2] != 0 {
                    if side == 0 { contact[2] } else { contact[1] }
                } else {
                    0
                },
                other_word: contact[if side == 0 { 0x34 / 4 } else { 0x30 / 4 }],
            },
            side,
            parameters,
            &[None; 11],
            random,
        )?;
        state.owner.damage_random_state = Some(random);
    }
    state
        .frame
        .body
        .copy_from_slice(&state.owner.vehicle[..vehicle_force::BODY_WORDS]);
    Ok(())
}

/// A dynamic body counts as an obstruction (0x4022F0) above this mass
/// (0xCAFCD0) and below this speed (0xCB8DA4, m/s): stopped cars, but also the
/// 7000 kg rails of a broken barrier. Loose tyres do not count.
const OBSTRUCTION_MASS: f32 = 700.;
const OBSTRUCTION_SPEED: f32 = 2.;
/// Contacts with a road chunk count below this upward normal (0xCAFCD4).
const OBSTRUCTION_FLOOR: f32 = 0.1;

/// Obstruction sum of the car with body index `car` and shape token `token`:
/// callback 0x4022F0 over its solved body contacts (0xA726B0 passes the
/// side-signed normal and the solved impact), accumulated as normal x impact
/// by 0x775FD0. Every static body counts, except a road chunk (object type
/// 11, 0x958310) touched from above.
fn obstruction_sum(
    contacts: &[contact_groups::Contact],
    bodies: &[contact_groups::Body],
    car: usize,
    token: u32,
    is_road: impl Fn(u32) -> bool,
) -> [f32; 3] {
    let mut sum = [0f32; 3];
    for c in contacts {
        let Some(hit) = crate::body_impacts::collect(std::slice::from_ref(c), token).pop() else {
            continue;
        };
        let (other_token, other_body) = if c[0x28 / 4] == token {
            (c[0x2c / 4], c[2])
        } else {
            (c[0x28 / 4], c[1])
        };
        let counts = match (other_body as usize).checked_sub(1).filter(|&b| b != car) {
            None => !(is_road(other_token) && hit.normal[1] >= OBSTRUCTION_FLOOR),
            Some(b) => bodies.get(b).is_some_and(|b| {
                let f = |o: usize| f32::from_bits(b[o / 4]);
                let v = [f(0x220), f(0x224), f(0x228)];
                f(0x3f0) > OBSTRUCTION_MASS
                    && v.iter().map(|v| v * v).sum::<f32>().sqrt() < OBSTRUCTION_SPEED
            }),
        };
        if counts {
            for (s, n) in sum.iter_mut().zip(hit.normal) {
                *s += n * hit.impact;
            }
        }
    }
    sum
}

/// Initial contact pool slots for `n` cars: 64 for one or two cars (the
/// single-car layout), 24 per car above that, up to 256. The pool grows to
/// what a tick uses (`physical_world::advance_counted`), up to the original
/// arena `maxContacts` ([`grid_world::MAX_WORLD_CONTACTS`]); the original's
/// other limits are per island (B7B850, [`grid_world::MAX_ISLAND_CONTACTS`]).
fn pool_slots(n: usize) -> usize {
    (24 * n).clamp(64, 256)
}

/// Contact pool use: the largest retained pool, the ticks whose contacts grew
/// it past the former fixed pool ([`pool_slots`] plus twelve per prop piece
/// or lost wheel, whose overflow dropped the later bodies' contacts before
/// row 15), and the solved islands over the
/// original per-island limits (B7B850; only car islands are solved over
/// them, RUNTIME_LIMITS_AUDIT S2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PoolUse {
    pub peak: usize,
    pub ticks_grown: u64,
    pub islands_over_limit: u64,
}

impl MultiRuntime {
    /// Source cars on the named grid slots; `table` is the private CD01 body
    /// sampling input shared by every car.
    pub fn lacetti(
        root: &Path,
        slots: &[&str],
        table: &[u8],
        events: Option<body_impact::Parameters>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::lacetti_deforming(root, slots, table, events, None)
    }

    /// As [`Self::lacetti`], on the grid slots of the given route.
    pub fn lacetti_on(
        root: &Path,
        route: &Route,
        slots: &[&str],
        table: &[u8],
        events: Option<body_impact::Parameters>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::lacetti_deforming_on(root, route, slots, table, events, None)
    }

    /// As [`Self::lacetti`], with source deformation and callbacks on every car.
    pub fn lacetti_deforming(
        root: &Path,
        slots: &[&str],
        table: &[u8],
        events: Option<body_impact::Parameters>,
        deformation: Option<DeformationParameters>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::lacetti_deforming_on(root, &Route::default(), slots, table, events, deformation)
    }

    /// As [`Self::lacetti_deforming`], on the grid slots of the given route.
    pub fn lacetti_deforming_on(
        root: &Path,
        route: &Route,
        slots: &[&str],
        table: &[u8],
        events: Option<body_impact::Parameters>,
        deformation: Option<DeformationParameters>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let lacetti = Car::default();
        let entries: Vec<(&str, &Car)> = slots.iter().map(|s| (*s, &lacetti)).collect();
        Self::load_deforming_on(root, route, &entries, table, events, deformation)
    }

    /// Mixed-model field: each entry is a grid slot and the purchased car on
    /// it (docs/CAR_GENERALIZATION.md). Car `i` keeps seed 200679 + i.
    pub fn load_deforming_on(
        root: &Path,
        route: &Route,
        entries: &[(&str, &Car)],
        table: &[u8],
        events: Option<body_impact::Parameters>,
        deformation: Option<DeformationParameters>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::load_with_traffic(root, route, entries, 0, table, events, deformation)
    }

    /// [`Self::load_deforming_on`]; the last `traffic` entries are civilian
    /// cars. They have no grid slot of their own: their entry's slot only
    /// gives the load a place, they draw nothing from the field's formation
    /// stream and start off the road.
    pub fn load_with_traffic(
        root: &Path,
        route: &Route,
        entries: &[(&str, &Car)],
        traffic: usize,
        table: &[u8],
        events: Option<body_impact::Parameters>,
        deformation: Option<DeformationParameters>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        if traffic >= entries.len() {
            return Err("traffic without a race car".into());
        }
        // Up to the routes' 20 grid slots: the Le Mans Series fields have
        // 15-17 cars (docs/SERIES.md, F409).
        if !(1..=20).contains(&entries.len()) {
            return Err("unsupported shared-world car count".into());
        }
        let mut cars = Vec::new();
        let mut geometry = Vec::new();
        // Every car is on `route`: parse its props once (most of a field's
        // load time, F382); each car's track shares them copy-on-write.
        let props = crate::entity_geometry::Props::read_route(root, route)?;
        // One grid generator for the field, drawn in car order (0x916F20).
        let mut formation = super::Formation::default();
        let mut deformations = crate::source_deformation::Field::default();
        let mut track = None;
        for (i, (slot, model)) in entries.iter().enumerate() {
            let mut own = super::Formation::default();
            let formation = if i < entries.len() - traffic { &mut formation } else { &mut own };
            let mut car =
                Runtime::load_in_formation(root, route, model, slot, 200679 + i as u32, formation, &mut track)?;
            let mut body = car.prepare_body_geometry_with(root, table, props.clone())?;
            if let Some((limit, bulk)) = &deformation {
                car.enable_deformation_in(root, &mut body, &mut deformations)?;
                car.register_deformation_callbacks(*limit, bulk.clone(), 1)?;
            }
            geometry.push(Arc::new(if i == 0 {
                body.set_round(false);
                body
            } else {
                body.without_slabs()
            }));
            car.body_events = events;
            // Civilian cars run no lap; their jumps onto the road would fail it.
            if i < entries.len() - traffic {
                car.enable_lap_timing(root)?;
            }
            cars.push(car);
        }
        let first = &cars[0];
        let statics = first.state.shapes.len() - 1;
        let mut shapes = first.state.shapes.clone();
        for _ in 1..cars.len() {
            shapes.push(contact_groups::Shape {
                flag229: true,
                ..Default::default()
            });
        }
        let mut world = first.state.world.clone();
        let n = cars.len();
        world.groups.bodies = cars.iter().map(|c| c.state.car.owner.physical).collect();
        // One active chain over all cars: heads0 = 1, tails0 = n.
        for i in 0..n {
            world.groups.bodies[i][0x300 / 4] = if i + 1 < n { i as u32 + 2 } else { 0 };
            world.groups.bodies[i][0x304 / 4] = i as u32;
        }
        world.groups.world = [0, 0, 0, 0, 0, 0, 1, 1, 0, n as u32, 0];
        world
            .groups
            .contacts
            .resize(pool_slots(n), contact_groups::EMPTY_CONTACT);
        world.manager.rows.resize(pool_slots(n) * 4, [0; 48]);
        world.manager.capacity = pool_slots(n) * 4;
        world.manager.properties = cars
            .iter()
            .map(|c| c.state.world.manager.properties[0])
            .collect();
        world.manager.workspace = vec![[[0.; 4]; 2]; n];
        let reset_lines =
            crate::reset_line_crossing::ResetLines::read_route(root, route)?.map(Arc::new);
        let mut multi = Self {
            cars,
            formation,
            geometry,
            initial_world: Arc::new(world.clone()),
            world,
            initial_shapes: Arc::new(shapes.clone()),
            shapes,
            statics,
            ticks: 0,
            last_body_contacts: 0,
            last_car_contacts: 0,
            last_active: 0,
            shown: Vec::new(),
            pool: PoolUse::default(),
            obstructions: vec![[0.; 3]; n],
            body_counts: vec![0; n],
            prop_slots: Vec::new(),
            props: None,
            piece_directions: Default::default(),
            parking: true,
            panel_tipping: Default::default(),
            retired: vec![None; n],
            newly_retired: Vec::new(),
            player: 0,
            rival_mass: grid_world::rival_mass::RACE,
            spares: Spares::default(),
            sitting_out: vec![false; n],
            sat_out: vec![0; n],
            skipped: 0,
            contained: None,
            ghost: vec![false; n],
            traffic,
            hidden: vec![false; n],
            reset_lines,
            reset_tracker: crate::reset_line_crossing::Tracker::new(n),
            reset_crossings: Vec::new(),
            parallel: true,
            #[cfg(test)]
            fail_lap_timing: None,
            #[cfg(test)]
            fail_body: None,
        };
        multi.clear_road()?;
        Ok(multi)
    }

    /// Every civilian car off the road, as at the start.
    fn clear_road(&mut self) -> Result<(), Error> {
        for i in self.cars.len() - self.traffic..self.cars.len() {
            self.leave(i)?;
        }
        Ok(())
    }

    /// Civilian cars, the last ones of [`Self::cars`].
    pub fn traffic(&self) -> std::ops::Range<usize> {
        self.cars.len() - self.traffic..self.cars.len()
    }

    /// Whether car `i` is off the road.
    pub fn hidden(&self, i: usize) -> bool {
        self.hidden.get(i).copied().unwrap_or(false)
    }

    /// Take car `i` off the road (0x9DE090(0)): far away, still, out of every
    /// contact. The original's place is (100000, -100000, 0), the edge of the
    /// port's contact range (1e5 m); here half as far, 10 m apart per car.
    /// Parts hanging from it are attached again (0x9D7C70); parts that came
    /// off stay where they lie.
    pub fn leave(&mut self, i: usize) -> Result<(), Error> {
        if i >= self.cars.len() || self.retired[i].is_some() {
            return Err(Error("no such car on the road"));
        }
        self.cars[i].parts.attach_hanging();
        self.add_loose_wheels(i, [false; 4])?;
        let mut pose = self.cars[i].pose();
        pose[12..15].copy_from_slice(&[50_000. + 10. * i as f32, -50_000., 0.]);
        self.set_moving_state(i, pose, [0.; 4], [0.; 4])?;
        self.hidden[i] = true;
        Ok(())
    }

    /// Put car `i` back on the road, at rest on the ground at `point`, nose
    /// toward `heading` (0x401E40).
    pub fn enter(&mut self, i: usize, point: [f32; 3], heading: [f32; 3]) -> Result<(), Error> {
        self.place_at_rest(i, point, heading)?;
        self.hidden[i] = false;
        self.cars[i].pair_directions = Default::default();
        if let Some(boxes) = &mut self.cars[i].wheel_boxes {
            boxes.forget();
        }
        self.wake(i);
        Ok(())
    }

    /// Held still for long, a car's body may have fallen asleep.
    fn wake(&mut self, i: usize) {
        if grouped_physical_frame::asleep(&self.world, i) {
            grouped_physical_frame::wake(&mut self.world, i);
            self.cars[i].state.car.owner.physical = self.world.groups.bodies[i];
            for (j, car) in self.cars.iter_mut().enumerate() {
                car.state.car.owner.physical[0x300 / 4] = self.world.groups.bodies[j][0x300 / 4];
            }
        }
    }

    /// Whether car `i` takes part in the step.
    fn takes_part(&self, i: usize) -> bool {
        self.retired[i].is_none() && !self.hidden[i]
    }

    /// Why car `i` is out of the shared world, if it is.
    pub fn retirement(&self, i: usize) -> Option<&Retirement> {
        self.retired.get(i)?.as_ref()
    }

    /// Track, prop and car body records of car `i` in the last tick.
    pub fn body_contacts_of(&self, i: usize) -> usize {
        self.body_counts.get(i).copied().unwrap_or(0)
    }

    /// Diagnostic: car `i`'s collision hull pose (the matrix its prop and
    /// road queries use), from its undeformed geometry.
    pub fn hull_pose(&self, i: usize) -> Option<grid_world::physical_pose::Matrix> {
        self.geometry.get(i)?.pose(self.world.groups.bodies.get(i)?).ok()
    }

    /// Diagnostic: the last tick's world contacts that name body `body`
    /// (index), as (body a, body b or none for static, normal, point,
    /// penetration +0x38, solved force +0x3C, shape tokens +0x28/+0x2C).
    #[allow(clippy::type_complexity)]
    pub fn contacts_with(&self, body: usize) -> Vec<(usize, Option<usize>, [f32; 3], [f32; 3], f32, f32, [u32; 2])> {
        let g = |c: &contact_groups::Contact, o: usize| f32::from_bits(c[o / 4]);
        (self.world.groups.contacts.iter())
            .filter(|c| **c != contact_groups::EMPTY_CONTACT)
            .filter(|c| c[1] as usize == body + 1 || c[2] as usize == body + 1)
            .map(|c| {
                (
                    c[1] as usize - 1,
                    (c[2] != 0).then(|| c[2] as usize - 1),
                    [g(c, 0x60), g(c, 0x64), g(c, 0x68)],
                    [g(c, 0x50), g(c, 0x54), g(c, 0x58)],
                    g(c, 0x38),
                    g(c, 0x3c),
                    [c[0x28 / 4], c[0x2c / 4]],
                )
            })
            .collect()
    }

    /// Cars retired by the last tick, in car order.
    pub fn newly_retired(&self) -> &[usize] {
        &self.newly_retired
    }

    /// What the last tick left out because its shared step failed.
    pub fn contained(&self) -> Option<&Contained> {
        self.contained.as_ref()
    }

    /// Measurements: break the props whose template starts with `prefix`, in
    /// catalog order, until at least `pieces` pieces are loose. Returns how
    /// many the next tick makes.
    pub fn break_props(&mut self, prefix: &str, pieces: usize) -> usize {
        let Some(props) = &mut self.props else { return 0 };
        let mut made = 0;
        for b in 0..props.catalog.breakables.len() {
            let entry = &props.catalog.breakables[b];
            if made < pieces && entry.template.starts_with(prefix) && !entry.pieces.is_empty() {
                made += entry.pieces.len();
                props.queue_break(b);
            }
        }
        made
    }

    /// Opt in to breakable route props before the first tick (see
    /// `Runtime::enable_dynamic_props`); every car's track is armed.
    pub fn enable_dynamic_props(&mut self, root: &Path) -> Result<(), Box<dyn std::error::Error>> {
        if self.ticks != 0 || self.props.is_some() {
            return Err("dynamic props must be enabled once before the first tick".into());
        }
        let first = &self.cars[0];
        let props = first
            .track
            .props()
            .ok_or("dynamic props require prepared body geometry")?;
        let catalog = crate::dynamic_props::Catalog::read(root, first.route(), props)?;
        let world = crate::dynamic_props::PropWorld::new(catalog);
        for car in &mut self.cars {
            world.arm(&mut car.track)?;
        }
        self.props = Some(world);
        Ok(())
    }

    /// Breakable route props, when enabled.
    pub fn dynamic_props(&self) -> Option<&crate::dynamic_props::PropWorld> {
        self.props.as_ref()
    }

    /// Shared world bodies: the cars, then live prop pieces.
    pub fn bodies(&self) -> &[contact_groups::Body] {
        &self.world.groups.bodies
    }

    /// Diagnostic (owner's report of 23 October 2026, bodies asleep in the
    /// air): steps two clones `ticks` times with idle controls, one as it
    /// is and one with every asleep piece or lost wheel woken and parking
    /// off. A body that is asleep or parked here, stays put in the first
    /// clone and falls more than 0.2 m in the second within
    /// [`FALLS_AT_ONCE_TICKS`] lacked support. Held (retired) cars are
    /// listed too, with their height above the track.
    pub fn unsupported(&self, ticks: usize) -> Result<Vec<Unsupported>, Error> {
        let cars = self.cars.len();
        let n = self.bodies().len();
        let height = |m: &Self, i: usize| f32::from_bits(m.bodies()[i][0x204 / 4]);
        let state = |i: usize| {
            let b = &self.bodies()[i];
            (b[0x400 / 4] == contact_groups::ASLEEP, (b[0x410 / 4] >> 24) & 255 != 0)
        };
        let gap = |i: usize| {
            let p = [0x1c0, 0x1c4, 0x1c8].map(|o| f32::from_bits(self.bodies()[i][o / 4]));
            self.cars[0].ground_below(p).map(|y| p[1] - y)
        };
        let mut out: Vec<Unsupported> = (0..cars)
            .filter(|&i| self.retired[i].is_some())
            .map(|i| Unsupported { body: i, asleep: false, parked: false, held: true, drop: 0., gap: gap(i) })
            .collect();
        let (mut kept, mut woken) = (self.clone(), self.clone());
        woken.parking = false;
        for i in cars..n {
            if grouped_physical_frame::asleep(&woken.world, i) {
                grouped_physical_frame::wake(&mut woken.world, i);
            }
        }
        let idle = vec![Controls::default(); cars];
        let mut fallen = Vec::new();
        for t in 0..ticks {
            kept.tick(&idle)?;
            woken.tick(&idle)?;
            if t + 1 == ticks.min(FALLS_AT_ONCE_TICKS) {
                fallen = (0..n).map(|i| height(&woken, i)).collect();
            }
        }
        for i in cars..n {
            let (asleep, parked) = state(i);
            let before = height(self, i);
            let drop = before - fallen.get(i).copied().unwrap_or(before);
            if (asleep || parked) && (height(&kept, i) - before).abs() < 1e-3 && drop > 0.2 {
                out.push(Unsupported { body: i, asleep, parked, held: false, drop, gap: gap(i) });
            }
        }
        Ok(out)
    }

    /// Diagnostics: every detached panel's body and how it lies on the
    /// track ([`crate::loose_panel::poses`]).
    pub fn panels(&self) -> Vec<crate::loose_panel::PanelPose> {
        let track = &self.cars[0];
        self.props.as_ref().map_or_else(Vec::new, |props| {
            crate::loose_panel::poses(props, self.bodies(), |p| track.ground_below(p))
        })
    }

    /// Obstruction contact sum of car `i` for the AI's collided_obstruction
    /// test (callback 0x4022F0, taken once per frame by 0x77B1F0): the last
    /// tick's solved contacts with static geometry and with slow heavy bodies,
    /// cars and loose pieces alike, as normals pushing the car times impact.
    /// The test reads its direction and whether it is zero.
    pub fn obstruction(&self, i: usize) -> [f32; 3] {
        self.obstructions.get(i).copied().unwrap_or_default()
    }

    /// Car index pairs (first, second) of the last tick's car-to-car contacts.
    pub fn contact_pairs(&self) -> Vec<(usize, usize)> {
        let n = self.cars.len();
        self.world.groups.contacts[..self.last_active.min(self.world.groups.contacts.len())]
            .iter()
            .filter(|c| c[0xc / 4] & 0xff == 0 && c[2] != 0 && c[1] != 0)
            .map(|c| (c[1] as usize - 1, c[2] as usize - 1))
            .filter(|&(a, b)| a < n && b < n)
            .collect()
    }

    /// Solved contact notifications of car `i` in the last tick (presentation
    /// only): the same records the body-event loop dispatches for that car.
    pub fn impacts(&self, i: usize) -> Vec<crate::body_impacts::Impact> {
        let contacts = &self.world.groups.contacts;
        crate::body_impacts::collect(
            &contacts[..self.last_active.min(contacts.len())],
            self.token(i),
        )
    }

    /// What the last tick's contacts between cars `i` and `other` did to car
    /// `i`: the solved impulses of their records, without the friction between
    /// them, and where they touched it, on its own axes. `None` when they did
    /// not touch.
    pub fn contact_push(&self, i: usize, other: usize) -> Option<(crate::contact_share::Push, [f32; 3])> {
        let body = self.world.groups.bodies.get(i)?;
        let f = |o: usize| f32::from_bits(body[o / 4]);
        let contacts = &self.world.groups.contacts;
        let tokens = [self.token(i), self.token(other)];
        let (mut linear, mut torque, mut touched) = ([0f32; 3], [0f32; 3], false);
        let (mut at, mut weight) = ([0f32; 3], 0f32);
        for c in &contacts[..self.last_active.min(contacts.len())] {
            if !tokens.contains(&c[0x28 / 4]) || !tokens.contains(&c[0x2c / 4]) {
                continue;
            }
            let Some(hit) = crate::body_impacts::collect(std::slice::from_ref(c), tokens[0]).pop() else {
                continue;
            };
            touched = true;
            let push = hit.normal.map(|n| n * hit.impact);
            let lever: [f32; 3] = std::array::from_fn(|k| hit.point[k] - f(0x1c0 + 4 * k));
            // Also without an impulse there is a point.
            let share = hit.impact.abs() + 1e-3;
            weight += share;
            for k in 0..3 {
                at[k] += hit.point[k] * share;
                let (m, n) = ((k + 1) % 3, (k + 2) % 3);
                linear[k] += push[k] * f(0x3f4);
                torque[k] += lever[m] * push[n] - lever[n] * push[m];
            }
        }
        let angular =
            std::array::from_fn(|r| (0..3).map(|k| torque[k] * f(0x110 + 16 * r + 4 * k)).sum::<f32>());
        let pose = self.cars.get(i)?.pose();
        let point = std::array::from_fn(|r| {
            (0..3).map(|k| (at[k] / weight - pose[12 + k]) * pose[4 * r + k]).sum::<f32>()
        });
        touched.then_some((crate::contact_share::Push { linear, angular }, point))
    }

    /// Until the next tick, car `i` counts as touched by `other` at `point`
    /// (on its own axes, m) for everything that shows or sounds a contact
    /// ([`Self::contact_impacts`], [`Self::touches`]): `change` is what the
    /// contact, solved in another world, did to its velocity. The physics
    /// does not read it.
    pub fn show_touch(&mut self, i: usize, other: usize, point: [f32; 3], change: [f32; 3]) {
        let size = change.iter().map(|v| v * v).sum::<f32>().sqrt();
        let (Some(car), Some(body)) = (self.cars.get(i), self.world.groups.bodies.get(i)) else { return };
        let (pose, mass) = (car.pose(), f32::from_bits(body[0x3f0 / 4]));
        // Less makes no sound.
        if size < 0.01 || !(size * mass).is_finite() || other >= self.cars.len() || other == i {
            return;
        }
        let impact = crate::body_impacts::Impact {
            point: std::array::from_fn(|k| pose[12 + k] + (0..3).map(|r| point[r] * pose[4 * r + k]).sum::<f32>()),
            normal: change.map(|v| v / size),
            impact: size * mass,
        };
        self.shown.push(([i, other], impact));
    }

    /// [`Self::show_touch`] as car `i` has it: the impact and the other car.
    fn shown_of(&self, i: usize) -> impl Iterator<Item = (crate::body_impacts::Impact, usize)> + '_ {
        self.shown.iter().filter_map(move |&([a, b], impact)| match i {
            _ if i == a => Some((impact, b)),
            _ if i == b => Some((crate::body_impacts::Impact { normal: impact.normal.map(|n| -n), ..impact }, a)),
            _ => None,
        })
    }

    /// [`Self::impacts`] with what each record touched: a route prop box,
    /// another car or other static geometry.
    pub fn contact_impacts(&self, i: usize) -> Vec<(crate::body_impacts::Impact, Contacted)> {
        let contacts = &self.world.groups.contacts;
        let token = self.token(i);
        let cars: Vec<u32> = (0..self.cars.len()).map(|j| self.token(j)).collect();
        contacts[..self.last_active.min(contacts.len())]
            .iter()
            .enumerate()
            .filter_map(|(slot, c)| {
                let impact = crate::body_impacts::collect(std::slice::from_ref(c), token).pop()?;
                let other = if c[0x28 / 4] == token {
                    c[0x2c / 4]
                } else {
                    c[0x28 / 4]
                };
                let contacted = match self.prop_slots.iter().find(|&&(s, _)| s == slot) {
                    Some(&(_, p)) => Contacted::Prop(p),
                    None => match cars.iter().position(|&t| t == other) {
                        Some(j) => Contacted::Car(j),
                        None if self.cars[i].track.is_chunk_token(other) => Contacted::Track,
                        None => Contacted::Static,
                    },
                };
                Some((impact, contacted))
            })
            .chain(self.shown_of(i).map(|(impact, other)| (impact, Contacted::Car(other))))
            .collect()
    }

    /// Route prop boxes that are `close_drift_flag` entities.
    pub fn close_drift_flag_boxes(&self) -> Vec<usize> {
        self.cars[0].track.props().map_or_else(Vec::new, |p| {
            p.boxes
                .iter()
                .enumerate()
                .filter(|(_, b)| b.template.contains("close_drift_flag"))
                .map(|(k, _)| k)
                .collect()
        })
    }

    /// Whether car `i` pushed a broken flag's pole this tick: the 1e-6 body
    /// contact 0x7C4830 sends the car (0xA01910) for each touched post.
    pub fn touched_post(&self, i: usize) -> bool {
        self.props.as_ref().is_some_and(|p| p.post_touches.contains(&i))
    }

    /// World shape token (one-based) of car `i`'s body shape.
    fn token(&self, i: usize) -> u32 {
        if i == 0 {
            1
        } else {
            (self.statics + 1 + i) as u32
        }
    }

    pub fn reset(&mut self) {
        self.piece_directions = Default::default();
        for car in &mut self.cars {
            car.reset();
        }
        self.world = (*self.initial_world).clone();
        self.shapes = (*self.initial_shapes).clone();
        if let Some(props) = &mut self.props {
            let mut tracks: Vec<&mut Track> = self.cars.iter_mut().map(|c| &mut c.track).collect();
            // Re-arming only fails without route props, which enabling requires.
            let _ = props.reset(&mut tracks);
        }
        self.ticks = 0;
        self.last_active = 0;
        self.shown.clear();
        self.pool = PoolUse::default();
        self.last_body_contacts = 0;
        self.last_car_contacts = 0;
        self.obstructions = vec![[0.; 3]; self.cars.len()];
        self.body_counts = vec![0; self.cars.len()];
        self.prop_slots.clear();
        self.retired = vec![None; self.cars.len()];
        self.newly_retired.clear();
        self.sat_out.fill(0);
        self.skipped = 0;
        self.contained = None;
        self.ghost = vec![false; self.cars.len()];
        self.hidden = vec![false; self.cars.len()];
        self.panel_tipping.clear();
        self.reset_tracker = crate::reset_line_crossing::Tracker::new(self.cars.len());
        self.reset_crossings.clear();
        // Fails only for a retired car, and none is after a reset.
        let _ = self.clear_road();
    }

    /// The reset-line crossings of the last tick (ResetLines 0x7E4DF0). A
    /// final boundary has already disqualified its car.
    pub fn reset_line_crossings(&self) -> &[crate::reset_line_crossing::Crossing] {
        &self.reset_crossings
    }

    /// Car `i` collides with no other car while `ghost` (the reset job puts
    /// a placed car on collision layer 0xE and back on 0x12 when it is clear
    /// of the others, 0x5EBF90). [I] Layer 0xE keeps the track, the
    /// boundary and the props; only car pairs are skipped.
    pub fn set_ghost(&mut self, i: usize, ghost: bool) {
        if let Some(g) = self.ghost.get_mut(i) {
            *g = ghost;
        }
    }

    pub fn ghost(&self, i: usize) -> bool {
        self.ghost.get(i).copied().unwrap_or(false)
    }

    /// Whether car `i`'s hull touches another car's hull where they stand
    /// now ([I] the car phantom's overlap test of the reset job, 0x612C90
    /// events 4 and 9). Retired cars count: they stay in the world.
    pub fn overlaps_other_car(&self, i: usize) -> Result<bool, Error> {
        let bodies = &self.world.groups.bodies;
        if i >= self.cars.len() {
            return Err(Error("no such car"));
        }
        let placed = self.geometry[i].placed(&bodies[i])?;
        for j in (0..self.cars.len()).filter(|&j| j != i && !self.hidden[j]) {
            let hull = crate::body_geometry::WorldHull::car(&self.geometry[j].hull_world_triangles(&bodies[j])?);
            if !self.geometry[i].car_contacts_hull_at(&placed, &hull, 1)?.is_empty() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Restart Race: the field is placed again in car order with the next
    /// draws of its formation stream (0x65B2C0 → 0x916F20 on the same grid
    /// manager, docs/START_FORMATION.md section 8). Cars that fill their
    /// slot draw nothing and keep their starting pose, so a field on narrow
    /// slots restarts exactly as it started. Call after [`Self::reset`],
    /// with the player's car in slot 0.
    pub fn regrid(&mut self) -> Result<(), Error> {
        let mut formation = self.formation.clone();
        let mut placements = Vec::with_capacity(self.cars.len());
        for (i, car) in self.cars[..self.cars.len() - self.traffic].iter().enumerate() {
            placements.push(car.regrid_placement(&self.world.groups.bodies[i], &mut formation)?);
        }
        for (i, placement) in placements.into_iter().enumerate() {
            if let Some(placement) = placement {
                apply_placement(&mut self.world.groups.bodies[i], &placement.physical);
                self.cars[i].commit_placement(placement);
            }
        }
        self.formation = formation;
        Ok(())
    }

    /// Put car `i`'s world body at the placement `physical`, its loose parts
    /// with it.
    fn place(&mut self, i: usize, physical: &contact_groups::Body) -> Result<(), Error> {
        let from = crate::dynamic_props::body_pose(&self.world.groups.bodies[i]);
        apply_placement(&mut self.world.groups.bodies[i], physical);
        let to = crate::dynamic_props::body_pose(&self.world.groups.bodies[i]);
        match &self.props {
            Some(props) => props.carry_loose(&mut self.world, i, &from, &to),
            None => Ok(()),
        }
    }

    /// [`Runtime::place_at_rest`] for car `i`, on its body in the shared
    /// world. A retired car is refused: it stays held.
    pub fn place_at_rest(
        &mut self,
        i: usize,
        point: [f32; 3],
        heading: [f32; 3],
    ) -> Result<(), Error> {
        if i >= self.cars.len() || self.retired[i].is_some() {
            return Err(Error("no racing car to re-place"));
        }
        let placement = self.cars[i].placement(&self.world.groups.bodies[i], point, heading)?;
        self.place(i, &placement.physical)?;
        self.cars[i].commit_placement(placement);
        Ok(())
    }

    /// Diagnostic: put car `i` at `pose` with the given linear and angular
    /// velocity, keeping its wheel and suspension state (a captured field
    /// state injected mid-run, FIRST_CORNER_LIVE §18).
    pub fn set_moving_state(
        &mut self,
        i: usize,
        pose: [f32; 16],
        linear: [f32; 4],
        angular: [f32; 4],
    ) -> Result<(), Error> {
        if i >= self.cars.len() || self.retired[i].is_some() {
            return Err(Error("no racing car to re-place"));
        }
        let placement =
            self.cars[i].moving_placement(&self.world.groups.bodies[i], pose, linear, angular)?;
        self.place(i, &placement.physical)?;
        self.cars[i].commit_placement(placement);
        Ok(())
    }

    /// Give car `i` new linear and angular velocities and leave everything
    /// else alone: 0xA69840 and 0xA69860 write only these lanes, and the
    /// correction of a remote car (`crate::remote_car`) does so every tick. A
    /// body asleep wakes up; a retired car is refused, it stays held.
    pub fn set_velocities(&mut self, i: usize, linear: [f32; 3], angular: [f32; 3]) -> Result<(), Error> {
        if i >= self.cars.len() || self.retired[i].is_some() {
            return Err(Error("no racing car to steer"));
        }
        if linear.iter().chain(&angular).any(|v| !v.is_finite()) {
            return Err(Error("invalid velocities"));
        }
        self.wake(i);
        let car = &mut self.cars[i].state.car;
        for k in 0..3 {
            for (physical, vehicle, value) in [(0x220, 0x15c0, linear[k]), (0x210, 0x15d0, angular[k])] {
                self.world.groups.bodies[i][physical / 4 + k] = value.to_bits();
                car.owner.physical[physical / 4 + k] = value.to_bits();
                car.owner.vehicle[vehicle / 4 + k] = value.to_bits();
                car.frame.body[vehicle / 4 + k] = value.to_bits();
            }
        }
        Ok(())
    }

    /// Test set-up: put car `i` at `pose` at rest in the shared world.
    #[cfg(test)]
    pub(crate) fn set_pose_at_rest(&mut self, i: usize, pose: [f32; 16]) {
        self.cars[i].set_pose_at_rest(pose);
        let placed = self.cars[i].state.car.owner.physical;
        apply_placement(&mut self.world.groups.bodies[i], &placed);
        self.cars[i].state.car.owner.physical = self.world.groups.bodies[i];
    }

    /// One common timestep for all cars.
    ///
    /// A car whose own stage fails (controls, vehicle manager, its track or
    /// car contacts, body events, lap timing) keeps its previous state and is
    /// retired: its body is held at its last committed pose with zero velocity
    /// from then on, still colliding with the others, and the rest of the
    /// field steps on. This is the port's nearest equivalent to the original
    /// skipping an over-limit island for a step (B7B850 status 1) without
    /// stopping the race; the original has no per-car retirement.
    ///
    /// When a shared stage fails (the world advance, prop pieces), the tick
    /// runs again without the bodies the failure comes from
    /// ([`Self::contain`], [`Self::contained`]), in the same spirit.
    pub fn tick(&mut self, controls: &[Controls]) -> Result<(), Error> {
        if controls.len() != self.cars.len() {
            return Err(Error("one control set per car is required"));
        }
        let rows = self.world.manager.rows.len();
        match self.step(controls) {
            Ok(()) => {
                self.contained = None;
                self.skipped = 0;
                self.sat_out.fill(0);
                Ok(())
            }
            Err(error) => {
                // The failed step took the solver's scratch rows.
                self.world.manager.rows = vec![[0; 48]; rows];
                self.contain(controls, error)
            }
        }
    }

    /// The tick after its shared step failed with `error`; every car and the
    /// shared world are still those of the last tick. AUTHORED: the original
    /// skips a contact island it cannot solve for the step and goes on. Here
    /// the same step is tried on copies of the race:
    ///
    /// 1. without the contacts of all loose bodies. If that works, the set is
    ///    halved down to the bodies the failure needs, and those stay pinned;
    /// 2. with one car held still for this step. It drives on in the next
    ///    tick, and is retired once it has sat out [`SIT_OUT_LIMIT`] in a row;
    /// 3. nothing moves in this step, only the clocks run. After
    ///    [`SKIP_LIMIT`] such steps in a row the error is returned.
    fn contain(&mut self, controls: &[Controls], error: Error) -> Result<(), Error> {
        let tick = self.ticks + 1;
        let attempt = |pieces: &[usize], car: Option<usize>| {
            let mut trial = self.clone();
            if let Some(props) = &mut trial.props {
                props.pin(pieces, &trial.world.groups.bodies, &mut trial.world.groups.joints);
            }
            if let Some(car) = car {
                trial.sitting_out[car] = true;
            }
            trial.step(controls).ok()?;
            trial.sitting_out.fill(false);
            Some(trial)
        };
        let mut bodies = self.props.as_ref().map_or_else(Vec::new, |p| p.suspects());
        if !bodies.is_empty()
            && let Some(mut best) = attempt(&bodies, None)
        {
            while bodies.len() > 1 {
                let (first, second) = bodies.split_at(bodies.len() / 2);
                let Some((half, trial)) = [first, second]
                    .into_iter()
                    .find_map(|half| Some((half.to_vec(), attempt(half, None)?)))
                else {
                    break;
                };
                (bodies, best) = (half, trial);
            }
            best.sat_out.fill(0);
            best.skipped = 0;
            best.contained = Some(Contained {
                tick,
                error,
                left_out: LeftOut::Pieces(bodies),
            });
            *self = best;
            return Ok(());
        }
        for i in 0..self.cars.len() {
            if !self.takes_part(i) {
                continue;
            }
            let Some(mut best) = attempt(&[], Some(i)) else {
                continue;
            };
            // It stood still at its pose; it moves on with the velocity it had.
            best.world.groups.bodies[i][KINEMATICS..][VELOCITIES]
                .copy_from_slice(&self.world.groups.bodies[i][KINEMATICS..][VELOCITIES]);
            let steps = self.sat_out[i] + 1;
            best.sat_out.fill(0);
            best.sat_out[i] = steps;
            best.skipped = 0;
            if steps >= SIT_OUT_LIMIT && best.retired[i].is_none() {
                let kinematics = held_kinematics(&best.world.groups.bodies[i]);
                hold(&mut best.world.groups.bodies[i], &kinematics);
                hold(&mut best.cars[i].state.car.owner.physical, &kinematics);
                best.retired[i] = Some(Retirement {
                    tick,
                    error: error.clone(),
                    kinematics,
                });
                best.newly_retired.push(i);
            }
            best.contained = Some(Contained {
                tick,
                error,
                left_out: LeftOut::Car(i),
            });
            *self = best;
            return Ok(());
        }
        self.skipped += 1;
        if self.skipped > SKIP_LIMIT {
            return Err(error);
        }
        self.ticks = tick;
        self.newly_retired.clear();
        for car in &mut self.cars {
            car.ticks += 1;
            car.lap_events.clear();
        }
        self.contained = Some(Contained {
            tick,
            error,
            left_out: LeftOut::Step,
        });
        Ok(())
    }

    /// One step of the shared world. On an error every car, the shared world
    /// (but its solver rows) and all query caches stay unchanged.
    fn step(&mut self, controls: &[Controls]) -> Result<(), Error> {
        let n = self.cars.len();
        let _tick_timer = crate::perf::Timer::start(crate::perf::Stage::WorldTick);
        let tokens: Vec<u32> = (0..n).map(|i| self.token(i)).collect();
        // The one copy of the world per tick: the step consumes it, and on
        // an error `self.world` keeps the last committed bodies and contacts.
        // The solver rows (four per contact slot, megabytes with a few
        // hundred pieces) move into the step instead of being copied: after
        // a failed step the world has none, and `tick` gives it new ones.
        // The wheel contacts go straight into the copy's pool prefix.
        // The original enables parking (and with it the island focus
        // freeze, row 286) every race frame around the player (row 365).
        self.world.manager.park = self
            .parking
            .then(|| crate::dynamic_props::park_reference(&self.world.groups.bodies[0]));
        let rows = std::mem::take(&mut self.world.manager.rows);
        let clone_timer = crate::perf::Timer::start(crate::perf::Stage::WorldClone);
        let mut previous = self.world.clone();
        drop(clone_timer);
        previous.manager.rows = rows;
        let mut used = 0;
        let mut failed: Vec<Option<Error>> = vec![None; n];
        let mut staged: Vec<Option<vehicle_manager::State>> = Vec::with_capacity(n);
        let mut caches = Vec::with_capacity(n);
        let mut published: Vec<Option<crate::body_geometry::BodyGeometry>> = vec![None; n];
        let mut registrations: Vec<Option<deformation_world::Registration>> = vec![None; n];
        let vehicle_timer = crate::perf::Timer::start(crate::perf::Stage::VehicleStage);
        // A car's vehicle stage reads only that car and its own body record
        // in the previous world, so every racing car's stage runs at once.
        // Only the shared wheel-contact pool offset depends on the cars
        // before it; the contacts produced into a blank pool are placed in
        // their real slots below, in car order (wheel_contacts::overlay).
        let blank = wheel_contacts::Pool {
            slots: vec![contact_groups::EMPTY_CONTACT; 4],
            used: 0,
            shapes: self.statics,
        };
        // The original's frame update of each car (0x9EE3E0) comes first: the
        // rivals' mass from their place around the player.
        let player = &self.cars[self.player];
        let length = player.hull.max[2] - player.hull.min[2];
        let words = &player.state.car.owner.vehicle;
        let rule = self.rival_mass;
        let scales: Vec<f32> = (self.cars.iter().enumerate())
            .map(|(i, car)| {
                if i == self.player { 1. } else { rule.scale(&car.state.car.owner.vehicle, words, length) }
            })
            .collect();
        for (car, scale) in self.cars.iter_mut().zip(scales) {
            car.state.car.owner.vehicle.front_mut()[0x1560 / 4] = scale.to_bits();
        }
        // The manager's inter-car factor (0x9B2330) runs before the jobs on
        // the cars' words from the last tick: slipstream air density.
        let densities = grid_world::slipstream::densities(
            &(0..n)
                .map(|i| {
                    (self.takes_part(i) && !self.sitting_out[i])
                        .then(|| &self.cars[i].state.car.owner.vehicle[..])
                })
                .collect::<Vec<_>>(),
        );
        let stages = {
            let taking_part: Vec<bool> =
                (0..n).map(|i| self.takes_part(i) && !self.sitting_out[i]).collect();
            let (cars, geometry, taking_part, previous, densities, spares) = (
                &self.cars,
                &self.geometry,
                &taking_part,
                &previous,
                &densities,
                &self.spares,
            );
            crate::parallel::map(n, self.parallel, |i| {
                taking_part[i].then(|| {
                    vehicle_stage(
                        &cars[i],
                        &geometry[i],
                        controls[i],
                        previous.groups.bodies[i],
                        previous.manager.parameters[0],
                        &blank,
                        densities[i],
                        spares.take(i),
                    )
                })
            })
        };
        for ((i, car), stage) in self.cars.iter().enumerate().zip(stages) {
            if let Some(stage) = stage {
                if used + 4 > previous.groups.contacts.len() {
                    return Err(Error("shared wheel contact pool exhausted"));
                }
                match stage {
                    Ok(stage) => {
                        for c in stage.contacts {
                            let mut c = wheel_contacts::overlay(&previous.groups.contacts[used], &c);
                            c[1] = i as u32 + 1;
                            c[0x28 / 4] = tokens[i];
                            previous.groups.contacts[used] = c;
                            used += 1;
                        }
                        previous.groups.bodies[i] = stage.state.owner.physical;
                        published[i] = stage.published;
                        registrations[i] = stage.registration;
                        staged.push(Some(stage.state));
                        caches.push(stage.cache);
                        continue;
                    }
                    Err(error) => failed[i] = Some(error),
                }
            }
            // Retired or failing: the body holds still through the advance.
            let held = self.held(i);
            hold(&mut previous.groups.bodies[i], &held);
            staged.push(None);
            caches.push(car.cache);
        }
        // The boxes round open wheels go with the wheels of this step.
        let mut boxes: Vec<_> = self.cars.iter().map(|car| car.wheel_boxes.clone()).collect();
        let mut contact_failed: Vec<Option<Error>> = vec![None; n];
        for (i, (boxes, state)) in boxes.iter_mut().zip(&staged).enumerate() {
            if let (Some(boxes), Some(state)) = (boxes, state) {
                // A car that can be dented has its words in the registration.
                let words = registrations[i].as_ref().map_or(&state.owner.vehicle, |r| &r.owner);
                contact_failed[i] = boxes.step(words).err();
            }
        }
        let boxes = boxes;
        // 0xA03030, in the player's publication: its shape follows the
        // distance to the nearest other car.
        if !self.hidden[0] {
            let place = |i: usize| -> [f32; 3] {
                std::array::from_fn(|k| f32::from_bits(self.world.groups.bodies[i][0x200 / 4 + k]))
            };
            let own = place(0);
            let nearest = (1..n)
                .filter(|&i| !self.hidden[i])
                .map(|i| place(i).iter().zip(own).map(|(a, b)| (a - b) * (a - b)).sum::<f32>())
                .min_by(f32::total_cmp);
            let before = self.geometry[0].is_round();
            let round = crate::body_geometry::BodyGeometry::round_at(before, nearest);
            if round != before {
                published[0].get_or_insert_with(|| (*self.geometry[0]).clone()).set_round(round);
            }
        }
        drop(vehicle_timer);
        let wheel_contacts = used;
        let parallel = self.parallel;
        let mut provider_nanos = 0u64;
        let mut body_contacts = 0;
        let mut car_contacts = 0;
        let geometry: Vec<&crate::body_geometry::BodyGeometry> = published
            .iter()
            .zip(&self.geometry)
            .map(|(p, g)| p.as_ref().unwrap_or(g))
            .collect();
        let cars = &self.cars;
        // A car off the road meets no other car either.
        let ghost: Vec<bool> = self.ghost.iter().zip(&self.hidden).map(|(g, h)| *g || *h).collect();
        let props = self.props.as_ref();
        let moving: Vec<bool> = staged.iter().map(Option::is_some).collect();
        #[cfg(test)]
        if let Some((body, from)) = self.fail_body
            && self.ticks + 1 >= from
            && (body == usize::MAX || moving.get(body).copied().unwrap_or_else(|| {
                props.is_some_and(|p| p.colliding().contains(&body))
            }))
        {
            return Err(Error("injected world failure"));
        }
        let mut recorded = Vec::new();
        let mut piece_contacts = 0;
        let mut body_counts = vec![0; n];
        let mut prop_slots = Vec::new();
        let mut provider_calls = 0;
        // Each car's prop pair directions, updated by every collection.
        let mut directions: Vec<_> = cars.iter().map(|c| c.pair_directions.clone()).collect();
        let mut piece_directions = self.piece_directions.clone();
        let mut provider = |bodies: &mut [contact_groups::Body], remaining: usize| {
            let provider_started = crate::perf::enabled().then(std::time::Instant::now);
            // A second call collects again after a wake (B184F0); the
            // continuous stage ran in the first.
            provider_calls += 1;
            // World phase 2 (continuous) before the contacts of phase 3: the
            // moving car bodies (bodies 0..n, in order), then the prop pieces
            // against the static shapes, then the pairs between bodies; the
            // bodies move once every sweep is done (B10680/B14550).
            if provider_calls == 1 {
                let _continuous_timer = crate::perf::Timer::start(crate::perf::Stage::Continuous);
                let swept: Vec<_> = (0..n)
                    .filter(|&i| moving[i])
                    .map(|i| (i, geometry[i], boxes[i].as_ref().map_or(&[][..], |b| b.parts())))
                    .collect();
                let mut responses = grid_world::continuous::Responses::default();
                let mut records = crate::body_geometry::continuous_cars(
                    &cars[0].track,
                    &cars[0].surfaces,
                    &swept,
                    bodies,
                    parallel,
                    &mut responses,
                )?;
                let props = props.filter(|p| p.has_bodies());
                if let Some(props) = props {
                    records = props.continuous(
                        &cars[0].track,
                        &cars[0].surfaces,
                        bodies,
                        geometry[0].query(),
                        parallel,
                        records,
                        &mut responses,
                    )?;
                }
                let pair_cars: Vec<_> = (0..n)
                    .map(|i| crate::dynamic_props::PairCar {
                        geometry: geometry[i],
                        body: i,
                        moving: moving[i],
                        ghost: ghost[i],
                    })
                    .collect();
                crate::dynamic_props::continuous_pairs(
                    props,
                    &pair_cars,
                    bodies,
                    geometry[0].query(),
                    records,
                    &mut responses,
                )?;
                responses.apply(bodies)?;
            }
            let bodies: &[contact_groups::Body] = bodies;
            let body_timer = crate::perf::Timer::start(crate::perf::Stage::BodyContacts);
            let mut out: Vec<contact_groups::Contact> = Vec::new();
            body_counts.iter_mut().for_each(|c| *c = 0);
            recorded.clear();
            prop_slots.clear();
            // A held body needs no static contacts; the others still hit it.
            let wanted: Vec<bool> = (0..n)
                .map(|i| moving[i] && contact_failed[i].is_none())
                .collect();
            // Every car's static contacts at once with the whole capacity;
            // the sequential pass below reuses a result only where the
            // smaller capacity left to that car gives the same one.
            let full = crate::parallel::map(n, parallel, |i| {
                wanted[i].then(|| {
                    let mut cached = directions[i].clone();
                    let full = geometry[i].contacts_with_props(
                        &cars[i].track,
                        &cars[i].surfaces,
                        &bodies[i..=i],
                        remaining,
                        Some(&mut cached),
                    );
                    (full, cached)
                })
            });
            for (i, full) in full.into_iter().enumerate() {
                if out.len() >= remaining {
                    break;
                }
                let Some((full, cached)) = full else {
                    continue;
                };
                let room = remaining - out.len();
                let (fresh, cached) = if room == remaining
                    || crate::body_geometry::BodyGeometry::reusable_with(&full, room)
                {
                    (full, cached)
                } else {
                    let mut cached = directions[i].clone();
                    let fresh = geometry[i].contacts_with_props(
                        &cars[i].track,
                        &cars[i].surfaces,
                        &bodies[i..=i],
                        room,
                        Some(&mut cached),
                    );
                    (fresh, cached)
                };
                let fresh = match fresh {
                    Ok(fresh) => {
                        directions[i] = cached;
                        fresh
                    }
                    Err(error) => {
                        contact_failed[i] = Some(error);
                        continue;
                    }
                };
                let wheels = match &boxes[i] {
                    Some(boxes) => boxes
                        .with_props(&cars[i].track, &bodies[i], i, tokens[i], room.saturating_sub(fresh.len()))
                        .unwrap_or_else(|error| {
                            contact_failed[i] = Some(error);
                            Vec::new()
                        }),
                    None => Vec::new(),
                };
                let wheels = wheels.into_iter().map(|(c, prop)| (c, Some(prop)));
                let fresh: Vec<_> = fresh.into_iter().chain(wheels).collect();
                body_counts[i] += fresh.len();
                for (mut c, prop) in fresh {
                    c[1] = i as u32 + 1;
                    c[0x28 / 4] = tokens[i];
                    if let Some(prop) = prop {
                        prop_slots.push((wheel_contacts + out.len(), prop));
                    }
                    if let Some(prop) = prop
                        && props.is_some()
                    {
                        recorded.push((
                            wheel_contacts + out.len(),
                            crate::dynamic_props::PropContact {
                                contact: c,
                                prop,
                                body: i,
                            },
                        ));
                    }
                    out.push(c);
                }
            }
            body_contacts = out.len();
            drop(body_timer);
            let pairs_timer = crate::perf::Timer::start(crate::perf::Stage::CarPairs);
            // Each car's world hull is built once, when a pair first needs it,
            // and a pair query depends on the capacity only through
            // `capacity.min(PAIR)` (zero never reaches it). Both are pure, so
            // the hulls and then each car's row of pair queries run at once
            // beforehand with the full pair capacity; the pass below keeps the
            // original order, failures and capacities and takes a prepared
            // result exactly where the original would compute the same one.
            // A pair first needs car j's hull while j's failure state is still
            // the one at this point: only j's own build or j's own pairs,
            // which come later, can change it.
            const PAIR: usize = grid_world::MAX_CONTACTS_PER_COLLISION;
            // Cars whose reaches are apart have no contact: most of the field
            // needs neither a hull in the world nor its bounds. A car whose
            // pose is no good is near everyone and fails as before.
            // Every shape a car meets others with belongs in its reach.
            let open_wheels = boxes.iter().any(Option::is_some);
            let reaches: Vec<_> = (0..n)
                .map(|i| {
                    let hull = geometry[i].reach(&bodies[i])?;
                    if !open_wheels {
                        return Some(hull);
                    }
                    crate::wheel_boxes::reach(hull, geometry[i], boxes[i].as_ref(), &bodies[i])
                })
                .collect();
            let near = |i: usize, j: usize| match (&reaches[i], &reaches[j]) {
                (Some(a), Some(b)) => (0..3).all(|k| a[0][k] <= b[1][k] && b[0][k] <= a[1][k]),
                _ => true,
            };
            let built = crate::parallel::map(n, parallel, |j| {
                (contact_failed[j].is_none() && (0..j).any(|i| near(i, j))).then(|| {
                    geometry[j]
                        .hull_world_triangles(&bodies[j])
                        .map(|triangles| crate::body_geometry::WorldHull::car(&triangles))
                })
            });
            let rows = {
                let built = &built;
                crate::parallel::map(n, parallel, |i| {
                    (contact_failed[i].is_none() && remaining - out.len() >= PAIR).then(|| {
                        let placed = std::cell::OnceCell::new();
                        (0..n)
                            .map(|j| match &built[j] {
                                Some(Ok(hull)) if j > i && !ghost[i] && !ghost[j] && near(i, j) => {
                                    Some(geometry[i].car_contacts_hull_with(&bodies[i], &placed, hull, PAIR))
                                }
                                _ => None,
                            })
                            .collect::<Vec<_>>()
                    })
                })
            };
            let mut rows: Vec<Vec<Option<_>>> = rows
                .into_iter()
                .map(|row| row.unwrap_or_else(|| (0..n).map(|_| None).collect()))
                .collect();
            let mut needed = vec![false; n];
            for i in 0..n {
                for j in i + 1..n {
                    if out.len() >= remaining || contact_failed[i].is_some() {
                        break;
                    }
                    if contact_failed[j].is_some() || !near(i, j) {
                        continue;
                    }
                    if !needed[j] {
                        needed[j] = true;
                        if let Some(Err(error)) = &built[j] {
                            contact_failed[j] = Some(error.clone());
                            continue;
                        }
                    }
                    let Some(Ok(other)) = &built[j] else {
                        unreachable!("hulls are built for every car that can be met");
                    };
                    if ghost[i] || ghost[j] {
                        continue;
                    }
                    let room = remaining - out.len();
                    let pair = match rows[i][j].take() {
                        Some(prepared) if room >= PAIR => prepared,
                        _ => geometry[i].car_contacts_hull(&bodies[i], other, room),
                    };
                    let pair = match pair {
                        Ok(pair) => pair,
                        Err(error) => {
                            contact_failed[i] = Some(error);
                            break;
                        }
                    };
                    for hit in pair {
                        let mut c = [0; 32];
                        c[1] = i as u32 + 1;
                        c[2] = j as u32 + 1;
                        c[0xc / 4] = 0x01000000;
                        c[0x1c / 4] = u32::MAX;
                        c[0x20 / 4] = u32::MAX;
                        c[0x24 / 4] = 1;
                        c[0x28 / 4] = tokens[i];
                        c[0x2c / 4] = tokens[j];
                        c[0x38 / 4] = hit.penetration.to_bits();
                        c[0x3c / 4] = f32::MAX.to_bits();
                        c[0x50 / 4..0x60 / 4].copy_from_slice(&hit.point.map(f32::to_bits));
                        c[0x60 / 4..0x70 / 4].copy_from_slice(&hit.normal.map(f32::to_bits));
                        c[0x70 / 4] = (u32::from(hit.flipped) << 8) | (1 << 24);
                        out.push(c);
                        car_contacts += 1;
                        body_counts[i] += 1;
                        body_counts[j] += 1;
                    }
                    if boxes[i].is_none() && boxes[j].is_none() {
                        continue;
                    }
                    let side = |k: usize| crate::wheel_boxes::Side {
                        geometry: geometry[k],
                        boxes: boxes[k].as_ref(),
                        body: &bodies[k],
                        index: k,
                        token: tokens[k],
                    };
                    match crate::wheel_boxes::pair(side(i), side(j), remaining - out.len()) {
                        Ok(more) => {
                            car_contacts += more.len();
                            body_counts[i] += more.len();
                            body_counts[j] += more.len();
                            out.extend(more);
                        }
                        Err(error) => {
                            contact_failed[i] = Some(error);
                            break;
                        }
                    }
                }
            }
            drop(pairs_timer);
            let _pieces_timer = crate::perf::Timer::start(crate::perf::Stage::PieceContacts);
            piece_contacts = 0;
            if let Some(props) = props.filter(|p| p.has_bodies()) {
                let hulls: Vec<_> = (0..n)
                    .flat_map(|i| {
                        crate::dynamic_props::CarHull::parts(geometry[i], i, tokens[i])
                            .chain(crate::dynamic_props::CarHull::wheels(boxes[i].as_ref(), i, tokens[i]))
                    })
                    .collect();
                let more = props.contacts(
                    &cars[0].track,
                    &cars[0].surfaces,
                    bodies,
                    &hulls,
                    geometry[0].query(),
                    remaining - out.len(),
                    parallel,
                    &mut piece_directions,
                )?;
                piece_contacts = more.len();
                out.extend(more);
            }
            if let Some(started) = provider_started {
                provider_nanos += started.elapsed().as_nanos() as u64;
            }
            Ok(out)
        };
        let advance_started = crate::perf::enabled().then(std::time::Instant::now);
        // Only the cars nearest to the player give way; the others are rigid
        // to the solver and their dents come on top.
        let centers: Vec<[f32; 3]> = previous.groups.bodies[..n]
            .iter()
            .map(|b| std::array::from_fn(|k| f32::from_bits(b[0x1c0 / 4 + k])))
            .collect();
        for (registration, near) in registrations.iter_mut().zip(near_cars::give_way(self.player, &centers)) {
            if let Some(registration) = registration {
                registration.rigid = !near;
            }
        }
        let world = if registrations.iter().any(Option::is_some) {
            let mut owned: Vec<Option<&mut deformation_world::Registration>> =
                registrations.iter_mut().map(Option::as_mut).collect();
            // Prop pieces follow the cars and never deform.
            owned.resize_with(previous.groups.bodies.len(), || None);
            physical_world::advance_with_deformation_in(
                previous,
                wheel_contacts,
                &self.shapes,
                &mut provider,
                &mut owned,
            )?
        } else {
            physical_world::advance_with_geometry_provider_in(
                previous,
                wheel_contacts,
                &self.shapes,
                provider,
            )?
        };
        if let Some(started) = advance_started {
            let total = started.elapsed().as_nanos() as u64;
            crate::perf::add(
                crate::perf::Stage::WorldAdvance,
                total.saturating_sub(provider_nanos),
            );
        }
        let _commit_timer = crate::perf::Timer::start(crate::perf::Stage::Commit);
        let mut world = world;
        // Over-limit islands: frozen down to the limits (row 286), or solved
        // whole while parking is off (row 287).
        self.pool.islands_over_limit += (world.frozen_islands
            + world
                .visits
                .iter()
                .filter(|v| v.1 > grid_world::MAX_ISLAND_BODIES || v.2 > grid_world::MAX_ISLAND_CONTACTS)
                .count()) as u64;
        let mut shapes = None;
        let mut props_next = None;
        if let Some(current) = &self.props {
            let _prop_timer = crate::perf::Timer::start(crate::perf::Stage::PropCommit);
            let clone_timer = crate::perf::Timer::start(crate::perf::Stage::PropClone);
            let mut next = current.clone();
            drop(clone_timer);
            let detect_timer = crate::perf::Timer::start(crate::perf::Stage::PropDetect);
            next.detect(&world.groups.contacts, &recorded, &world.groups.bodies);
            next.break_ahead(
                &self.cars[0].track,
                geometry[0],
                &self.world.groups.bodies[0],
                &world.groups.bodies[0],
                DELTA,
            )?;
            drop(detect_timer);
            let clone_timer = crate::perf::Timer::start(crate::perf::Stage::PropClone);
            let mut changed = self.shapes.clone();
            drop(clone_timer);
            let detect_timer = crate::perf::Timer::start(crate::perf::Stage::PropDetect);
            next.hold_lost(&mut world.groups.bodies, self.cars[0].track.bounds()[1]);
            let hulls: Vec<_> = (geometry.iter().zip(&tokens).enumerate())
                .flat_map(|(i, (geometry, &token))| {
                    std::iter::once(crate::dynamic_props::CarHull { geometry, body: i, token, part: 0 })
                        .chain(crate::dynamic_props::CarHull::wheels(boxes[i].as_ref(), i, token))
                })
                .collect();
            next.release_from_cars(&world.groups.bodies, &hulls, DELTA)?;
            drop(detect_timer);
            let lift_timer = crate::perf::Timer::start(crate::perf::Stage::LiftSunk);
            next.lift_sunk(&self.cars[0].track, &mut world.groups.bodies, self.parallel)?;
            drop(lift_timer);
            let apply_timer = crate::perf::Timer::start(crate::perf::Stage::PropApply);
            let disabled = next.apply(&mut world, &mut changed, self.ticks + 1)?;
            drop(apply_timer);
            // 0x7C4830: the phantom posts after the step and the breaks.
            next.post_touches.clear();
            if !next.posts.is_empty() {
                let mut boxes = Vec::with_capacity(geometry.len());
                for (i, g) in geometry.iter().enumerate() {
                    let body = &world.groups.bodies[i];
                    let motion = std::array::from_fn(|k| {
                        f32::from_bits(body[0x1c0 / 4 + k]) - f32::from_bits(body[0x2a0 / 4 + k])
                    });
                    boxes.push(crate::dynamic_props::PostCar {
                        shape: g.car_box(body)?,
                        motion,
                    });
                }
                // The touched cars' 1e-6 contacts (0xA01910) are not sent yet.
                next.post_touches = next.update_posts(&mut world, &boxes)?;
            }
            if !disabled.is_empty() {
                shapes = Some(changed);
            }
            props_next = Some((next, disabled));
        }
        let active = wheel_contacts + body_contacts + car_contacts + piece_contacts;
        if crate::perf::enabled() {
            let bodies = &world.groups.bodies;
            // +0x400 = -1 asleep; parked bodies also carry byte +0x413.
            let asleep = bodies.iter().filter(|b| b[0x400 / 4] == u32::MAX).count();
            let parked = bodies
                .iter()
                .filter(|b| (b[0x410 / 4] >> 24) & 255 != 0)
                .count();
            crate::perf::world(
                bodies.len(),
                bodies.len() - n,
                [wheel_contacts, body_contacts, car_contacts, piece_contacts],
                [asleep, parked],
            );
        }
        for (i, error) in contact_failed.into_iter().enumerate() {
            if let Some(error) = error
                && failed[i].is_none()
            {
                failed[i] = Some(error);
                staged[i] = None;
            }
        }
        let events_timer = crate::perf::Timer::start(crate::perf::Stage::BodyEvents);
        // Each car's body events touch only its own staged state, registration
        // and damage RNG, so the cars run on the compute pool, one run of cars
        // per thread, and are joined in car order.
        type Job = (vehicle_manager::State, Option<deformation_world::Registration>);
        let jobs: Vec<std::sync::Mutex<Option<Job>>> = staged
            .iter_mut()
            .zip(registrations.iter_mut())
            .map(|(slot, registration)| {
                std::sync::Mutex::new(slot.take().map(|state| (state, registration.take())))
            })
            .collect();
        let runs = if self.parallel { crate::parallel::threads().min(n) } else { 1 };
        let per_run = n.div_ceil(runs.max(1));
        let events = {
            let (cars, bodies, tokens, jobs) = (&self.cars, &world.groups.bodies, &tokens, &jobs);
            let contacts = &world.groups.contacts[..active.min(world.groups.contacts.len())];
            let parameter = world.manager.parameters[0];
            crate::parallel::map(runs, runs > 1, |r| {
                (r * per_run..((r + 1) * per_run).min(n))
                    .map(|i| {
                        let (mut state, mut registration) =
                            jobs[i].lock().unwrap_or_else(|e| e.into_inner()).take()?;
                        // The registration's owner is moved into the car; the registration
                        // keeps an empty owner until the next vehicle stage moves the car's
                        // record back in (`deformation_world::Registration::owner`).
                        if let Some(registration) = &mut registration {
                            std::mem::swap(&mut state.owner.vehicle, &mut registration.owner);
                        }
                        state.owner.physical = bodies[i];
                        if let Some(parameters) = cars[i].body_events
                            && let Err(error) =
                                body_events(&mut state, parameters, contacts, tokens[i], parameter)
                        {
                            return Some(Err((error, registration)));
                        }
                        if registration.is_some() {
                            state
                                .frame
                                .body
                                .copy_from_slice(&state.owner.vehicle[..vehicle_force::BODY_WORDS]);
                        }
                        Some(Ok((state, registration)))
                    })
                    .collect::<Vec<_>>()
            })
        };
        for (i, event) in events.into_iter().flatten().enumerate() {
            match event {
                None => {}
                Some(Ok((state, registration))) => {
                    staged[i] = Some(state);
                    registrations[i] = registration;
                }
                Some(Err((error, registration))) => {
                    failed[i] = Some(error);
                    registrations[i] = registration;
                }
            }
        }
        drop(events_timer);
        // Lap timing per car, staged before any commit.
        let mut laps = Vec::with_capacity(n);
        for (i, car) in self.cars.iter().enumerate() {
            let timed = match (&staged[i], &car.lap_course, &car.lap) {
                (Some(state), Some(course), Some(lap)) => {
                    let position = std::array::from_fn(|k| {
                        f32::from_bits(state.owner.physical[0x1d0 / 4 + 12 + k])
                    });
                    #[cfg(test)]
                    let injected = self.fail_lap_timing == Some((i, self.ticks + 1));
                    #[cfg(not(test))]
                    let injected = false;
                    if injected {
                        Err(Error("injected lap-timing failure"))
                    } else {
                        lap.advance(course, position, (self.ticks + 1) as f64 * f64::from(DELTA))
                            .map(Some)
                    }
                }
                _ => Ok(None),
            };
            laps.push(timed.unwrap_or_else(|error| {
                failed[i] = Some(error);
                staged[i] = None;
                None
            }));
        }
        drop(geometry);
        // A failing car's body holds still and its staged results are dropped.
        let mut retiring = Vec::new();
        for i in 0..n {
            if staged[i].is_none() {
                let held = self.held(i);
                hold(&mut world.groups.bodies[i], &held);
                published[i] = None;
                registrations[i] = None;
                if let Some(error) = failed[i].take() {
                    retiring.push((i, error, held));
                }
            }
        }
        for (i, body) in published.into_iter().enumerate() {
            if let Some(body) = body {
                self.geometry[i] = Arc::new(body);
            }
        }
        for (i, ((state, cache), timed)) in staged.into_iter().zip(caches).zip(laps).enumerate() {
            let car = &mut self.cars[i];
            // A held car's clock still runs with the race.
            car.ticks += 1;
            car.lap_events.clear();
            let Some(mut state) = state else {
                continue;
            };
            if let Some(registration) = registrations[i].take() {
                if registration.rigid {
                    let before = &car.state.car.owner.vehicle;
                    if !before.same_rest(&state.owner.vehicle) {
                        car.rigid_dents.add(before, &state.owner.vehicle);
                    }
                }
                car.deformation_registration = Some(registration);
            }
            state.owner.vehicle.seal();
            self.spares.keep(i, std::mem::replace(&mut car.state.car, state));
            car.accumulate_dirt();
            car.step_heat();
            car.cache = cache;
            if let Some(timed) = timed {
                car.lap = Some(timed.state);
                car.lap_events = timed.events;
            }
        }
        self.newly_retired.clear();
        for (i, error, kinematics) in retiring {
            hold(&mut self.cars[i].state.car.owner.physical, &kinematics);
            self.retired[i] = Some(Retirement {
                tick: self.ticks + 1,
                error,
                kinematics,
            });
            self.newly_retired.push(i);
        }
        if let Some((next, switched)) = props_next {
            if !switched.is_empty() {
                let _disable_timer = crate::perf::Timer::start(crate::perf::Stage::PropDisable);
                for car in &mut self.cars {
                    crate::dynamic_props::PropWorld::switch(&mut car.track, &switched);
                }
            }
            self.props = Some(next);
        }
        if let Some(shapes) = shapes {
            self.shapes = shapes;
        }
        for ((car, cached), boxes) in self.cars.iter_mut().zip(directions).zip(boxes) {
            car.pair_directions = cached;
            car.wheel_boxes = boxes;
        }
        self.piece_directions = piece_directions;
        let pool_before = self.world.groups.contacts.len();
        self.world = world;
        self.ticks += 1;
        self.last_body_contacts = body_contacts;
        self.last_car_contacts = car_contacts;
        self.last_active = active;
        self.shown.clear();
        let former = self.props.as_ref().map_or(0, |p| {
            crate::dynamic_props::SLOTS_PER_PIECE * (p.pieces.len() + p.wheels.len())
        });
        let slots = self.world.groups.contacts.len();
        self.pool.peak = self.pool.peak.max(slots);
        self.pool.ticks_grown += u64::from(slots > pool_before.max(pool_slots(n) + former));
        self.obstructions = {
            let groups = &self.world.groups;
            let last = active.min(groups.contacts.len());
            let hits = &groups.contacts[wheel_contacts.min(last)..last];
            (0..n)
                .map(|i| {
                    let road = |t| self.cars[i].track.is_chunk_token(t);
                    obstruction_sum(hits, &groups.bodies, i, self.token(i), road)
                })
                .collect()
        };
        self.body_counts = body_counts;
        self.prop_slots = prop_slots;
        // Detached panels standing on an edge are turned over (AUTHORED).
        if let Some(props) = &self.props {
            let _settle_timer = crate::perf::Timer::start(crate::perf::Stage::PanelSettle);
            let track = &self.cars[0];
            if crate::loose_panel::settle(
                props,
                &mut self.world,
                |p| track.ground_below(p),
                &mut self.panel_tipping,
                DELTA,
            ) {
                // Waking relinks the active list; keep the cars' copies in step.
                for (j, car) in self.cars.iter_mut().enumerate() {
                    car.state.car.owner.physical[0x300 / 4] =
                        self.world.groups.bodies[j][0x300 / 4];
                }
            }
        }
        // Reset lines (0x7E4DF0) for every car still in the world: a car
        // crossing a final boundary is disqualified (0x5EBC90).
        self.reset_crossings.clear();
        if let Some(lines) = &self.reset_lines {
            for i in 0..n {
                if !self.takes_part(i) {
                    continue;
                }
                let p = self.cars[i].pose();
                if let Some(c) = self.reset_tracker.update(lines, i, [p[12], p[13], p[14]]) {
                    if c.reset.kind == crate::reset_line_crossing::Kind::FinalBoundary {
                        self.cars[i].disqualify();
                    }
                    self.reset_crossings.push(c);
                }
            }
        }
        // The loose-part rules of every car still in the world; a lost wheel
        // or a detached panel becomes a body of the shared world.
        let _parts_timer = crate::perf::Timer::start(crate::perf::Stage::LooseParts);
        for i in 0..n {
            if self.takes_part(i) {
                if let Some(props) = &mut self.props {
                    let groups = &mut self.world.groups;
                    let track = &self.cars[i].track;
                    props.rest_on_road(&mut groups.bodies, &mut groups.joints, i, |a, b| track.cut(a, b))?;
                }
                let impacts = self.impacts(i);
                let broken = (self.props.as_ref())
                    .map_or_else(Vec::new, |p| p.broken_hinges(&self.world.groups.joints, i));
                let shut = (self.props.as_ref())
                    .map_or_else(Vec::new, |p| p.shut_doors(&self.world.groups.bodies, i));
                let lost = self.cars[i].detach_wheels(&impacts, &broken, &shut);
                self.add_loose_wheels(i, lost)?;
                if let Some(props) = &self.props {
                    let owner = &self.cars[i].state.car.owner.vehicle;
                    props.follow_dents(&mut self.world.groups.joints, i, |points| {
                        crate::body_deformation::move_points(owner, points);
                    });
                    props.lift_lids(&mut self.world.groups.bodies, i, DELTA);
                }
            }
        }
        Ok(())
    }

    /// Diagnostics (grid-opponent-race GRID_LOSE_WHEEL): car `i` loses
    /// `wheel` now, with its debris body. False when it cannot (damage off,
    /// already lost, retired).
    pub fn force_wheel_loss(&mut self, i: usize, wheel: usize) -> Result<bool, Error> {
        if i >= self.cars.len() || self.retired[i].is_some() {
            return Ok(false);
        }
        let lost = self.cars[i].force_detach(wheel);
        self.add_loose_wheels(i, lost)?;
        Ok(lost.iter().any(|l| *l))
    }

    /// Diagnostics: car `i`'s body part `part` comes loose or off now, with
    /// its body. False when it cannot (no such part, already so, not in the race).
    pub fn force_part(
        &mut self,
        i: usize,
        part: &str,
        state: crate::loose_parts::State,
    ) -> Result<bool, Error> {
        if i >= self.cars.len() || !self.takes_part(i) || !self.cars[i].parts.force(part, state) {
            return Ok(false);
        }
        self.add_loose_wheels(i, [false; 4])?;
        Ok(true)
    }

    /// Add car `i`'s wheels `lost` this tick and its body parts detached this
    /// tick as bodies of the shared world.
    pub(crate) fn add_loose_wheels(&mut self, i: usize, lost: [bool; 4]) -> Result<(), Error> {
        let shut = std::mem::take(&mut self.cars[i].parts.pending_shut);
        if let Some(props) = self.props.as_mut().filter(|_| !shut.is_empty()) {
            for part in shut {
                props.latch(&mut self.world, i, part);
            }
            // Waking the car restarts its timer and may relink the chain.
            self.cars[i].state.car.owner.physical = self.world.groups.bodies[i];
            for (j, car) in self.cars.iter_mut().enumerate() {
                car.state.car.owner.physical[0x300 / 4] = self.world.groups.bodies[j][0x300 / 4];
            }
        }
        let spawns = self.cars[i].loose_wheels(lost, i)?;
        let hanging =
            self.cars[i].hanging_poses(self.props.as_ref(), &self.world.groups.bodies, i);
        let (loose, panels) = self.cars[i].loose_panels(&hanging)?;
        if spawns.is_empty() && loose.is_empty() && panels.is_empty() {
            return Ok(());
        }
        let props = self
            .props
            .get_or_insert_with(|| crate::dynamic_props::PropWorld::new(Default::default()));
        for (wheel, caliper, s) in spawns {
            let add = if caliper {
                crate::dynamic_props::PropWorld::add_caliper
            } else {
                crate::dynamic_props::PropWorld::add_wheel
            };
            add(
                props,
                &mut self.world,
                &mut self.shapes,
                i,
                wheel,
                s.spec,
                s.linear,
                s.angular,
            )?;
        }
        props.add_parts(&mut self.world, &mut self.shapes, i, loose, panels)?;
        // Appending relinks the chain tail; keep the cars' copies in step.
        for (j, car) in self.cars.iter_mut().enumerate() {
            car.state.car.owner.physical[0x300 / 4] = self.world.groups.bodies[j][0x300 / 4];
        }
        Ok(())
    }

    /// Held kinematics of car `i`: its retirement's, or the last committed
    /// world body with zero velocities.
    fn held(&self, i: usize) -> [u32; KINEMATIC_WORDS] {
        self.retired[i].as_ref().map_or_else(
            || held_kinematics(&self.world.groups.bodies[i]),
            |r| r.kinematics,
        )
    }
}

#[cfg(test)]
mod tests {

    use grid_math::SimMath;
    /// 0x4022F0: a broken barrier's 7000 kg rail blocks a car as a wall does,
    /// a 499 kg tyre bale, a formula car (550 kg) and anything moving do not;
    /// a contact without force adds nothing, and only the road is a floor.
    #[test]
    fn slow_heavy_bodies_and_static_geometry_are_obstructions() {
        let body = |mass: f32, speed: f32| {
            let mut b: super::contact_groups::Body = [0; 0x424 / 4];
            b[0x3f0 / 4] = mass.to_bits();
            b[0x220 / 4] = speed.to_bits();
            b
        };
        let contact = |a: u32, b: u32, token: u32, n: [f32; 3], impact: f32| {
            let mut c: super::contact_groups::Contact = [0; 0x80 / 4];
            (c[1], c[2], c[0x28 / 4], c[0x2c / 4]) = (a, b, 100, token);
            c[0x3c / 4] = impact.to_bits();
            c[0x60 / 4..0x6c / 4].copy_from_slice(&n.map(f32::to_bits));
            c
        };
        let sum = |c, other| super::obstruction_sum(&[c], &[body(1500., 0.), other], 0, 100, |t| t == 2);
        let (back, up) = ([0., 0., -1.], [0., 1., 0.]);
        let any = body(0., 0.);
        assert_eq!(sum(contact(1, 2, 7, back, 3.), body(7000., 0.)), [0., 0., -3.]);
        assert_eq!(sum(contact(1, 2, 7, back, 3.), body(7000., 2.)), [0.; 3]);
        assert_eq!(sum(contact(1, 2, 7, back, 3.), body(499., 0.)), [0.; 3]);
        assert_eq!(sum(contact(1, 2, 7, back, 3.), body(550., 0.)), [0.; 3]);
        assert_eq!(sum(contact(1, 2, 7, back, 0.), body(7000., 0.)), [0.; 3]);
        assert_eq!(sum(contact(1, 0, 9, back, 3.), any), [0., 0., -3.]);
        assert_eq!(sum(contact(1, 0, 9, up, 3.), any), [0., 3., 0.]);
        assert_eq!(sum(contact(1, 0, 2, up, 3.), any), [0.; 3]);
        assert_eq!(sum(contact(1, 0, 2, back, 3.), any), [0., 0., -3.]);
        // The car as the second body: the normal turns round.
        let mut c = contact(2, 1, 0, back, 3.);
        (c[0x28 / 4], c[0x2c / 4]) = (7, 100);
        assert_eq!(sum(c, body(7000., 0.)), [0., 0., 3.]);
    }

    use super::*;

    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn wheel_records_are_rear_left_rear_right_front_left_front_right() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let car = Runtime::lacetti(Path::new(&root), "slot_00", 200679).unwrap();
        let anchors: Vec<[f32; 3]> = car.wheels().iter().map(|w| w.anchor).collect();
        eprintln!("wheel_anchors={anchors:?}");
        // Car frame: +X is the car's left (positive steering turns toward it), +Z forward.
        for (i, (left, front)) in [(true, false), (false, false), (true, true), (false, true)]
            .into_iter()
            .enumerate()
        {
            assert_eq!(anchors[i][0] > 0., left, "wheel {i} side");
            assert_eq!(anchors[i][2] > 0., front, "wheel {i} axle");
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn mixed_field_bmw_equals_its_single_runtime_until_contact() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let (lac, bmw) = (Car::default(), Car::new(crate::car::BMW).unwrap());
                let mut multi = MultiRuntime::load_deforming_on(
                    root,
                    &Route::default(),
                    &[("slot_00", &lac), ("slot_01", &bmw)],
                    &table,
                    events,
                    None,
                )
                .unwrap();
                assert_eq!(multi.cars[0].car(), &lac);
                assert_eq!(multi.cars[1].car(), &bmw);
                // Each car keeps its own wheel geometry. Both CSVs give the
                // same mass and inertia (docs/BODY_PARAMETERS.md).
                let anchors = |c: &Runtime| -> Vec<[f32; 3]> {
                    c.wheels().iter().map(|w| w.anchor).collect()
                };
                assert_ne!(anchors(&multi.cars[0]), anchors(&multi.cars[1]));
                assert_eq!(
                    multi.world.manager.properties[0],
                    multi.world.manager.properties[1]
                );
                for (i, a) in anchors(&multi.cars[1]).iter().enumerate() {
                    assert_eq!(a[0] > 0., i % 2 == 0, "BMW wheel {i} side");
                    assert_eq!(a[2] > 0., i >= 2, "BMW wheel {i} axle");
                }
                // Car 1 (BMW) drives, car 0 idles: car 1 equals its single runtime.
                let mut single =
                    Runtime::load(root, &Route::default(), &bmw, "slot_01", 200680).unwrap();
                let geometry = single.prepare_body_geometry(root, &table).unwrap();
                single.body_events = events;
                single.enable_lap_timing(root).unwrap();
                let drive = Controls {
                    throttle: 1.,
                    ..Default::default()
                };
                for _ in 0..200 {
                    single.tick_with_body_geometry(drive, &geometry).unwrap();
                    multi.tick(&[Controls::default(), drive]).unwrap();
                    assert_eq!(
                        single.state.car.owner.physical[0x1d0 / 4..0x230 / 4],
                        multi.cars[1].state.car.owner.physical[0x1d0 / 4..0x230 / 4]
                    );
                }
                let v = single.velocity();
                assert!(v[0] * v[0] + v[2] * v[2] > 8. * 8., "BMW launch {v:?}");
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// A civilian car off the road changes nothing for the others; on the
    /// road it is a car like any other, also after a long time away.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn a_car_off_the_road_meets_nobody_and_comes_back() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events =
                    Some(crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS")).unwrap());
                let car = Car::default();
                let mut multi = MultiRuntime::load_with_traffic(
                    root,
                    &Route::default(),
                    &[("slot_00", &car), ("slot_00", &car)],
                    1,
                    &table,
                    events,
                    None,
                )
                .unwrap();
                assert_eq!(multi.traffic(), 1..2);
                assert!(multi.hidden(1) && !multi.hidden(0));
                let mut single = Runtime::lacetti(root, "slot_00", 200679).unwrap();
                let geometry = single.prepare_body_geometry(root, &table).unwrap();
                single.body_events = events;
                single.enable_lap_timing(root).unwrap();
                let drive = Controls { throttle: 1., ..Default::default() };
                for _ in 0..100 {
                    single.tick_with_body_geometry(drive, &geometry).unwrap();
                    multi.tick(&[drive, Controls::default()]).unwrap();
                }
                assert_eq!(single.state.car.owner.vehicle, multi.cars[0].state.car.owner.vehicle);
                let ahead = |multi: &MultiRuntime, metres: f32| {
                    let p = multi.cars[0].pose();
                    let f = [p[8], p[9], p[10]];
                    (std::array::from_fn::<f32, 3, _>(|k| p[12 + k] + f[k] * metres), f)
                };
                let (point, heading) = ahead(&multi, 10.);
                multi.enter(1, point, heading).unwrap();
                let start = multi.cars[1].pose();
                let mut contacts = 0;
                for _ in 0..200 {
                    multi.tick(&[drive, Controls::default()]).unwrap();
                    contacts += multi.last_car_contacts;
                }
                let p = multi.cars[1].pose();
                eprintln!("pushed from {:?} to {:?}, car 0 {:?} {:?}, contacts {contacts}, retired {:?} {:?}", &start[12..15], &p[12..15],
                    &multi.cars[0].pose()[12..15], multi.cars[0].velocity(), multi.retirement(0).map(|r| r.error.0), multi.retirement(1).map(|r| r.error.0));
                assert!(contacts > 0, "the car on the road is hit");
                assert!((p[12] - start[12]).sim_hypot(p[14] - start[14]) > 1., "and pushed");
                // A hanging bonnet goes with it, a mirror that came off stays.
                use crate::loose_parts::State;
                assert!(multi.force_part(1, "bonnet", State::Loose).unwrap());
                assert!(multi.force_part(1, "wing_mirror_l", State::Detached).unwrap());
                multi.tick(&[drive, Controls::default()]).unwrap();
                assert!(multi.dynamic_props().unwrap().hanging(1, "bonnet").is_some());
                multi.leave(1).unwrap();
                assert!(multi.dynamic_props().unwrap().hanging(1, "bonnet").is_none());
                assert_eq!(multi.cars[1].parts.state("bonnet"), Some(State::Attached));
                assert_eq!(multi.cars[1].parts.state("wing_mirror_l"), Some(State::Detached));
                let mirror = multi.panels().into_iter().find(|p| p.car == 1 && p.part == "wing_mirror_l").unwrap();
                let at = crate::dynamic_props::body_pose(&multi.bodies()[mirror.body])[3];
                assert!(at[0] < 40_000., "the mirror still lies there {at:?}");
                let brake = Controls { brake: 1., ..Default::default() };
                for _ in 0..900 {
                    multi.tick(&[brake, Controls::default()]).unwrap();
                    assert_eq!(multi.last_car_contacts, 0);
                }
                assert!(multi.cars[1].pose()[12] > 40_000., "it stays away");
                let (point, heading) = ahead(&multi, 10.);
                multi.enter(1, point, heading).unwrap();
                for _ in 0..200 {
                    multi.tick(&[brake, drive]).unwrap();
                }
                let v = multi.cars[1].velocity();
                assert!(v[0].sim_hypot(v[2]) > 5., "it drives again {v:?}");
                multi.reset();
                assert!(multi.hidden(1));
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn shared_world_is_independent_until_contact_and_pushes_on_contact() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                // Car 0 drives, car 1 idles beside it: car 0 equals the single runtime.
                let mut multi =
                    MultiRuntime::lacetti(root, &["slot_00", "slot_01"], &table, events).unwrap();
                let mut single = Runtime::lacetti(root, "slot_00", 200679).unwrap();
                let geometry = single.prepare_body_geometry(root, &table).unwrap();
                single.body_events = events;
                single.enable_lap_timing(root).unwrap();
                let drive = Controls {
                    throttle: 1.,
                    ..Default::default()
                };
                for _ in 0..200 {
                    single.tick_with_body_geometry(drive, &geometry).unwrap();
                    multi.tick(&[drive, Controls::default()]).unwrap();
                    assert_eq!(
                        single.state.car.owner.physical[0x1d0 / 4..0x230 / 4],
                        multi.cars[0].state.car.owner.physical[0x1d0 / 4..0x230 / 4]
                    );
                    assert_eq!(
                        single.state.car.owner.vehicle,
                        multi.cars[0].state.car.owner.vehicle
                    );
                }
                // Car 1 steers into idle car 0: coupled contacts move car 0.
                multi.reset();
                let start = multi.cars[0].pose();
                let mut contacts = 0;
                for _ in 0..200 {
                    multi
                        .tick(&[
                            Controls::default(),
                            Controls {
                                throttle: 1.,
                                steering: 0.6,
                                ..Default::default()
                            },
                        ])
                        .unwrap();
                    contacts += multi.last_car_contacts;
                }
                let end = multi.cars[0].pose();
                let moved = ((end[12] - start[12]).powi(2) + (end[14] - start[14]).powi(2)).sqrt();
                eprintln!("shared_world car_contacts={contacts} car0_moved={moved}");
                assert!(contacts > 0 && moved > 0.5);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
    fn shared_world_deformation_matches_single_car_and_survives_contact() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let deformation =
                    crate::deformation_parameters::read(&read("GRID_DEFORMATION_PARAMETERS"))
                        .unwrap();
                // One deforming car in the shared world equals the single runtime,
                // including a barrier impact with dents (same scenario as the
                // single-car callback test).
                let mut multi = MultiRuntime::lacetti_deforming(
                    root,
                    &["slot_00"],
                    &table,
                    events,
                    Some(deformation.clone()),
                )
                .unwrap();
                let mut single = Runtime::lacetti(root, "slot_00", 200679).unwrap();
                let mut geometry = single.prepare_body_geometry(root, &table).unwrap();
                single.enable_deformation(root, &mut geometry).unwrap();
                single.body_events = events;
                single
                    .register_deformation_callbacks(deformation.0, deformation.1.clone(), 1)
                    .unwrap();
                single.enable_lap_timing(root).unwrap();
                let pristine = single.state.car.owner.vehicle[0x4880 / 4..0xc580 / 4].to_vec();
                let drive = Controls {
                    throttle: 1.,
                    steering: 0.25,
                    ..Default::default()
                };
                for _ in 0..600 {
                    single
                        .tick_with_deforming_body_geometry(drive, &mut geometry)
                        .unwrap();
                    multi.tick(&[drive]).unwrap();
                    assert_eq!(
                        single.state.car.owner.physical, multi.cars[0].state.car.owner.physical,
                        "tick {}",
                        single.ticks
                    );
                    assert_eq!(
                        single.state.car.owner.vehicle,
                        multi.cars[0].state.car.owner.vehicle
                    );
                }
                let a = single.deformation_registration.as_ref().unwrap();
                let b = multi.cars[0].deformation_registration.as_ref().unwrap();
                assert_eq!(
                    (a.random_seed, a.bulk_calls, a.records),
                    (b.random_seed, b.bulk_calls, b.records)
                );
                assert!(a.bulk_calls > 0);
                assert_ne!(
                    multi.cars[0].state.car.owner.vehicle[0x4880 / 4..0xc580 / 4],
                    pristine[..]
                );
                // Two deforming cars: car 1 rams idle car 0 (several-car group,
                // no deformation phases), then both keep driving without failure.
                let mut multi = MultiRuntime::lacetti_deforming(
                    root,
                    &["slot_00", "slot_01"],
                    &table,
                    events,
                    Some(deformation),
                )
                .unwrap();
                let pristine = multi.cars[0].state.car.owner.vehicle[0x4880 / 4..0xc580 / 4].to_vec();
                let mut contacts = 0;
                let mut rammed_dent_tick = None;
                // Row 25: the struck car gets its own body events for the car
                // contact (9EF360 runs for both sides, A727A0/A726B0).
                // Its damage RNG moves only above the collision-damage
                // threshold, so the test prints it rather than requiring it.
                let rng = |m: &MultiRuntime, i: usize| m.cars[i].state.car.owner.damage_random_state;
                let start_rng = [rng(&multi, 0), rng(&multi, 1)];
                let (mut rammed_impact_tick, mut rng_moved) = (None, [false; 2]);
                let mut rammed_peak = 0f32;
                for tick in 0..600 {
                    if rammed_dent_tick.is_none()
                        && tick < 200
                        && multi.cars[0].state.car.owner.vehicle[0x4880 / 4..0xc580 / 4] != pristine[..]
                    {
                        rammed_dent_tick = Some(tick);
                    }
                    let ram = Controls {
                        throttle: 1.,
                        steering: if tick < 200 { 0.6 } else { 0.25 },
                        ..Default::default()
                    };
                    let first = if tick < 200 {
                        Controls::default()
                    } else {
                        drive
                    };
                    multi
                        .tick(&[first, ram])
                        .unwrap_or_else(|e| panic!("two-car tick {}: {e}", tick + 1));
                    contacts += multi.last_car_contacts;
                    if tick < 200 {
                        for (impact, with) in multi.contact_impacts(0) {
                            if with == Contacted::Car(1) && impact.impact > 0. {
                                rammed_impact_tick.get_or_insert(tick);
                                rammed_peak = rammed_peak.max(impact.impact);
                            }
                        }
                        for (i, moved) in rng_moved.iter_mut().enumerate() {
                            *moved |= rng(&multi, i) != start_rng[i];
                        }
                    }
                }
                let calls: Vec<u64> = multi
                    .cars
                    .iter()
                    .map(|c| c.deformation_registration.as_ref().unwrap().bulk_calls)
                    .collect();
                let seeds: Vec<u32> = multi
                    .cars
                    .iter()
                    .map(|c| c.deformation_registration.as_ref().unwrap().random_seed)
                    .collect();
                eprintln!(
                    "shared_world_deformation car_contacts={contacts} bulk_calls={calls:?} rammed_idle_car_dented_at={rammed_dent_tick:?} rammed_car_impact_at={rammed_impact_tick:?} rammed_peak_impact={rammed_peak} damage_rng_moved={rng_moved:?} damage_flags_b13_b14={:?} toggle={}",
                    multi.cars.iter().map(|c| [c.state.car.owner.vehicle[0xb13 / 4].to_le_bytes()[3], c.state.car.owner.vehicle[0xb14 / 4].to_le_bytes()[0]]).collect::<Vec<_>>(),
                    multi.cars[0].deformation_registration.as_ref().unwrap().owner_toggle
                );
                assert!(contacts > 0);
                // The idle car is touched only by the other car before tick 200.
                assert!(rammed_dent_tick.is_some());
                // ... and receives a solved car-contact impact: the records
                // its own body-event loop dispatches.
                assert!(rammed_impact_tick.is_some());
                assert_eq!(seeds[0], seeds[1]);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// Restart Race (grid-app pause menu, R): broken props are gone, the
    /// intact boxes are armed again and the world replays a fresh one.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn reset_restores_intact_props_and_replays_a_fresh_world() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let load = || {
                    let mut multi =
                        MultiRuntime::lacetti(root, &["slot_00", "slot_01"], &table, events)
                            .unwrap();
                    multi.enable_dynamic_props(root).unwrap();
                    multi
                };
                let hash = |multi: &MultiRuntime| {
                    multi
                        .bodies()
                        .iter()
                        .flatten()
                        .chain(multi.cars.iter().flat_map(|c| &c.state.car.owner.vehicle))
                        .fold(0xcbf29ce484222325u64, |h, &w| {
                            (h ^ u64::from(w)).wrapping_mul(0x100000001b3)
                        })
                };
                let drive = [Controls {
                    throttle: 0.6,
                    ..Default::default()
                }; 2];
                let mut multi = load();
                let (start, bodies) = (hash(&multi), multi.bodies().len());
                let props = multi.props.as_mut().unwrap();
                let stacks: Vec<usize> = (props.catalog.breakables.iter().enumerate())
                    .filter(|(_, b)| b.template.starts_with("tyrestack"))
                    .map(|(i, _)| i)
                    .take(2)
                    .collect();
                for &b in &stacks {
                    props.queue_break(b);
                }
                for _ in 0..200 {
                    multi.tick(&drive).unwrap();
                }
                let props = multi.dynamic_props().unwrap();
                assert_eq!(props.events.len(), stacks.len());
                assert!(multi.bodies().len() > bodies);
                multi.reset();
                let props = multi.dynamic_props().unwrap();
                assert!(props.events.is_empty() && props.pieces.is_empty());
                assert_eq!(multi.bodies().len(), bodies);
                assert_eq!(hash(&multi), start);
                let mut fresh = load();
                for _ in 0..200 {
                    multi.tick(&drive).unwrap();
                    fresh.tick(&drive).unwrap();
                }
                assert_eq!(hash(&multi), hash(&fresh));
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// F484: a broken Donington tyre wall's six blocks stay joined by their
    /// seven springs (cDeformableRubber*, unbreakable) and settle; joined
    /// blocks do not collide with each other (dontCollideWithAny).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn a_broken_tyre_wall_stays_joined_and_settles() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let mut multi = MultiRuntime::lacetti(root, &["slot_00"], &table, events).unwrap();
                multi.enable_dynamic_props(root).unwrap();
                let props = multi.props.as_mut().unwrap();
                let wall = (props.catalog.breakables.iter())
                    .position(|b| b.template == "tyre_wall.max")
                    .unwrap();
                props.queue_break(wall);
                let drive = [Controls::default(); 1];
                multi.tick(&drive).unwrap();
                let pose = |multi: &MultiRuntime, body: usize| {
                    crate::dynamic_props::body_pose(&multi.bodies()[body])[3]
                };
                let distance = |a: [f32; 4], b: [f32; 4]| {
                    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
                };
                let joints = multi.dynamic_props().unwrap().joints.clone();
                assert_eq!(joints.len(), 7);
                assert_eq!(multi.world.groups.joints.len(), 7);
                let rest: Vec<f32> = joints
                    .iter()
                    .map(|j| distance(pose(&multi, j.a), pose(&multi, j.b.unwrap())))
                    .collect();
                // 15 s: since F783 the loose tyres carry their shapes' own scale
                // in their dimensions on unit bodies (0x7C6350), and the last ones
                // topple off the blocks after about 13 s (5 s before).
                for _ in 0..900 {
                    multi.tick(&drive).unwrap();
                }
                let props = multi.dynamic_props().unwrap();
                assert_eq!(props.pieces.len(), 22);
                for (j, rest) in props.joints.iter().zip(&rest) {
                    assert!(!j.broken);
                    let now = distance(pose(&multi, j.a), pose(&multi, j.b.unwrap()));
                    eprintln!("tyre_wall joint {:?} rest={rest:.3} now={now:.3}", (j.a, j.b));
                    assert!((now - rest).abs() < 0.3, "{j:?} {rest} {now}");
                }
                for piece in &props.pieces {
                    let spawn =
                        props.catalog.breakables[piece.breakable].pieces[piece.spec].pose[3];
                    let now = pose(&multi, piece.body);
                    assert!(now.iter().all(|v| v.is_finite()));
                    assert!((now[1] - spawn[1]).abs() < 1.5, "{piece:?} {spawn:?} {now:?}");
                    // Settled: no piece still moving fast after 15 seconds.
                    let v = &multi.bodies()[piece.body][0x220 / 4..0x22c / 4];
                    let speed = v.iter().map(|&w| f32::from_bits(w).powi(2)).sum::<f32>().sqrt();
                    assert!(speed < 1., "{piece:?} {speed}");
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// A broken Spa or Long Beach tyre wall: the back row of three blocks is
    /// static (`infMass`, 0x7CDCD0), so its two back-to-back constraints have
    /// a static A (0x7CC1E0 hands A as 0) and make no joint; the front blocks
    /// hang on the back row's fixed objects (0x7B7EE0 swap, 0xA7D3C0) and
    /// each other (cDeformableTyreWall*, unbreakable, no fixed-object
    /// contacts), stay near their places and settle with the loose tyres
    /// (speed and spin; a front block without +0x416 is not lifted out of
    /// the road, F817).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn a_broken_tyre_wall_with_a_static_back_row_hangs_on_it_and_settles() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = || {
                    Some(
                        crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                            .unwrap(),
                    )
                };
                for (path, template) in [
                    (crate::route::SPA, "tyrewall_a_red.max"),
                    (crate::route::SPA, "tyrewall_a_white.max"),
                    (crate::route::LONG_BEACH, "tyrewall_single_blue.max"),
                    (crate::route::LONG_BEACH, "tyrewall_white.max"),
                ] {
                    let route = Route::new(path).unwrap();
                    let mut multi =
                        MultiRuntime::lacetti_on(root, &route, &["slot_00"], &table, events())
                            .unwrap();
                    multi.enable_dynamic_props(root).unwrap();
                    let props = multi.props.as_mut().unwrap();
                    let wall = (props.catalog.breakables.iter())
                        .position(|b| b.template == template)
                        .unwrap_or_else(|| panic!("{path} {template} not breakable"));
                    let entry = &props.catalog.breakables[wall];
                    assert_eq!(entry.static_pieces.iter().filter(|s| **s).count(), 3);
                    assert_eq!(entry.joints.len(), 7);
                    // The back row's shapes: three route boxes, off until the break.
                    assert_eq!(entry.damaged.len(), 3);
                    let dynamic = entry.pieces.len() - 3;
                    props.queue_break(wall);
                    let drive = [Controls::default(); 1];
                    multi.tick(&drive).unwrap();
                    let props = multi.dynamic_props().unwrap();
                    assert_eq!(props.pieces.len(), dynamic);
                    assert_eq!(props.joints.len(), 5, "{template}");
                    assert_eq!(props.joints.iter().filter(|j| j.b.is_none()).count(), 3);
                    for _ in 0..900 {
                        multi.tick(&drive).unwrap();
                    }
                    let props = multi.dynamic_props().unwrap();
                    assert!(props.joints.iter().all(|j| !j.broken));
                    let mut fastest = 0f32;
                    let mut furthest = 0f32;
                    for piece in &props.pieces {
                        let spawn =
                            props.catalog.breakables[piece.breakable].pieces[piece.spec].pose[3];
                        let now = crate::dynamic_props::body_pose(&multi.bodies()[piece.body])[3];
                        assert!(now.iter().all(|v| v.is_finite()));
                        assert!((now[1] - spawn[1]).abs() < 1.5, "{template} {piece:?} {spawn:?} {now:?}");
                        let v = &multi.bodies()[piece.body][0x220 / 4..0x22c / 4];
                        let speed =
                            v.iter().map(|&w| f32::from_bits(w).powi(2)).sum::<f32>().sqrt();
                        fastest = fastest.max(speed);
                        let moved = ((now[0] - spawn[0]).powi(2) + (now[2] - spawn[2]).powi(2)).sqrt();
                        furthest = furthest.max(moved);
                        let w = &multi.bodies()[piece.body][0x210 / 4..0x21c / 4];
                        let spin = w.iter().map(|&x| f32::from_bits(x).powi(2)).sum::<f32>().sqrt();
                        fastest = fastest.max(spin);
                    }
                    eprintln!("{template}: pieces={dynamic} fastest={fastest:.3} furthest={furthest:.3}");
                    assert!(fastest < 0.1, "{template} {fastest}");
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// An armco section in the middle of a chain breaks its two linked
    /// neighbours too (0x7D5540); the rails hang between the posts and the
    /// world and stay near their places.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn a_broken_armco_breaks_its_neighbours_and_hangs_together() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let mut multi = MultiRuntime::lacetti(root, &["slot_00"], &table, events).unwrap();
                multi.enable_dynamic_props(root).unwrap();
                let props = multi.props.as_mut().unwrap();
                let all = &props.catalog.breakables;
                // A section that holds a link and is itself linked to.
                let x = (0..all.len())
                    .find(|&i| {
                        all[i].template.starts_with("armco")
                            && !all[i].links.is_empty()
                            && all.iter().any(|h| h.links.iter().any(|l| l.primary == i))
                    })
                    .unwrap();
                props.queue_break(x);
                let drive = [Controls::default(); 1];
                multi.tick(&drive).unwrap();
                let props = multi.dynamic_props().unwrap();
                let broken = props.broken.iter().filter(|b| **b).count();
                eprintln!(
                    "armco {x}: broken={broken} pieces={} statics={:?} joints={:?}",
                    props.pieces.len(),
                    props.statics,
                    props.joints
                );
                assert_eq!(broken, 3);
                // The middle section's post is dynamic and joined to the
                // holder's last rail; the outer posts are still static.
                assert!(!props.statics.iter().any(|s| s.0 == x));
                assert_eq!(props.statics.len(), 1);
                // Only the post left standing collides as a route box, and it
                // is still reported (drawn) at its place.
                let &(section, post) = props.statics.iter().next().unwrap();
                let standing = props.catalog.breakables[section].standing[post].clone();
                let pose = props.catalog.breakables[section].pieces[post].pose;
                let loosened = props.catalog.breakables[x].standing[post].clone();
                assert!(!standing.is_empty() && !loosened.is_empty());
                assert!(props.poses(multi.bodies()).contains(&(section, post, pose)));
                let on = |multi: &MultiRuntime, k: usize| multi.cars[0].track().props().unwrap().enabled[k];
                assert!(standing.iter().all(|&k| on(&multi, k)));
                assert!(!loosened.iter().any(|&k| on(&multi, k)));
                for _ in 0..300 {
                    multi.tick(&drive).unwrap();
                }
                let props = multi.dynamic_props().unwrap();
                for piece in &props.pieces {
                    let spawn =
                        props.catalog.breakables[piece.breakable].pieces[piece.spec].pose[3];
                    let now = crate::dynamic_props::body_pose(&multi.bodies()[piece.body])[3];
                    assert!(now.iter().all(|v| v.is_finite()));
                    let moved = ((now[0] - spawn[0]).powi(2)
                        + (now[1] - spawn[1]).powi(2)
                        + (now[2] - spawn[2]).powi(2))
                    .sqrt();
                    eprintln!("{piece:?} moved {moved:.3}");
                    assert!(moved < 1.5, "{piece:?} {spawn:?} {now:?}");
                }
                // A car over the standing post touches it.
                let at = std::array::from_fn(|k| pose[3][k]);
                multi.place_at_rest(0, at, [0., 0., 1.]).unwrap();
                let mut touched = false;
                for _ in 0..30 {
                    multi.tick(&drive).unwrap();
                    let hits = &multi.dynamic_props().unwrap().hits;
                    touched |= hits.iter().any(|h| standing.contains(&h.prop));
                }
                assert!(touched);
                // A restart puts the section back and the post's boxes off.
                let mut props = multi.props.take().unwrap();
                props.reset(&mut [&mut multi.cars[0].track]).unwrap();
                assert!(!standing.iter().any(|&k| on(&multi, k)));
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// A broken close-drift flag's pole is a phantom post: a car beside it
    /// pushes it aside about its pivot (0x7BD240), the pole keeps zero
    /// velocity and the car is reported as touching it.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn a_car_beside_a_broken_drift_flag_pushes_its_pole_aside() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let route = Route::new("tracks/europe/jarama/route_0").unwrap().with_drift_flags();
                let mut multi =
                    MultiRuntime::lacetti_on(root, &route, &["slot_00"], &table, events).unwrap();
                multi.enable_dynamic_props(root).unwrap();
                let props = multi.props.as_mut().unwrap();
                let flag = (props.catalog.breakables.iter())
                    .position(|b| b.template == "close_drift_flag.max")
                    .unwrap();
                props.queue_break(flag);
                let drive = [Controls::default(); 1];
                multi.tick(&drive).unwrap();
                let props = multi.dynamic_props().unwrap();
                assert_eq!(props.posts.len(), 1);
                let post = props.posts[0].clone();
                let pivot = post.post.pivot;
                eprintln!("post {post:?}");
                // Standing on its spring, about upright.
                assert!(post.post.direction[1] > 0.99, "{post:?}");
                assert!(props.post_touches.is_empty());
                // The car beside the pole, its side box over it.
                multi.place_at_rest(0, [pivot[0] + 0.7, pivot[1], pivot[2]], [0., 0., 1.]).unwrap();
                multi.tick(&drive).unwrap();
                let props = multi.dynamic_props().unwrap();
                let after = &props.posts[0];
                eprintln!("after {after:?} touches {:?}", props.post_touches);
                assert_eq!(props.post_touches, [0]);
                assert!(multi.touched_post(0));
                assert!(after.post.direction[1] < post.post.direction[1], "{after:?}");
                // Turned about the pivot: the pivot stays, the pole's centre is
                // still half the pole away from it.
                for (now, was) in after.post.pivot.iter().zip(&pivot).take(3) {
                    assert!((now - was).abs() < 1e-3, "{after:?}");
                }
                assert!((after.post.length - post.post.length).abs() < 1e-3, "{after:?}");
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// Career run 13 (Le Mans, F512): a car crashing into a yellow tyre wall
    /// broke it and its linked neighbours into 68 pieces, and two ticks later
    /// one piece's angular correction passed the port's old 64 rad bound
    /// (lifted; the original has none). A Lacetti driven into the same wall
    /// from either side breaks it and the field keeps stepping; these runs
    /// stay below 3 rad, so the bound itself is tested in `physical_pose`.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn a_le_mans_tyre_wall_broken_around_a_car_keeps_stepping() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let route = Route::new("tracks/europe/le_mans/route_0").unwrap();
                let mut multi =
                    MultiRuntime::lacetti_on(root, &route, &["slot_00", "slot_01"], &table, events)
                        .unwrap();
                multi.enable_dynamic_props(root).unwrap();
                let props = multi.props.as_mut().unwrap();
                let wall = le_mans_wall(&props.catalog);
                let entry = &props.catalog.breakables[wall];
                assert_eq!(entry.template, "tyrewall_yellow.max");
                eprintln!("pieces {} joints {}", entry.pieces.len(), entry.joints.len());
                let at = entry.placement;
                let (x, z) = ([at[0], at[1], at[2]], [at[8], at[9], at[10]]);
                // Into the wall from either side, at speed, across its length.
                for (side, along) in [(1f32, 0f32), (-1., 0.), (1., 1.5), (-1., -1.5), (1., 3.), (-1., 3.)] {
                    multi.reset();
                    let start: [f32; 3] =
                        std::array::from_fn(|k| [at[12], at[13], at[14]][k] + side * 40. * z[k] + along * x[k]);
                    let heading = z.map(|v| -side * v);
                    multi.place_at_rest(0, start, heading).unwrap();
                    eprintln!("VARIANT side={side} along={along}");
                    let mut drive = [Controls::default(); 2];
                    drive[0].throttle = 1.;
                    for tick in 0..420 {
                        if let Err(e) = multi.tick(&drive) {
                            panic!("side {side} along {along} tick {tick}: {}", e.0);
                        }
                    }
                    let props = multi.dynamic_props().unwrap();
                    eprintln!("VARIANT broken={} pieces={}", props.broken.iter().filter(|b| **b).count(), props.pieces.len());
                }
                let props = multi.dynamic_props().unwrap();
                eprintln!("pieces {}", props.pieces.len());
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// Restart Race places the field again from the same formation stream
    /// (row 279, START_FORMATION.md section 8): the reset handler 0x65B2C0
    /// calls place_field 0x916F20 on the race's grid manager, whose
    /// Mersenne Twister was seeded once, so each restart takes the next draws.
    /// Shibuya's 2.0 m slots leave a Lacetti room; Donington's do not, and a
    /// restart there keeps every pose.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn restart_places_the_field_again_continuing_the_formation_stream() {
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = || {
                    Some(crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS")).unwrap())
                };
                let slots = ["slot_00", "slot_01", "slot_02"];
                for (path, room) in [(crate::route::SHIBUYA, true), (crate::route::DONINGTON, false)] {
                    let route = Route::new(path).unwrap();
                    let mut multi = MultiRuntime::lacetti_on(root, &route, &slots, &table, events()).unwrap();
                    let start: Vec<[f32; 16]> = multi.cars.iter().map(Runtime::pose).collect();
                    // The stream as the load and each restart consume it.
                    let mut stream = Formation::default();
                    let mut laterals = |multi: &MultiRuntime| -> Vec<f32> {
                        (multi.cars.iter())
                            .map(|car| {
                                (stream.draw(&car.grid_slot.marker(), car.hull.max[0]).unwrap()).unwrap_or(0.)
                            })
                            .collect()
                    };
                    let mut previous = (start.clone(), laterals(&multi));
                    for restart in 1..=2 {
                        multi.reset();
                        multi.regrid().unwrap();
                        let poses: Vec<[f32; 16]> = multi.cars.iter().map(Runtime::pose).collect();
                        let lateral = laterals(&multi);
                        for (car, (pose, before)) in poses.iter().zip(&previous.0).enumerate() {
                            let moved = (12..15).map(|k| (pose[k] - before[k]).powi(2)).sum::<f32>().sqrt();
                            let expected = (lateral[car] - previous.1[car]).abs();
                            eprintln!("{path} restart {restart} car {car}: moved {moved:.4} m, lateral {:.4} -> {:.4}",
                                previous.1[car], lateral[car]);
                            assert!((moved - expected).abs() < 0.01, "{path} {restart} {car}: {moved} {expected}");
                            if !room {
                                assert_eq!(pose, before, "{path}: no room, no draw, the same pose");
                            }
                        }
                        if room {
                            assert_ne!(poses, previous.0, "{path}: the stream moved on");
                        }
                        previous = (poses, lateral);
                    }
                    let drive = [Controls::default(); 3];
                    for tick in 0..60 {
                        multi.tick(&drive).unwrap_or_else(|e| panic!("{path} tick {tick}: {}", e.0));
                    }
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// The Le Mans tyre wall the prop tests drive into (`tyrewall_yellow`,
    /// catalog index 969 before F804).
    fn le_mans_wall(catalog: &crate::dynamic_props::Catalog) -> usize {
        (catalog.breakables.iter()).position(|b| b.entity == 1254).unwrap()
    }

    /// Far pieces rest before they stop (F561, owner's request; BODY_SLEEPING
    /// section 8): car 1 breaks a Le Mans tyre wall more than 80 m from the
    /// player's car 0. B7B850 parked the moving pieces on their first static
    /// contact (status 2, B24DF0); now a body counts as outside only after
    /// turnOffTime at rest, so none parks in flight, the pile settles and
    /// sleeps (status 1 comes first), and nothing asleep lacks support.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn pieces_far_from_the_player_settle_before_they_stop() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let route = Route::new("tracks/europe/le_mans/route_0").unwrap();
                let mut multi =
                    MultiRuntime::lacetti_on(root, &route, &["slot_00", "slot_01"], &table, events)
                        .unwrap();
                multi.enable_dynamic_props(root).unwrap();
                let catalog = &multi.props.as_ref().unwrap().catalog;
                let at = catalog.breakables[le_mans_wall(catalog)].placement;
                let z = [at[8], at[9], at[10]];
                let centre = [at[12], at[13], at[14]];
                let player = crate::dynamic_props::park_reference(&multi.bodies()[0]).0;
                let away = (0..3)
                    .map(|k| (player[k] - centre[k]).powi(2))
                    .sum::<f32>()
                    .sqrt();
                assert!(away > 80., "the player is {away} m from the wall");
                let start: [f32; 3] = std::array::from_fn(|k| centre[k] + 40. * z[k]);
                multi.place_at_rest(1, start, z.map(|v| -v)).unwrap();
                let cars = multi.cars.len();
                let count = |multi: &MultiRuntime, f: &dyn Fn(&contact_groups::Body) -> bool| {
                    multi.bodies()[cars..].iter().filter(|b| f(b)).count()
                };
                let mut drive = [Controls::default(); 2];
                drive[1].throttle = 1.;
                for tick in 0..900 {
                    if tick == 240 {
                        drive[1] = Controls { brake: 1., ..Controls::default() };
                    }
                    multi.tick(&drive).unwrap();
                    let parked = count(&multi, &|b| (b[0x410 / 4] >> 24) & 255 != 0);
                    assert_eq!(parked, 0, "tick {tick}: parked before resting");
                }
                let pieces = multi.bodies().len() - cars;
                let asleep = count(&multi, &|b| b[0x400 / 4] == contact_groups::ASLEEP);
                let hanging = multi.unsupported(120).unwrap();
                eprintln!("pieces {pieces} asleep {asleep} unsupported {hanging:?}");
                assert!(pieces > 0 && asleep > 0, "{asleep} of {pieces} asleep");
                assert!(hanging.is_empty(), "{hanging:?}");
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// No piece ends a step sunk into the road (AUTHORED, owner's request,
    /// F564): the car driven into the Le Mans tyre wall 969 at full throttle
    /// climbs the tyres and presses them down; every tick each piece's hull
    /// bottom stays within [`crate::dynamic_props::SINK_TOLERANCE`] of the
    /// road under it.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn pieces_pressed_by_a_car_stay_above_the_road() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let route = Route::new("tracks/europe/le_mans/route_0").unwrap();
                let mut multi =
                    MultiRuntime::lacetti_on(root, &route, &["slot_00", "slot_01"], &table, events)
                        .unwrap();
                multi.enable_dynamic_props(root).unwrap();
                let catalog = &multi.props.as_ref().unwrap().catalog;
                let at = catalog.breakables[le_mans_wall(catalog)].placement;
                let z = [at[8], at[9], at[10]];
                let centre = [at[12], at[13], at[14]];
                let start: [f32; 3] = std::array::from_fn(|k| centre[k] + 40. * z[k]);
                multi.place_at_rest(1, start, z.map(|v| -v)).unwrap();
                let mut drive = [Controls::default(); 2];
                drive[1].throttle = 1.;
                let (mut deepest, mut checked) = ((0., 0, 0), 0);
                for tick in 0..600 {
                    multi.tick(&drive).unwrap();
                    let props = multi.props.as_ref().unwrap();
                    for d in props.road_depths(multi.cars[0].track(), multi.bodies()) {
                        checked += 1;
                        if d.depth > deepest.0 {
                            deepest = (d.depth, d.body, tick);
                        }
                    }
                }
                eprintln!("deepest {deepest:?} of {checked} piece ticks");
                assert!(checked > 1000, "{checked}");
                assert!(
                    deepest.0 <= crate::dynamic_props::SINK_TOLERANCE + 1e-3,
                    "body {} sank {} m at tick {}",
                    deepest.1,
                    deepest.0,
                    deepest.2
                );
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// A step that carries a piece's centre itself through the road (pressed
    /// between others, soak seeds 20006 and 20036) is lifted as well; a piece
    /// that was already below the road before the step is not: it may be under
    /// a bridge.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn a_piece_driven_through_the_road_in_one_step_is_lifted() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let route = Route::new("tracks/europe/le_mans/route_0").unwrap();
                let mut multi =
                    MultiRuntime::lacetti_on(root, &route, &["slot_00", "slot_01"], &table, events)
                        .unwrap();
                multi.enable_dynamic_props(root).unwrap();
                let props = multi.props.as_mut().unwrap();
                let wall = le_mans_wall(&props.catalog);
                props.queue_break(wall);
                for _ in 0..3 {
                    multi.tick(&[Controls::default(); 2]).unwrap();
                }
                let props = multi.props.as_ref().unwrap();
                let track = multi.cars[0].track();
                let mut tested = 0;
                for rest in props.road_depths(track, multi.bodies()) {
                    let at = |body: &contact_groups::Body, o: usize| -> [f32; 4] {
                        std::array::from_fn(|k| f32::from_bits(body[o / 4 + k]))
                    };
                    let body = &multi.bodies()[rest.body];
                    // Pieces that lie on the road, not on others.
                    if rest.depth < -0.05
                        || body[0x400 / 4] == contact_groups::ASLEEP
                        || (body[0x414 / 4] >> 16) & 255 == 0
                    {
                        continue;
                    }
                    let start = at(body, 0x1c0);
                    let mut end = start;
                    end[1] = rest.ground - 0.3;
                    for through in [true, false] {
                        let mut bodies = multi.bodies().to_vec();
                        let b = &mut bodies[rest.body];
                        grid_world::continuous::apply(b, end).unwrap();
                        let from = if through { start } else { end };
                        for (k, v) in from.iter().enumerate() {
                            b[0x2a0 / 4 + k] = v.to_bits();
                        }
                        b[0x224 / 4] = (-5f32).to_bits();
                        props.lift_sunk(track, &mut bodies, false).unwrap();
                        let b = &bodies[rest.body];
                        let (y, v) = (at(b, 0x1c0)[1], f32::from_bits(b[0x224 / 4]));
                        if through {
                            assert!(y > rest.ground - 0.01 && v == 0., "body {}: y {y} v {v} {rest:?}", rest.body);
                        } else {
                            assert!(y == end[1] && v == -5., "body {}: y {y} v {v}", rest.body);
                        }
                    }
                    tested += 1;
                }
                assert!(tested > 0);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// The pavement of Yokohama Docks near (-253, -9) lies 0.1 m above the
    /// road, with no triangle between them. A piece whose step ends under its
    /// edge is lifted onto it; one that was below it before the step is not.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn a_piece_that_slides_under_an_open_kerb_is_lifted_onto_it() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let route = Route::new("tracks/japan/yokohama_docks/route_0").unwrap();
                let mut multi =
                    MultiRuntime::lacetti_on(root, &route, &["slot_00", "slot_01"], &table, events)
                        .unwrap();
                multi.enable_dynamic_props(root).unwrap();
                let props = multi.props.as_mut().unwrap();
                let any = (props.catalog.breakables.iter())
                    .position(|b| !b.pieces.is_empty() && b.pieces.iter().all(|p| p.collides()))
                    .unwrap();
                props.queue_break(any);
                for _ in 0..3 {
                    multi.tick(&[Controls::default(); 2]).unwrap();
                }
                let props = multi.props.as_ref().unwrap();
                let track = multi.cars[0].track();
                let piece = props.road_depths(track, multi.bodies())[0].body;
                let (road, under) = ([-253., 2.21, -9.15, 1.], [-253., 2.2, -8.9, 1.]);
                for (from, lifted) in [(road, true), (under, false)] {
                    let mut bodies = multi.bodies().to_vec();
                    let b = &mut bodies[piece];
                    grid_world::continuous::apply(b, under).unwrap();
                    for (k, v) in from.iter().enumerate() {
                        b[0x2a0 / 4 + k] = v.to_bits();
                    }
                    b[0x224 / 4] = (-1f32).to_bits();
                    props.lift_sunk(track, &mut bodies, false).unwrap();
                    let (y, v) = (bodies[piece][0x1c4 / 4], bodies[piece][0x224 / 4]);
                    let (y, v) = (f32::from_bits(y), f32::from_bits(v));
                    if lifted {
                        assert!(y > 2.25 && v == 0., "y {y} v {v}");
                        let depths = props.road_depths(track, &bodies);
                        let d = depths.iter().find(|d| d.body == piece).unwrap();
                        assert!((d.ground - 2.26).abs() < 0.01 && d.depth < 0.011, "{d:?}");
                    } else {
                        assert!(y == under[1] && v == -1., "y {y} v {v}");
                    }
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// A car moved along its own ground keeps its wheel travel: the suspension
    /// must not take the move for a bump and throw the car up.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn a_moved_car_is_not_thrown_up() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS")).unwrap(),
                );
                let route = Route::new("tracks/europe/nurburgring/route_1").unwrap().with_drift_flags();
                let mut multi =
                    MultiRuntime::lacetti_on(root, &route, &["slot_00", "slot_01"], &table, events).unwrap();
                let brake = [Controls { brake: 1., ..Controls::default() }; 2];
                for _ in 0..120 {
                    multi.tick(&brake).unwrap();
                }
                // Sideways within the lane, then lifted by a metre: the ground
                // under the first is the same, the second must simply fall.
                for (side, lift) in [(1., 0.), (0., 1.)] {
                    let mut pose = multi.cars[0].pose();
                    for k in 0..3 {
                        pose[12 + k] += side * pose[k];
                    }
                    pose[13] += lift;
                    multi.set_moving_state(0, pose, [0.; 4], [0.; 4]).unwrap();
                    let words = &multi.cars[0].state.car.owner.vehicle;
                    assert_eq!(words[0xb40 / 4..0xb80 / 4], words[0x15e0 / 4..0x1620 / 4]);
                    let height = pose[13];
                    let mut top = height;
                    for _ in 0..30 {
                        multi.tick(&brake).unwrap();
                        top = top.max(multi.cars[0].pose()[13]);
                    }
                    assert!(top - height < 0.05, "thrown up by {} m (side {side}, lift {lift})", top - height);
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// `PredictiveWakeUp` (0x7CA8F0): the player's car breaks a stack ahead
    /// of it above 15 m/s, before any contact and without losing speed. The
    /// same car below 15 m/s and an opponent at any speed break it by a
    /// contact.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn only_a_fast_player_breaks_a_stack_before_touching_it() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let route =
                    Route::new("tracks/europe/nurburgring/route_1").unwrap().with_drift_flags();
                for (car, speed, ahead) in [(0, 20., true), (0, 12., false), (1, 20., false)] {
                    let mut multi = MultiRuntime::lacetti_on(
                        root,
                        &route,
                        &["slot_00", "slot_01"],
                        &table,
                        events,
                    )
                    .unwrap();
                    multi.enable_dynamic_props(root).unwrap();
                    let props = multi.props.as_ref().unwrap();
                    let stack =
                        (props.catalog.breakables.iter()).position(|b| b.entity == 2510).unwrap();
                    let at = props.catalog.breakables[stack].placement;
                    let start: [f32; 3] = std::array::from_fn(|k| at[12 + k] + 8. * at[8 + k]);
                    multi.place_at_rest(car, start, [-at[8], -at[9], -at[10]]).unwrap();
                    let pose =
                        std::array::from_fn(|k| f32::from_bits(multi.bodies()[car][0x1d0 / 4 + k]));
                    let linear = [-speed * at[8], -speed * at[9], -speed * at[10], 0.];
                    multi.set_moving_state(car, pose, linear, [0.; 4]).unwrap();
                    let speed = |multi: &MultiRuntime| {
                        (0..3)
                            .map(|k| f32::from_bits(multi.bodies()[car][0x220 / 4 + k]).powi(2))
                            .sum::<f32>()
                            .sqrt()
                    };
                    let mut before = speed(&multi);
                    let mut touched = false;
                    let broke = (0..80).any(|_| {
                        before = speed(&multi);
                        multi.tick(&[Controls::default(); 2]).unwrap();
                        let props = multi.dynamic_props().unwrap();
                        touched |= props.hits.iter().any(|h| h.car == car);
                        props.broken[stack]
                    });
                    assert!(broke, "car {car} never broke the stack");
                    assert_eq!(touched, !ahead, "car {car}: a contact before the break");
                    if ahead {
                        let lost = before - speed(&multi);
                        assert!(lost < 0.2, "car {car} lost {lost} m/s on the intact stack");
                    }
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// Only a car breaks a prop (0x7C46A0 pairs a car shape's byte 0x17 with
    /// the prop's 0x18; F557): the car driven through the Nürburgring
    /// tyrestack_white 2276 the owner's phone hit, then braked to a stop,
    /// leaves the broken set unchanged while it stands. Since row 10 the car
    /// stops dead at the stack and the held brake reverses it into another
    /// one, so the test releases the brake once the car is slow, holds it with
    /// the handbrake and checks that it stays in place. Before,
    /// pieces resting against the neighbouring stacks broke them at the
    /// 50 N threshold, 83 pieces became 207 with the car at rest.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn pieces_resting_against_intact_stacks_do_not_break_them() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                // The stack is entity 2510 (catalogue index 2276 before F783
                // joined the scaled stacks; the index counts the close-drift
                // flags, a drift event).
                let route =
                    Route::new("tracks/europe/nurburgring/route_1").unwrap().with_drift_flags();
                let mut multi =
                    MultiRuntime::lacetti_on(root, &route, &["slot_00", "slot_01"], &table, events)
                        .unwrap();
                multi.enable_dynamic_props(root).unwrap();
                multi.parking = false;
                let props = multi.props.as_ref().unwrap();
                let stack = (props.catalog.breakables.iter()).position(|b| b.entity == 2510).unwrap();
                let at = props.catalog.breakables[stack].placement;
                assert!(props.catalog.breakables[stack].template.starts_with("tyrestack_white"));
                let start: [f32; 3] = std::array::from_fn(|k| at[12 + k] + 60. * at[8 + k]);
                multi.place_at_rest(0, start, [-at[8], -at[9], -at[10]]).unwrap();
                let mut go = [Controls::default(); 2];
                go[0].throttle = 1.;
                let mut stop = [Controls::default(); 2];
                stop[0].brake = 1.;
                let broken = |multi: &MultiRuntime| multi.dynamic_props().unwrap().broken.clone();
                // The held brake selects reverse near rest (keyboard
                // preference), so the brake is released once the car is slow
                // and the handbrake holds it. With the 0.02 shape margins
                // (row 13) the held brake otherwise backed the car away at
                // 16 m/s for the rest of the run.
                let mut hold = [Controls::default(); 2];
                hold[0].handbrake = true;
                let speed = |multi: &MultiRuntime| {
                    (0..3)
                        .map(|k| f32::from_bits(multi.bodies()[0][0x220 / 4 + k]).powi(2))
                        .sum::<f32>()
                        .sqrt()
                };
                for _ in 0..300 {
                    multi.tick(&go).unwrap();
                }
                for _ in 0..900 {
                    if speed(&multi) < 1. {
                        break;
                    }
                    multi.tick(&stop).unwrap();
                }
                for _ in 0..300 {
                    multi.tick(&hold).unwrap();
                }
                let held = speed(&multi);
                let stopped = broken(&multi);
                let count = stopped.iter().filter(|b| **b).count();
                eprintln!("car speed {held:.3} broken {count}");
                assert!(held < 0.5, "{held}");
                assert!(stopped[stack] && count >= 2, "{count}");
                // The handbrake keeps the car in place.
                let at = |multi: &MultiRuntime| -> [f32; 3] {
                    std::array::from_fn(|k| f32::from_bits(multi.bodies()[0][0x1d0 / 4 + 12 + k]))
                };
                let rest = at(&multi);
                for _ in 0..1200 {
                    multi.tick(&hold).unwrap();
                }
                let end = at(&multi);
                let moved = (0..3).map(|k| (end[k] - rest[k]).powi(2)).sum::<f32>().sqrt();
                assert!(moved < 0.5, "the car left its place by {moved} m");
                let later = broken(&multi);
                let more: Vec<usize> = (0..later.len()).filter(|&i| later[i] && !stopped[i]).collect();
                assert!(more.is_empty(), "broken with the car at rest: {more:?}");
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// Pile settle probe (F549): the Nürburgring tyrewall_black_yok
    /// breakables the owner's phone broke (1732..1752, log 004650), every one
    /// within 30 m of 1745 broken at rest, or (`GRID_PILE_DRIVE`) the player
    /// driving through 1745. Prints the asleep and moving counts and the tick
    /// cost every second, the ticks until half, 90 % and all pieces sleep, at
    /// `GRID_PILE_DUMP` the awake pieces with their contacts and with
    /// `GRID_PILE_TRACE` one body per tick. Parking is off. The default pile
    /// at rest must sleep whole within 15 s.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn tyre_pile_settle_probe() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let f = |b: &contact_groups::Body, o: usize| f32::from_bits(b[o / 4]);
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let env = |name: &str, default: usize| {
                    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
                };
                let route = std::env::var("GRID_PILE_ROUTE")
                    .unwrap_or_else(|_| "tracks/europe/nurburgring/route_1".into());
                // GRID_PILE_CENTRE (a catalogue index) counts the close-drift
                // flags (a drift event); the default is wall 1745 of F549, entity
                // 1917 (index 1769 since F783 joined the scaled stacks).
                let route = Route::new(&route).unwrap().with_drift_flags();
                let mut multi =
                    MultiRuntime::lacetti_on(root, &route, &["slot_00", "slot_01"], &table, events)
                        .unwrap();
                multi.enable_dynamic_props(root).unwrap();
                multi.parking = false;
                let props = multi.props.as_mut().unwrap();
                let template =
                    std::env::var("GRID_PILE_TEMPLATE").unwrap_or_else(|_| "tyrewall_black_yok".into());
                let centre = env(
                    "GRID_PILE_CENTRE",
                    (props.catalog.breakables.iter()).position(|b| b.entity == 1917).unwrap(),
                );
                let at = props.catalog.breakables[centre].placement;
                let radius = env("GRID_PILE_RADIUS", 30) as f32;
                // GRID_PILE_DRIVE=ticks: car 0 drives into the centre wall at full
                // throttle for that long, then brakes; nothing breaks at rest.
                let drive = env("GRID_PILE_DRIVE", 0);
                let mut chosen = Vec::new();
                for b in 0..props.catalog.breakables.len() {
                    let e = &props.catalog.breakables[b];
                    let p = e.placement;
                    let d: f32 = (12..15).map(|k| (p[k] - at[k]).powi(2)).sum::<f32>().sqrt();
                    if drive == 0 && e.template.starts_with(&template) && !e.pieces.is_empty() && d < radius {
                        chosen.push(b);
                        props.queue_break(b);
                    }
                }
                eprintln!(
                    "pile centre={centre} template={} breaks={chosen:?}",
                    props.catalog.breakables[centre].template
                );
                for p in &props.catalog.breakables[centre].pieces {
                    eprintln!("pile piece {:?} shell={:?} mass={}", p.primitive(), p.shapes.first().map(|s| s.shell), p.mass);
                }
                if drive > 0 {
                    let start: [f32; 3] = std::array::from_fn(|k| at[12 + k] + 60. * at[8 + k]);
                    multi.place_at_rest(0, start, [-at[8], -at[9], -at[10]]).unwrap();
                }
                let mut go = [Controls::default(); 2];
                go[0].throttle = 1.;
                let mut stop = [Controls::default(); 2];
                stop[0].brake = if drive > 0 { 1. } else { 0. };
                let cars = multi.cars.len();
                let ticks = env("GRID_PILE_TICKS", 3600);
                let dump = env("GRID_PILE_DUMP", 600);
                let (mut window, mut total) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
                let mut reached = [None; 3];
                for tick in 0..ticks {
                    let t = std::time::Instant::now();
                    multi.tick(if tick < drive { &go } else { &stop }).unwrap();
                    let e = t.elapsed();
                    window += e;
                    total += e;
                    let pieces = multi.bodies().len() - cars;
                    let asleep = multi.bodies()[cars..]
                        .iter()
                        .filter(|b| b[0x400 / 4] == contact_groups::ASLEEP)
                        .count();
                    for (k, share) in [0.5f32, 0.9, 1.].iter().enumerate() {
                        if reached[k].is_none() && pieces > 0 && asleep as f32 >= share * pieces as f32 {
                            reached[k] = Some(tick + 1);
                        }
                    }
                    if (tick + 1) % 60 == 0 {
                        let spin = multi.bodies()[cars..]
                            .iter()
                            .filter(|b| b[0x400 / 4] != contact_groups::ASLEEP)
                            .map(|b| (0..3).map(|k| f(b, 0x210 + 4 * k).powi(2)).sum::<f32>().sqrt())
                            .fold(0f32, f32::max);
                        eprintln!(
                            "pile t={} pieces={pieces} asleep={asleep} ms={:.3} max_w={spin:.3} moving={} used={} pool={}",
                            (tick + 1) / 60,
                            window.as_secs_f64() * 1e3 / 60.,
                            multi.bodies()[cars..].iter().filter(|b| b[0x400 / 4] != contact_groups::ASLEEP && ((0..3).map(|k| f(b, 0x210 + 4 * k).powi(2)).sum::<f32>() >= 0.09 || (0..3).map(|k| f(b, 0x220 + 4 * k).powi(2)).sum::<f32>() >= 0.09)).count(),
                            multi.world.groups.contacts.iter().filter(|c| **c != contact_groups::EMPTY_CONTACT).count(),
                            multi.world.groups.contacts.len(),
                        );
                        window = std::time::Duration::ZERO;
                    }
                    // GRID_PILE_TRACE=body: that body every tick for 60 ticks after the dump.
                    if let Some(t) = std::env::var("GRID_PILE_TRACE").ok().and_then(|v| v.parse::<usize>().ok())
                        && tick + 1 >= dump
                        && tick + 1 < dump + 60
                    {
                            let b = &multi.bodies()[t];
                            let c0: [f32; 3] = std::array::from_fn(|k| f(b, 0x1c0 + 4 * k));
                            let mut line = format!(
                                "trace {} w={:.3},{:.3},{:.3} v={:.3},{:.3},{:.3} y={:.4} up={:.3},{:.3},{:.3} asleep={}",
                                tick + 1,
                                f(b, 0x210), f(b, 0x214), f(b, 0x218),
                                f(b, 0x220), f(b, 0x224), f(b, 0x228),
                                c0[1], f(b, 0x1e0), f(b, 0x1e4), f(b, 0x1e8),
                                b[0x400 / 4] == contact_groups::ASLEEP
                            );
                            for c in &multi.world.groups.contacts {
                                let (a, o) = (c[1] as usize, c[2] as usize);
                                if a != t + 1 && o != t + 1 {
                                    continue;
                                }
                                let g = |off: usize| f32::from_bits(c[off / 4]);
                                line += &format!(
                                    " | {}-{} r={:.2},{:.2} pen={:.4} f={:.2}",
                                    a as i64 - 1, o as i64 - 1,
                                    g(0x50) - c0[0], g(0x58) - c0[2], g(0x38), g(0x3c)
                                );
                            }
                            eprintln!("{line}");
                    }
                    if tick + 1 == dump {
                        let bodies = multi.bodies();
                        for i in cars..bodies.len() {
                            let b = &bodies[i];
                            if b[0x400 / 4] == contact_groups::ASLEEP {
                                if let Some(p) = multi.props.as_ref().and_then(|p| p.pieces.iter().find(|q| q.body == i).map(|q| (q, p))) {
                                    eprintln!("asleep {i} pos={:.3},{:.3},{:.3} {:?}", f(b, 0x1c0), f(b, 0x1c4), f(b, 0x1c8), p.1.catalog.breakables[p.0.breakable].pieces[p.0.spec].primitive());
                                }
                                continue;
                            }
                            let w: f32 = (0..3).map(|k| f(b, 0x210 + 4 * k).powi(2)).sum::<f32>().sqrt();
                            let v: f32 = (0..3).map(|k| f(b, 0x220 + 4 * k).powi(2)).sum::<f32>().sqrt();
                            let axis = [f(b, 0x1d0 + 16), f(b, 0x1d0 + 20), f(b, 0x1d0 + 24)];
                            eprintln!(
                                "body {i} w={w:.3} v={v:.3} timer={:.2} up={:.2},{:.2},{:.2} wvec={:.2},{:.2},{:.2} pos={:.3},{:.3},{:.3}",
                                f(b, 0x3a0),
                                axis[0],
                                axis[1],
                                axis[2],
                                f(b, 0x210),
                                f(b, 0x214),
                                f(b, 0x218),
                                f(b, 0x1c0),
                                f(b, 0x1c4),
                                f(b, 0x1c8)
                            );
                            if let Some(p) = multi.props.as_ref().and_then(|p| p.pieces.iter().find(|q| q.body == i).map(|q| (q, p))) {
                                eprintln!("  piece {:?} breakable {}", p.1.catalog.breakables[p.0.breakable].pieces[p.0.spec].primitive(), p.0.breakable);
                            }
                            for c in &multi.world.groups.contacts {
                                let (a, o) = (c[1] as usize, c[2] as usize);
                                if a != i + 1 && o != i + 1 {
                                    continue;
                                }
                                let g = |off: usize| f32::from_bits(c[off / 4]);
                                eprintln!(
                                    "  contact a={} b={} n={:.3},{:.3},{:.3} pen={:.4} p={:.2},{:.2},{:.2} f={:.2} ca={:.3},{:.3},{:.3}",
                                    a as i64 - 1,
                                    o as i64 - 1,
                                    g(0x60),
                                    g(0x64),
                                    g(0x68),
                                    g(0x38),
                                    g(0x50),
                                    g(0x54),
                                    g(0x58),
                                    g(0x3c),
                                    f(&bodies[a - 1], 0x1c0),
                                    f(&bodies[a - 1], 0x1c4),
                                    f(&bodies[a - 1], 0x1c8)
                                );
                            }
                        }
                    }
                }
                eprintln!(
                    "pile settle half={:?} ninety={:?} all={:?} mean_ms={:.3}",
                    reached[0],
                    reached[1],
                    reached[2],
                    total.as_secs_f64() * 1e3 / ticks as f64
                );
                // The default pile at rest sleeps whole within 15 s (4.9 s at F549;
                // before, with the prism face-axis pairs, 31 of 330 after 60 s).
                if drive == 0 && std::env::var_os("GRID_PILE_CENTRE").is_none() {
                    assert!(reached[2].is_some_and(|t| t <= 900), "pile awake: {reached:?}");
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// Sleeping cost, paired in one process: the Nürburgring drift circuit
    /// with its tyre stacks and armco broken at rest (the owner's phone
    /// field of 21 October, about 220 pieces), settled, then cloned; one
    /// copy keeps sleeping, the other has every piece forced awake with
    /// turnOffTime FLT_MAX. The copies tick alternately so the PC's load
    /// falls on both; prints the mean tick time of each.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn sleeping_cost_on_a_broken_nurburgring_field() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let route = Route::new("tracks/europe/nurburgring/route_1").unwrap();
                let mut multi =
                    MultiRuntime::lacetti_on(root, &route, &["slot_00", "slot_01"], &table, events)
                        .unwrap();
                multi.enable_dynamic_props(root).unwrap();
                // GRID_SLEEP_AB_PARK=off: the pile as if near the player.
                multi.parking = std::env::var("GRID_SLEEP_AB_PARK").as_deref() != Ok("off");
                let props = multi.props.as_mut().unwrap();
                let limit: usize = std::env::var("GRID_SLEEP_AB_PIECES")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(250);
                // GRID_SLEEP_AB_KINDS: template prefixes (an armco break takes
                // its linked run, hundreds of pieces).
                let kinds = std::env::var("GRID_SLEEP_AB_KINDS")
                    .unwrap_or_else(|_| "tyrestack,armco".into());
                let mut pieces = 0;
                for b in 0..props.catalog.breakables.len() {
                    let entry = &props.catalog.breakables[b];
                    if pieces < limit
                        && kinds.split(',').any(|k| entry.template.starts_with(k))
                        && !entry.pieces.is_empty()
                    {
                        pieces += entry.pieces.len();
                        props.queue_break(b);
                    }
                }
                let stop = [Controls::default(); 2];
                let settle: usize = std::env::var("GRID_SLEEP_AB_SETTLE")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(300);
                let cars = multi.cars.len();
                for tick in 0..settle {
                    multi.tick(&stop).unwrap();
                    if tick % 300 == 299 {
                        let n = multi.bodies()[cars..]
                            .iter()
                            .filter(|b| b[0x400 / 4] == contact_groups::ASLEEP)
                            .count();
                        eprintln!("sleep_ab settle tick={} asleep={n}", tick + 1);
                    }
                }
                let asleep = |multi: &MultiRuntime| {
                    multi.bodies()[cars..]
                        .iter()
                        .filter(|b| b[0x400 / 4] == contact_groups::ASLEEP)
                        .count()
                };
                let mut awake = multi.clone();
                awake.parking = false;
                for i in cars..awake.world.groups.bodies.len() {
                    if grouped_physical_frame::asleep(&awake.world, i) {
                        grouped_physical_frame::wake(&mut awake.world, i);
                    }
                    awake.world.groups.bodies[i][0x3b4 / 4] = f32::MAX.to_bits();
                }
                assert_eq!(asleep(&awake), 0);
                let ticks: usize = std::env::var("GRID_SLEEP_AB_TICKS")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(600);
                let (mut slept, mut kept) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
                let mut sleeping = 0;
                for _ in 0..ticks {
                    let t = std::time::Instant::now();
                    multi.tick(&stop).unwrap();
                    slept += t.elapsed();
                    // GRID_SLEEP_AB_ONLY=sleeping: profile the sleeping copy alone.
                    if std::env::var_os("GRID_SLEEP_AB_ONLY").is_none() {
                        let t = std::time::Instant::now();
                        awake.tick(&stop).unwrap();
                        kept += t.elapsed();
                    }
                    sleeping += asleep(&multi);
                }
                let ms = |d: std::time::Duration| d.as_secs_f64() * 1e3 / ticks as f64;
                eprintln!(
                    "sleep_ab bodies={} pieces={} asleep_mean={:.1} sleeping_ms={:.3} awake_ms={:.3} ratio={:.3}",
                    multi.bodies().len(),
                    multi.bodies().len() - cars,
                    sleeping as f64 / ticks as f64,
                    ms(slept),
                    ms(kept),
                    ms(kept) / ms(slept),
                );
                // World hashes: an optimisation must leave both unchanged.
                let hash = |m: &MultiRuntime| {
                    m.bodies()
                        .iter()
                        .flatten()
                        .chain(m.world.groups.contacts.iter().flatten())
                        .fold(0xcbf29ce484222325u64, |h, &w| {
                            (h ^ u64::from(w)).wrapping_mul(0x100000001b3)
                        })
                };
                eprintln!(
                    "sleep_ab hash sleeping={:016x} awake={:016x}",
                    hash(&multi),
                    hash(&awake)
                );
                assert!(asleep(&multi) * 2 > multi.bodies().len() - cars);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// No piece sleeps or parks without support (owner's report of 23
    /// October: tyres "fall asleep in the air"). The player breaks a tyre
    /// wall at full throttle and, three ticks later while the pieces fly,
    /// is put back 80 m away, as if it had driven on: every piece is beyond
    /// the 50 m parking radius. After ten seconds a clone with every piece
    /// woken is the reference; no asleep or parked piece may stay put where
    /// it falls in the clone. With B7B850's range-only park (before F561) 13
    /// parked pieces hung here, up to 3.5 m above where they fall.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn no_piece_sleeps_or_parks_in_the_air_after_the_player_drives_on() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let mut total = 0;
                for (route, wall) in [
                    ("tracks/europe/nurburgring/route_1", 1237),
                    ("tracks/europe/nurburgring/route_1", 2276),
                    ("tracks/europe/donington/route_0", 167),
                ] {
                    let route = Route::new(route).unwrap();
                    let go = [Controls { throttle: 1., ..Controls::default() }, Controls::default()];
                    let stop = [Controls { brake: 1., ..Controls::default() }, Controls::default()];
                    let mut found = None;
                    for side in [1f32, -1.] {
                        let mut m = MultiRuntime::lacetti_on(
                            root,
                            &route,
                            &["slot_00", "slot_01"],
                            &table,
                            events,
                        )
                        .unwrap();
                        m.enable_dynamic_props(root).unwrap();
                        let at = m.props.as_ref().unwrap().catalog.breakables[wall].placement;
                        let z = [at[8], at[9], at[10]].map(|v| v * side);
                        let start: [f32; 3] = std::array::from_fn(|k| at[12 + k] + 80. * z[k]);
                        m.place_at_rest(0, start, z.map(|v| -v)).unwrap();
                        let mut broke = false;
                        for _ in 0..450 {
                            m.tick(&go).unwrap();
                            if m.bodies().len() > m.cars.len() {
                                broke = true;
                                break;
                            }
                        }
                        if broke {
                            found = Some((m, start, z.map(|v| -v)));
                            break;
                        }
                    }
                    let (mut multi, start, heading) = found.expect("the car breaks the wall");
                    for _ in 0..3 {
                        multi.tick(&go).unwrap();
                    }
                    multi.place_at_rest(0, start, heading).unwrap();
                    for _ in 0..600 {
                        multi.tick(&stop).unwrap();
                    }
                    let cars = multi.cars.len();
                    let n = multi.bodies().len();
                    let count = |f: &dyn Fn(&contact_groups::Body) -> bool| {
                        multi.bodies()[cars..].iter().filter(|b| f(b)).count()
                    };
                    let asleep = count(&|b| b[0x400 / 4] == contact_groups::ASLEEP);
                    let parked = count(&|b| (b[0x410 / 4] >> 24) & 255 != 0);
                    let hanging = multi.unsupported(120).unwrap();
                    eprintln!(
                        "wall {wall} pieces={} asleep={asleep} parked={parked} hanging={} {:?}",
                        n - cars,
                        hanging.len(),
                        &hanging[..hanging.len().min(10)]
                    );
                    total += hanging.len();
                }
                assert_eq!(total, 0, "pieces asleep or parked in the air");
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// The player drives into a tyre wall at full throttle (the owner's phone
    /// reports of 22 October, Nürburgring tyrestack_white 1237 and Donington
    /// tyre_wall 167); after the pile has settled, a clone with every piece
    /// woken is the reference: a piece that falls there but stays put here
    /// was hanging, asleep or parked (F561: islands park only at rest).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    #[allow(clippy::needless_range_loop)]
    fn a_car_driven_through_a_tyre_wall_leaves_no_piece_hanging() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                for (route, wall) in [
                    ("tracks/europe/nurburgring/route_1", 1237),
                    ("tracks/europe/donington/route_0", 167),
                ] {
                    let route = Route::new(route).unwrap();
                    let mut drive = [Controls::default(); 2];
                    let (mut multi, mut fastest, mut car_speed) = (None, 0f32, 0f32);
                    // Approach along the wall's normal, from either side.
                    for side in [1f32, -1.] {
                        let mut m = MultiRuntime::lacetti_on(
                            root,
                            &route,
                            &["slot_00", "slot_01"],
                            &table,
                            events,
                        )
                        .unwrap();
                        m.enable_dynamic_props(root).unwrap();
                        let at = m.props.as_ref().unwrap().catalog.breakables[wall].placement;
                        let centre = [at[12], at[13], at[14]];
                        let z = [at[8], at[9], at[10]].map(|v| v * side);
                        let start: [f32; 3] = std::array::from_fn(|k| centre[k] + 80. * z[k]);
                        m.place_at_rest(0, start, z.map(|v| -v)).unwrap();
                        drive[0] = Controls { throttle: 1., ..Controls::default() };
                        let mut after = None;
                        for tick in 0..450 {
                            if after.is_some_and(|t| tick > t + 60) {
                                break;
                            }
                            let v = |m: &MultiRuntime, i: usize| {
                                let b = &m.bodies()[i];
                                (0..3)
                                    .map(|k| f32::from_bits(b[0x220 / 4 + k]).powi(2))
                                    .sum::<f32>()
                                    .sqrt()
                            };
                            let cars = m.cars.len();
                            if m.bodies().len() == cars {
                                car_speed = v(&m, 0);
                            }
                            m.tick(&drive).unwrap();
                            for i in cars..m.bodies().len() {
                                fastest = fastest.max(v(&m, i));
                            }
                            if m.bodies().len() > cars && after.is_none() {
                                after = Some(tick);
                            }
                        }
                        if m.bodies().len() > m.cars.len() {
                            multi = Some(m);
                            break;
                        }
                    }
                    let mut multi = multi.expect("the car breaks the wall from one side");
                    eprintln!("wall {wall} car {car_speed:.1} m/s at the break, fastest piece {fastest:.1} m/s");
                    drive[0] = Controls { brake: 1., ..Controls::default() };
                    for _ in 0..600 {
                        multi.tick(&drive).unwrap();
                    }
                    let cars = multi.cars.len();
                    let height = |m: &MultiRuntime, i: usize| f32::from_bits(m.bodies()[i][0x204 / 4]);
                    let n = multi.bodies().len();
                    let state = |m: &MultiRuntime, i: usize| {
                        let b = &m.bodies()[i];
                        (b[0x400 / 4] == contact_groups::ASLEEP, (b[0x410 / 4] >> 24) & 255 != 0)
                    };
                    let car = &multi.bodies()[0];
                    let f = |o: usize| f32::from_bits(car[o / 4]);
                    eprintln!(
                        "car0 +1C0 {:.1},{:.1},{:.1} +200 {:.1},{:.1},{:.1} piece +1C0 {:.1},{:.1},{:.1}",
                        f(0x1c0), f(0x1c4), f(0x1c8), f(0x200), f(0x204), f(0x208),
                        f32::from_bits(multi.bodies()[cars][0x1c0 / 4]),
                        f32::from_bits(multi.bodies()[cars][0x1c4 / 4]),
                        f32::from_bits(multi.bodies()[cars][0x1c8 / 4])
                    );
                    let asleep = (cars..n).filter(|&i| state(&multi, i).0).count();
                    let parked = (cars..n).filter(|&i| state(&multi, i).1).count();
                    let before: Vec<f32> = (0..n).map(|i| height(&multi, i)).collect();
                    let start: Vec<[f32; 3]> = (0..n)
                        .map(|i| [0x1c0, 0x1c4, 0x1c8].map(|o| f32::from_bits(multi.bodies()[i][o / 4])))
                        .collect();
                    let mut woken = multi.clone();
                    woken.parking = false;
                    for i in cars..n {
                        if grouped_physical_frame::asleep(&woken.world, i) {
                            grouped_physical_frame::wake(&mut woken.world, i);
                        }
                    }
                    let mut fallen = Vec::new();
                    for t in 0..120 {
                        multi.tick(&drive).unwrap();
                        woken.tick(&drive).unwrap();
                        if t + 1 == FALLS_AT_ONCE_TICKS {
                            fallen = (0..n).map(|i| height(&woken, i)).collect();
                        }
                    }
                    // Awake pieces after the settle: speed, spin and how far they moved.
                    let pos = |m: &MultiRuntime, i: usize| {
                        let b = &m.bodies()[i];
                        [0x1c0, 0x1c4, 0x1c8].map(|o| f32::from_bits(b[o / 4]))
                    };
                    let mut rows = Vec::new();
                    for i in cars..n {
                        if state(&multi, i).0 {
                            continue;
                        }
                        let b = &multi.bodies()[i];
                        let len = |o: usize| {
                            (0..3).map(|k| f32::from_bits(b[o / 4 + k]).powi(2)).sum::<f32>().sqrt()
                        };
                        let (p0, p1) = (start[i], pos(&multi, i));
                        let moved = (0..3).map(|k| (p0[k] - p1[k]).powi(2)).sum::<f32>().sqrt();
                        rows.push(format!(
                            "{i}:v{:.2},w{:.2},t{:.2},h{:.2},moved{:.2}",
                            len(0x220),
                            len(0x210),
                            f32::from_bits(b[0x3a0 / 4]),
                            p1[1],
                            moved
                        ));
                    }
                    eprintln!("awake after settle: {}", rows.join(" "));
                    let hanging: Vec<(usize, bool, bool, f32)> = (cars..n)
                        .filter(|&i| {
                            (height(&multi, i) - before[i]).abs() < 1e-3
                                && fallen[i] < before[i] - 0.2
                        })
                        .map(|i| {
                            let (a, p) = state(&multi, i);
                            (i, a, p, before[i] - fallen[i])
                        })
                        .collect();
                    eprintln!(
                        "wall {wall} pieces={} asleep={asleep} parked={parked} hanging={} {:?}",
                        n - cars,
                        hanging.len(),
                        &hanging[..hanging.len().min(10)]
                    );
                    assert!(hanging.is_empty(), "wall {wall}: {} pieces hanging", hanging.len());
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// A piece asleep on an intact stack must not stay in the air when that
    /// stack breaks: Nürburgring tyre stacks, every other stack of each
    /// cluster broken at rest and settled (pieces fall onto their intact
    /// neighbours and sleep), then the neighbours break. A copy with every
    /// piece woken right after that break is the reference: a piece that
    /// falls there but stays put asleep here was left hanging.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn pieces_asleep_on_a_stack_fall_when_the_stack_breaks() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let route = Route::new("tracks/europe/nurburgring/route_1").unwrap();
                let mut multi =
                    MultiRuntime::lacetti_on(root, &route, &["slot_00", "slot_01"], &table, events)
                        .unwrap();
                multi.enable_dynamic_props(root).unwrap();
                multi.parking = false;
                let props = multi.props.as_mut().unwrap();
                let stacks: Vec<(usize, [f32; 3])> = (0..props.catalog.breakables.len())
                    .filter(|&b| {
                        let e = &props.catalog.breakables[b];
                        e.template.starts_with("tyrestack") && !e.pieces.is_empty()
                    })
                    .map(|b| {
                        let p = props.catalog.breakables[b].placement;
                        (b, [p[12], p[13], p[14]])
                    })
                    .collect();
                // One region (the body budget holds about 1,000 pieces).
                let region = stacks[stacks.len() / 2].1;
                let stacks: Vec<(usize, [f32; 3])> = stacks
                    .into_iter()
                    .filter(|&(_, p)| (0..3).map(|k| (p[k] - region[k]).powi(2)).sum::<f32>() < 80. * 80.)
                    .collect();
                let near = |a: [f32; 3], b: [f32; 3]| {
                    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>() < 2.5 * 2.5
                };
                // First wave: no two neighbours; second: their neighbours.
                let mut first: Vec<(usize, [f32; 3])> = Vec::new();
                for &(b, p) in &stacks {
                    if !first.iter().any(|&(_, q)| near(p, q)) {
                        first.push((b, p));
                    }
                }
                let second: Vec<usize> = stacks
                    .iter()
                    .filter(|&&(b, p)| {
                        !first.iter().any(|&(f, _)| f == b) && first.iter().any(|&(_, q)| near(p, q))
                    })
                    .map(|&(b, _)| b)
                    .collect();
                for &(b, _) in &first {
                    props.queue_break(b);
                }
                let stop = [Controls::default(); 2];
                for _ in 0..3000 {
                    multi.tick(&stop).unwrap();
                }
                let cars = multi.cars.len();
                let height = |m: &MultiRuntime, i: usize| f32::from_bits(m.bodies()[i][0x204 / 4]);
                let settled = multi.bodies().len();
                let asleep_before: Vec<usize> = (cars..settled)
                    .filter(|&i| multi.bodies()[i][0x400 / 4] == contact_groups::ASLEEP)
                    .collect();
                let before: Vec<f32> = (0..settled).map(|i| height(&multi, i)).collect();
                for &b in &second {
                    multi.props.as_mut().unwrap().queue_break(b);
                }
                let mut woken = multi.clone();
                // Both copies break the second wave on this tick.
                multi.tick(&stop).unwrap();
                woken.tick(&stop).unwrap();
                for i in cars..woken.world.groups.bodies.len() {
                    if grouped_physical_frame::asleep(&woken.world, i) {
                        grouped_physical_frame::wake(&mut woken.world, i);
                    }
                }
                for _ in 0..300 {
                    multi.tick(&stop).unwrap();
                    woken.tick(&stop).unwrap();
                }
                let hanging: Vec<(usize, f32)> = asleep_before
                    .iter()
                    .filter(|&&i| {
                        (height(&multi, i) - before[i]).abs() < 1e-4
                            && height(&woken, i) < before[i] - 0.2
                    })
                    .map(|&i| (i, before[i] - height(&woken, i)))
                    .collect();
                eprintln!(
                    "stacks first={} second={} pieces={} asleep_before={} hanging={} {:?}",
                    first.len(),
                    second.len(),
                    settled - cars,
                    asleep_before.len(),
                    hanging.len(),
                    &hanging[..hanging.len().min(12)]
                );
                assert!(hanging.is_empty(), "{} pieces left hanging", hanging.len());
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// Washington playtest (F-stuck): a Viper reversed by recovery into the
    /// hairpin's tyre stacks stays wedged; the pieces (38-107 kg) are not
    /// obstructions for 0x4022F0 (dynamic bodies count above 700 kg only), so
    /// recovery keeps reversing until the retire test (20 s within 5 m) stops
    /// the car, and the stopped car requests removal (0x79C6E0, req+0x38).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn a_car_wedged_against_tyre_stacks_retires_and_requests_removal() {
        use crate::ai_driver::{AiData, AiDriver, Behaviour, Parameters, RaceView, View};
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let route = Route::new("tracks/usa/washington/route_0").unwrap();
                let viper = crate::car::Car::new("vip").unwrap();
                let mut multi = MultiRuntime::load_deforming_on(
                    root,
                    &route,
                    &[("slot_00", &viper)],
                    &table,
                    events,
                    None,
                )
                .unwrap();
                multi.enable_dynamic_props(root).unwrap();
                // The stacks the field broke at ticks 13308-13310 (catalog
                // indices 954, 956 and 959 before F789).
                let props = multi.props.as_mut().unwrap();
                for entity in [1231, 1234, 1238] {
                    let b = (props.catalog.breakables.iter()).position(|b| b.entity == entity).unwrap();
                    assert!(props.catalog.breakables[b].template.starts_with("tyrestack"));
                    props.queue_break(b);
                }
                for _ in 0..240 {
                    multi.tick(&[Controls::default()]).unwrap();
                }
                // The playtest pose at tick 13790, then its recorded input to
                // tick 14700 (changes only: tick offset, throttle, brake,
                // steering; reverse from offset 8): recovery reversing at
                // full lock into the stacks.
                multi.set_pose_at_rest(
                    0,
                    [
                        0.8223941, -0.022205902, -0.5684178, 0., 0.02381872, 0.99970484,
                        -0.004591962, 0., 0.56833935, -0.009761841, 0.8226773, 0., 608.18915,
                        1.8121567, 363.03293, 1.,
                    ],
                );
                let input: [(u32, f32, f32, f32); 35] = [
                    (0, 0., 0.6000001, -0.44000006), (1, 0., 0.5200001, -0.68000007),
                    (2, 0., 0.4400001, -0.9200001), (3, 0., 0.36000007, -1.), (4, 0., 0.28000006, -1.),
                    (5, 0., 0.20000005, -1.), (6, 0., 0.12000004, -1.), (7, 0., 0.040000036, -1.),
                    (8, 0., 0., -1.), (9, 0.080000006, 0., -1.), (10, 0.16000001, 0., -1.),
                    (11, 0.24000001, 0., -1.), (12, 0.32000002, 0., -1.), (13, 0.40000004, 0., -1.),
                    (14, 0.48000005, 0., -1.), (15, 0.56000006, 0., -1.), (16, 0.64000005, 0., -1.),
                    (17, 0.72, 0., -1.), (18, 0.8, 0., -1.), (19, 0.88, 0., -1.), (20, 0.96, 0., -1.),
                    (21, 1., 0., -1.), (50, 0.9616, 0., -1.), (51, 0.92565763, 0., -1.),
                    (52, 0.8920155, 0., -1.), (53, 0.8605265, 0., -1.), (67, 0.7805265, 0., -1.),
                    (68, 0.70052654, 0., -1.), (69, 0.62052655, 0., -1.), (71, 0.6064128, 0., -1.),
                    (72, 0.6864128, 0., -1.), (73, 0.7664128, 0., -1.), (74, 0.8464128, 0., -1.),
                    (75, 0.92641276, 0., -1.), (76, 1., 0., -1.),
                ];
                let mut c = Controls::default();
                for k in 0..910 {
                    if let Some(&(_, throttle, brake, steering)) = input.iter().find(|r| r.0 == k) {
                        c = Controls { throttle, brake, steering, handbrake: false };
                    }
                    multi.cars[0].set_ai_packet(k >= 8);
                    multi.tick(&[c]).unwrap();
                }
                let at = |m: &MultiRuntime| {
                    let p = m.cars[0].pose();
                    [p[12], p[14]]
                };
                let start = at(&multi);
                let data = AiData::load_car(root, route.path(), &viper, None).unwrap();
                let p = Parameters::new(&data, 0.606, |_| 1.).unwrap();
                let mut driver = AiDriver::new(p, 0x5eed);
                let mut seen = Vec::new();
                for _ in 0..1800 {
                    driver.race = RaceView { place: 0, cars: 1, progress: 1. };
                    let view = View::of(&multi.cars[0], multi.obstruction(0));
                    let c = driver.controls(&data, &view, &[], DELTA);
                    multi.cars[0].set_ai_packet(driver.reverse_request());
                    multi.tick(&[c]).unwrap();
                    if seen.last() != Some(&driver.telemetry.behaviour) {
                        seen.push(driver.telemetry.behaviour);
                    }
                }
                let end = at(&multi);
                let moved = ((end[0] - start[0]).powi(2) + (end[1] - start[1]).powi(2)).sqrt();
                eprintln!("behaviours {seen:?} moved {moved:.2} m");
                assert!(moved < 5., "the car got free ({moved} m)");
                assert!(seen.contains(&Behaviour::Recovery), "{seen:?}");
                assert_eq!(seen.last(), Some(&Behaviour::Retire), "{seen:?}");
                assert!(driver.removal_requested());
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// Sleeping (B0FE60, B24D70, B24E70): the pieces of a broken tyre wall
    /// that come to rest leave the active list after turnOffTime (1 s); the
    /// cars never sleep; a car driving into the pile wakes pieces again.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn pieces_at_rest_sleep_and_a_car_wakes_them() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let route = Route::new("tracks/europe/le_mans/route_0").unwrap();
                let mut multi =
                    MultiRuntime::lacetti_on(root, &route, &["slot_00", "slot_01"], &table, events)
                        .unwrap();
                multi.enable_dynamic_props(root).unwrap();
                let catalog = &multi.props.as_ref().unwrap().catalog;
                let at = catalog.breakables[le_mans_wall(catalog)].placement;
                let (x, z) = ([at[0], at[1], at[2]], [at[8], at[9], at[10]]);
                let centre = [at[12], at[13], at[14]];
                let start: [f32; 3] = std::array::from_fn(|k| centre[k] + 40. * z[k]);
                multi.place_at_rest(0, start, z.map(|v| -v)).unwrap();
                let mut drive = [Controls::default(); 2];
                drive[0].throttle = 1.;
                for _ in 0..240 {
                    multi.tick(&drive).unwrap();
                }
                let asleep = |multi: &MultiRuntime| {
                    multi.bodies()[multi.cars.len()..]
                        .iter()
                        .filter(|b| b[0x400 / 4] == contact_groups::ASLEEP)
                        .count()
                };
                let pieces = multi.bodies().len() - multi.cars.len();
                assert!(pieces > 10, "the wall broke into {pieces} pieces");
                // Back away and stop; the pile settles.
                multi.place_at_rest(0, start, z.map(|v| -v)).unwrap();
                let stop = [Controls::default(); 2];
                for _ in 0..600 {
                    multi.tick(&stop).unwrap();
                }
                let slept = asleep(&multi);
                eprintln!("pieces {pieces} asleep {slept}");
                assert!(slept * 2 > pieces, "{slept} of {pieces} pieces asleep");
                // The asleep pieces' road depths now come from the memo; they
                // equal fresh casts bit for bit.
                let props = multi.props.as_ref().unwrap();
                let bits = |p: &crate::dynamic_props::PropWorld| {
                    p.road_depths(multi.cars[0].track(), multi.bodies())
                        .iter()
                        .map(|d| {
                            (
                                d.body,
                                d.depth.to_bits(),
                                d.ground.to_bits(),
                                d.centre.map(f32::to_bits),
                                d.asleep,
                            )
                        })
                        .collect::<Vec<_>>()
                };
                let memo = bits(props);
                assert_eq!(memo, bits(&props.without_depth_memo()));
                assert!(memo.iter().any(|d| d.4));
                assert!(
                    multi.bodies()[..multi.cars.len()]
                        .iter()
                        .all(|b| b[0x400 / 4] != contact_groups::ASLEEP)
                );
                // The second car (the first is wrecked) drives at an asleep
                // piece from 20 m away.
                let n = multi.cars.len();
                // The asleep piece furthest out on the cars' side of the wall.
                let along = |p: [f32; 3]| (0..3).map(|k| (p[k] - centre[k]) * z[k]).sum::<f32>();
                let target = (multi.bodies()[n..].iter())
                    .filter(|b| b[0x400 / 4] == contact_groups::ASLEEP)
                    .map(|b| std::array::from_fn::<f32, 3, _>(|k| f32::from_bits(b[(0x1d0 + 48) / 4 + k])))
                    .max_by(|a, b| along(*a).total_cmp(&along(*b)))
                    .unwrap();
                eprintln!("target {:.1} m out", along(target));
                // On the first car's approach line, which it cleared (a start
                // beside the wall can catch on its remains).
                let side: [f32; 3] = std::array::from_fn(|k| centre[k] + (along(target) + 15.) * z[k]);

                let away: [f32; 3] = std::array::from_fn(|k| centre[k] + 40. * z[k] + 6. * x[k]);
                multi.place_at_rest(0, away, z.map(|v| -v)).unwrap();
                multi.place_at_rest(1, side, z.map(|v| -v)).unwrap();
                let mut drive = [Controls::default(); 2];
                drive[1].throttle = 1.;
                let mut fewest = slept;
                for _ in 0..240 {
                    multi.tick(&drive).unwrap();
                    fewest = fewest.min(asleep(&multi));
                }
                eprintln!("fewest asleep while driving through {fewest}");
                assert!(fewest < slept, "no piece woke");
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// A failing shared step no longer stops the race (backlog row 192): the
    /// piece it comes from is pinned, a car sits out and then retires, and
    /// only a world that fails without any of them stops, after 5 s.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn a_failing_shared_step_leaves_out_only_what_it_comes_from() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let route = Route::new("tracks/europe/le_mans/route_0").unwrap();
                let mut multi =
                    MultiRuntime::lacetti_on(root, &route, &["slot_00", "slot_01"], &table, events)
                        .unwrap();
                multi.enable_dynamic_props(root).unwrap();
                let props = multi.props.as_mut().unwrap();
                let wall = le_mans_wall(&props.catalog);
                props.queue_break(wall);
                let drive = [Controls {
                    throttle: 0.6,
                    ..Default::default()
                }; 2];
                for _ in 0..3 {
                    multi.tick(&drive).unwrap();
                    assert_eq!(multi.contained(), None);
                }
                let error = Error("injected world failure");
                let pieces = multi.props.as_ref().unwrap().colliding();
                assert!(pieces.len() > 2);
                let speed = |m: &MultiRuntime, i: usize| {
                    let v = m.cars[i].velocity();
                    (v[0] * v[0] + v[2] * v[2]).sqrt()
                };

                // One piece: it stays where it is, the rest and the cars go on.
                let mut piece = multi.clone();
                let bad = pieces[pieces.len() / 2];
                let pose = piece.bodies()[bad][0x1c0 / 4..0x210 / 4].to_vec();
                piece.fail_body = Some((bad, 5));
                for tick in 4..=60 {
                    piece.tick(&drive).unwrap();
                    let expected = (tick == 5).then(|| Contained {
                        tick: 5,
                        error: error.clone(),
                        left_out: LeftOut::Pieces(vec![bad]),
                    });
                    assert_eq!(piece.contained().cloned(), expected, "tick {tick}");
                    if tick == 4 {
                        continue;
                    }
                }
                let props = piece.props.as_ref().unwrap();
                assert_eq!(props.pinned().collect::<Vec<_>>(), [bad]);
                assert_eq!(props.colliding().len(), pieces.len() - 1);
                let rest = &piece.bodies()[bad];
                assert!(rest[0x210 / 4..0x230 / 4].iter().all(|&w| w == 0));
                let moved = (0..3)
                    .map(|k| (f32::from_bits(rest[0x1c0 / 4 + k]) - f32::from_bits(pose[k])).abs())
                    .fold(0f32, f32::max);
                assert!(moved < 0.05, "only the step before the failure moved it: {moved}");
                assert_eq!(piece.ticks, 60);
                assert!(speed(&piece, 0) > 3. && speed(&piece, 1) > 3.);

                // One car: it sits out step by step, then it is retired.
                let mut car = multi.clone();
                car.fail_body = Some((1, 40));
                for _ in 4..40 {
                    car.tick(&drive).unwrap();
                }
                let before = speed(&car, 1);
                assert!(before > 2.);
                let mut retired = Vec::new();
                for tick in 40..=180 {
                    car.tick(&drive).unwrap();
                    if tick == 40 {
                        assert!((speed(&car, 1) - before).abs() < 1e-3, "it keeps its velocity");
                    }
                    let sits = tick < 40 + u64::from(SIT_OUT_LIMIT);
                    assert_eq!(
                        car.contained().map(|c| &c.left_out),
                        sits.then_some(&LeftOut::Car(1)),
                        "tick {tick}"
                    );
                    retired.extend(car.newly_retired().iter().map(|&i| (tick, i)));
                }
                assert_eq!(retired, [(39 + u64::from(SIT_OUT_LIMIT), 1)]);
                assert_eq!(speed(&car, 1), 0.);
                assert!(speed(&car, 0) > 8.);
                assert!(car.cars.iter().all(|c| c.ticks == 180));

                // A car's failure that passes: it drives on.
                let mut once = multi.clone();
                once.fail_body = Some((1, 10));
                for _ in 4..=12 {
                    once.tick(&drive).unwrap();
                }
                once.fail_body = None;
                for _ in 13..=60 {
                    once.tick(&drive).unwrap();
                    assert_eq!(once.contained(), None);
                }
                assert!(once.retirement(1).is_none() && speed(&once, 1) > 3.);

                // The whole world: steps are skipped for 5 s, then it stops.
                let mut world = multi.clone();
                world.fail_body = Some((usize::MAX, 10));
                let mut skipped = 0;
                let stop = loop {
                    match world.tick(&drive) {
                        Ok(()) => {
                            skipped += u32::from(
                                world.contained().map(|c| &c.left_out) == Some(&LeftOut::Step),
                            )
                        }
                        Err(e) => break e,
                    }
                };
                assert_eq!((stop, skipped), (error, SKIP_LIMIT));
                world.fail_body = None;
                world.tick(&drive).unwrap();
                assert_eq!(world.contained(), None);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// Playtest 7f22c32: a side-swiped board in a 12-car race stopped physics
    /// ("invalid contact-group counts or selector") because the pieces pushed
    /// the shared world past the port's old 16-body guard.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn twelve_car_world_keeps_stepping_after_props_break_into_many_pieces() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let names: Vec<String> = (0..12).map(|i| format!("slot_{i:02}")).collect();
                let slots: Vec<&str> = names.iter().map(String::as_str).collect();
                let mut multi = MultiRuntime::lacetti(root, &slots, &table, events).unwrap();
                multi.enable_dynamic_props(root).unwrap();
                let props = multi.props.as_mut().unwrap();
                // Every tyre stack (12 tyres each) and two boards (2 halves each).
                let chosen: Vec<usize> = {
                    let all = &props.catalog.breakables;
                    let of = |prefix: &str| {
                        all.iter()
                            .enumerate()
                            .filter(|(_, b)| b.template.starts_with(prefix))
                            .map(|(i, _)| i)
                            .collect::<Vec<_>>()
                    };
                    let mut chosen = of("tyrestack");
                    chosen.extend(of("gg_brake_marker").into_iter().take(2));
                    chosen
                };
                let pieces: usize = chosen
                    .iter()
                    .map(|&b| props.catalog.breakables[b].pieces.len())
                    .sum();
                for &b in &chosen {
                    props.queue_break(b);
                }
                let before = multi.bodies().len();
                let drive = Controls {
                    throttle: 0.6,
                    ..Default::default()
                };
                let started = std::time::Instant::now();
                for tick in 0..400 {
                    multi
                        .tick(&[drive; 12])
                        .unwrap_or_else(|e| panic!("12-car tick {}: {e}", tick + 1));
                }
                let props = multi.dynamic_props().unwrap();
                let hash = multi
                    .bodies()
                    .iter()
                    .flatten()
                    .fold(0xcbf29ce484222325u64, |h, &w| {
                        (h ^ u64::from(w)).wrapping_mul(0x100000001b3)
                    });
                eprintln!(
                    "twelve_car_props breaks={} pieces={} bodies={}->{} hash={hash:016x} elapsed={:?}",
                    props.events.len(),
                    props.pieces.len(),
                    before,
                    multi.bodies().len(),
                    started.elapsed()
                );
                assert_eq!(props.events.len(), chosen.len());
                assert_eq!(props.pieces.len(), pieces);
                assert!(pieces > 16);
                assert_eq!(multi.bodies().len(), before + pieces);
                // Every piece rests near where it spawned (none fell through).
                for piece in &props.pieces {
                    let spawn =
                        props.catalog.breakables[piece.breakable].pieces[piece.spec].pose[3];
                    let now = crate::dynamic_props::body_pose(&multi.bodies()[piece.body])[3];
                    assert!(now.iter().all(|v| v.is_finite()));
                    assert!(
                        (now[1] - spawn[1]).abs() < 1.5,
                        "{piece:?} {spawn:?} {now:?}"
                    );
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// S3 (docs/RUNTIME_LIMITS_AUDIT.md): before containment any one car's
    /// failure stopped every car. Car 5 fails in its vehicle stage (invalid
    /// controls) and car 9 after the advance (lap timing); both are held
    /// and retired while the other ten race on, reproducibly.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn twelve_car_world_retires_failing_cars_and_races_on() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let names: Vec<String> = (0..12).map(|i| format!("slot_{i:02}")).collect();
                let slots: Vec<&str> = names.iter().map(String::as_str).collect();
                let hash = |multi: &MultiRuntime| {
                    let words = multi.bodies().iter().flatten().chain(
                        multi
                            .cars
                            .iter()
                            .flat_map(|c| c.state.car.owner.vehicle.iter()),
                    );
                    words.fold(0xcbf29ce484222325u64, |h, &w| {
                        (h ^ u64::from(w)).wrapping_mul(0x100000001b3)
                    })
                };
                const TICKS: u64 = 400;
                // Returns (retirements by tick, poses before and after, final hash).
                let run = |multi: &mut MultiRuntime| {
                    multi.fail_lap_timing = Some((9, 200));
                    let mut retired = Vec::new();
                    let mut held = Vec::new();
                    let mut at_200 = Vec::new();
                    for tick in 1..=TICKS {
                        let mut controls = [Controls {
                            throttle: 0.6,
                            ..Default::default()
                        }; 12];
                        if tick == 120 {
                            controls[5].throttle = f32::NAN;
                        }
                        multi
                            .tick(&controls)
                            .unwrap_or_else(|e| panic!("12-car tick {tick}: {e}"));
                        assert_eq!(multi.ticks, tick);
                        assert!(multi.cars.iter().all(|c| c.ticks == tick));
                        if !multi.newly_retired().is_empty() {
                            retired.push((tick, multi.newly_retired().to_vec()));
                            for &i in multi.newly_retired() {
                                held.push((i, multi.cars[i].pose()));
                            }
                        }
                        if tick == 200 {
                            at_200 = multi.cars.iter().map(Runtime::pose).collect();
                        }
                    }
                    (retired, held, at_200, hash(multi))
                };
                let mut multi = MultiRuntime::lacetti(root, &slots, &table, events).unwrap();
                let started = std::time::Instant::now();
                let (retired, held, at_200, first) = run(&mut multi);
                let elapsed = started.elapsed();
                assert_eq!(retired, [(120, vec![5]), (200, vec![9])]);
                let five = multi.retirement(5).unwrap();
                assert_eq!((five.tick, five.error.0), (120, "invalid driving controls"));
                let nine = multi.retirement(9).unwrap();
                assert_eq!((nine.tick, nine.error.0), (200, "injected lap-timing failure"));
                // Held cars stay where they failed, at rest, with no lap events;
                // the shared world body agrees with the car.
                for (i, pose) in held {
                    assert_eq!(multi.cars[i].pose(), pose, "car {i}");
                    assert_eq!(multi.cars[i].velocity(), [0.; 4], "car {i}");
                    assert_eq!(
                        multi.bodies()[i][KINEMATICS..KINEMATICS + KINEMATIC_WORDS],
                        multi.cars[i].state.car.owner.physical
                            [KINEMATICS..KINEMATICS + KINEMATIC_WORDS]
                    );
                    assert!(multi.cars[i].lap_events.is_empty());
                }
                // The rest of the field keeps driving after both failures.
                let moved: Vec<f32> = (0..12)
                    .map(|i| {
                        let (a, b) = (at_200[i], multi.cars[i].pose());
                        ((b[12] - a[12]).powi(2) + (b[14] - a[14]).powi(2)).sqrt()
                    })
                    .collect();
                eprintln!(
                    "twelve_car_retirement moved_after_200={moved:.1?} hash={first:016x} elapsed={elapsed:?} errors={:?}",
                    [five.error.0, nine.error.0]
                );
                for (i, m) in moved.iter().enumerate() {
                    if i == 5 || i == 9 {
                        assert_eq!(*m, 0.);
                    } else {
                        assert!(multi.retirement(i).is_none());
                        assert!(multi.cars[i].pose().iter().all(|v| v.is_finite()));
                    }
                }
                assert!(moved.iter().filter(|&&m| m > 5.).count() >= 8);
                // Deterministic: a fresh world and a reset world replay it exactly.
                let mut again = MultiRuntime::lacetti(root, &slots, &table, events).unwrap();
                assert_eq!(run(&mut again).3, first);
                multi.reset();
                assert!((0..12).all(|i| multi.retirement(i).is_none()));
                assert_eq!(run(&mut multi).3, first);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// Drift Battle AI (docs/DISCIPLINES.md §4.1): a solo AI BMW with the
    /// drift_battle config on longbeach_cl follows the drift line, initiates
    /// and holds drifts that the drift scorer detects, deterministically.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn a_drift_battle_ai_car_drifts_and_is_scored() {
        use crate::ai_driver::{AiData, AiDriver, Behaviour, NORMAL_DIFFICULTY, Parameters, RaceView, View};
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let route = Route::new("tracks/usa/long_beach/route_1").unwrap().with_drift_flags();
                let bmw = Car::new(crate::car::BMW).unwrap();
                let data =
                    AiData::load_for(root, route.path(), "touring", "bmw", Some("drift_battle"))
                        .unwrap();
                let settings = crate::drift::Settings::load(root).unwrap();
                let flags = crate::drift::close_drift_flags(root, &route).unwrap();
                let progress = crate::lap_progress::load_route(root, &route).unwrap().progress;
                let gate = &progress.gates[0];
                let start = std::array::from_fn(|k| (gate.left[k] + gate.right[k]) * 0.5);
                let run = || {
                    let mut multi =
                        MultiRuntime::load_deforming_on(root, &route, &[("slot_00", &bmw)], &table, events, None)
                            .unwrap();
                    let at = |m: &MultiRuntime| {
                        let p = m.cars[0].pose();
                        vec![[p[12], p[13], p[14]]]
                    };
                    let mut standings = crate::race::Standings::new(&data.line, 2, start, &at(&multi));
                    let p = Parameters::new(&data, NORMAL_DIFFICULTY, |_| 1.).unwrap();
                    let mut driver = AiDriver::new(p, 0x5eed);
                    let mut entry = crate::drift::Entry::new(true, Some(1), false);
                    let flag_boxes = multi.close_drift_flag_boxes();
                    let (mut states, mut slip, mut detected, mut drift_line) = ([0u32; 5], 0f32, 0u32, 0u32);
                    for _ in 0..2600 {
                        driver.race = RaceView {
                            place: 0,
                            cars: 1,
                            progress: standings.laps_covered(0) as f32,
                        };
                        multi.cars[0].set_ai_grip(driver.request_grip());
                        let view = View::of(&multi.cars[0], multi.obstruction(0));
                        let c = driver.controls(&data, &view, &[], DELTA);
                        multi.cars[0].set_ai_packet(driver.reverse_request());
                        multi.tick(&[c]).unwrap();
                        standings.update(&data.line, &at(&multi), 0., &[]);
                        let contacts: Vec<_> = multi
                            .contact_impacts(0)
                            .iter()
                            .map(|(x, o)| (x.impact, *o))
                            .collect();
                        let (impact, touched) = crate::drift::split_contacts(&contacts, &flag_boxes);
                        if touched {
                            entry.detector.touch_flag();
                        }
                        let sample = crate::drift::Sample::of(
                            &multi.cars[0],
                            standings.laps_covered(0) as f32,
                            0,
                            1,
                            impact,
                        );
                        entry.update(&settings, &flags, &sample, DELTA);
                        let m = driver.telemetry;
                        if m.behaviour == Behaviour::Drift {
                            states[m.drift_state as usize] += 1;
                        }
                        slip = slip.max(m.slip.to_degrees());
                        detected += u32::from(entry.detector.drifting);
                        drift_line += u32::from(m.drift_line);
                    }
                    (states, slip, detected, drift_line, multi.cars[0].pose())
                };
                let first = run();
                eprintln!(
                    "drift_battle_ai states={:?} max_slip={:.1} detected_ticks={} drift_line_ticks={}",
                    first.0, first.1, first.2, first.3
                );
                let (states, slip, detected, drift_line, _) = first;
                // Approach, initiation and drifting all occur, on the drift line.
                assert!(states[1] > 0 && states[2] > 0 && states[3] > 0, "{states:?}");
                // About 22 degrees before the F417 engine reset, 19.1 with
                // engine braking (states [0, 866, 454, 140, 6]).
                assert!(slip > 15., "{slip}");
                // F406: with the original's collision floor lift the car held
                // slides of about 22 degrees without spinning in these 2600
                // ticks (states [0, 846, 459, 156, 6]). Since F601 the corner
                // lift works only above the line target, as in the original,
                // and this car spins (169 degrees, states [0, 430, 98, 12, 0]);
                // 8-car Drift Battles at Long Beach spin as often as before
                // (25.0 against 24.6 spins/lap over four seeds), so no limit
                // on the slip here.
                eprintln!("max slip {slip} (detected {detected})");
                assert!(drift_line > 2400, "{drift_line}");
                // Deterministic: an identical second run.
                assert_eq!(run().4, first.4);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// The original never respawns an AI car (rcResetAllowed is false, so
    /// the reset request req+0xB0 stays 0; docs/RESET_AND_RESPAWN_RESEARCH.md):
    /// a car that cannot drive on is left standing as an obstacle, and the
    /// cars behind it get past with their own avoid and recovery behaviours.
    /// Car 5 is retired and held on the grid at tick 1; car 7 starts right
    /// behind it and, driven by the ported AI, avoids it and races on.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn twelve_car_ai_field_passes_a_car_held_on_the_grid() {
        use crate::ai_driver::{
            AiData, AiDriver, Behaviour, NORMAL_DIFFICULTY, Other, Parameters, View,
        };
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let route = crate::route::Route::new("tracks/europe/donington/route_0").unwrap();
                let names: Vec<String> = (0..12).map(|i| format!("slot_{i:02}")).collect();
                let slots: Vec<&str> = names.iter().map(String::as_str).collect();
                let mut multi = MultiRuntime::lacetti(root, &slots, &table, events).unwrap();
                let data = AiData::load(root, route.path(), "touring", "lac").unwrap();
                let mut drivers: Vec<AiDriver> = (0..12)
                    .map(|i| {
                        let p = Parameters::new(&data, NORMAL_DIFFICULTY, |_| 1.).unwrap();
                        AiDriver::new(p, 0x5eed + i as u32)
                    })
                    .collect();
                let positions = |multi: &MultiRuntime| -> Vec<[f32; 3]> {
                    multi.cars.iter().map(|c| {
                        let p = c.pose();
                        [p[12], p[13], p[14]]
                    }).collect()
                };
                let progress = crate::lap_progress::load_route(root, &route).unwrap().progress;
                let gate = &progress.gates[0];
                let start = std::array::from_fn(|k| (gate.left[k] + gate.right[k]) * 0.5);
                let mut standings =
                    crate::race::Standings::new(&data.line, 2, start, &positions(&multi));
                let mut avoided = false;
                let mut contacts_with_held = 0;
                const TICKS: u64 = 900;
                for tick in 1..=TICKS {
                    let others: Vec<Other> = multi
                        .cars
                        .iter()
                        .enumerate()
                        .map(|(i, c)| Other::of(i as u32 + 1, c))
                        .collect();
                    let mut controls: Vec<Controls> = (0..12)
                        .map(|i| {
                            let seen: Vec<Other> = others
                                .iter()
                                .enumerate()
                                .filter(|&(j, _)| j != i)
                                .map(|(_, o)| *o)
                                .collect();
                            let view = View::of(&multi.cars[i], multi.obstruction(i));
                            drivers[i].controls(&data, &view, &seen, DELTA)
                        })
                        .collect();
                    for (car, d) in multi.cars.iter_mut().zip(drivers.iter()) {
                        car.set_ai_packet(d.reverse_request());
                    }
                    if tick == 1 {
                        controls[5].throttle = f32::NAN;
                    }
                    avoided |= drivers[7].telemetry.behaviour == Behaviour::Avoid;
                    multi
                        .tick(&controls)
                        .unwrap_or_else(|e| panic!("12-car AI tick {tick}: {e}"));
                    if tick == 1 {
                        assert_eq!(multi.newly_retired(), [5]);
                    }
                    contacts_with_held += multi
                        .contact_pairs()
                        .iter()
                        .filter(|&&(a, b)| a == 5 || b == 5)
                        .count();
                    standings.update(
                        &data.line,
                        &positions(&multi),
                        tick as f64 * f64::from(DELTA),
                        &[],
                    );
                }
                let covered: Vec<f64> = (0..12).map(|i| standings.laps_covered(i)).collect();
                eprintln!(
                    "held_car_on_grid laps_covered={covered:.3?} car7_avoided={avoided} contacts_with_held={contacts_with_held}"
                );
                assert!(multi.retirement(5).is_some());
                assert_eq!(multi.cars[5].velocity(), [0.; 4]);
                assert!(avoided, "car 7 never chose avoid");
                // About 80 m of line past the held car for every other car.
                for (i, &c) in covered.iter().enumerate() {
                    if i != 5 {
                        assert!(multi.retirement(i).is_none(), "car {i}");
                        assert!(c > covered[5] + 0.02, "car {i} at {c:.3} laps, held car at {:.3}", covered[5]);
                    }
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// P12 (docs/PERFORMANCE.md): the per-car stages that run on the compute
    /// pool give bit-identical results to the serial tick. A deforming
    /// 12-car AI race with breakable props and a car retired on the grid runs
    /// twice, serially and in parallel; every body and every car's vehicle
    /// record are compared tick by tick.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS / GRID_DEFORMATION_PARAMETERS"]
    fn twelve_car_race_is_identical_on_one_thread_and_many() {
        use crate::ai_driver::{AiData, AiDriver, NORMAL_DIFFICULTY, Other, Parameters, View};
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let table = read("GRID_CONTACT_DIRECTIONS");
                let events = Some(
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS"))
                        .unwrap(),
                );
                let deformation =
                    crate::deformation_parameters::read(&read("GRID_DEFORMATION_PARAMETERS"))
                        .unwrap();
                let route = crate::route::Route::new("tracks/europe/donington/route_0").unwrap();
                let data = AiData::load(root, route.path(), "touring", "lac").unwrap();
                let names: Vec<String> = (0..12).map(|i| format!("slot_{i:02}")).collect();
                let slots: Vec<&str> = names.iter().map(String::as_str).collect();
                let field = |parallel: bool| {
                    let mut multi = MultiRuntime::lacetti_deforming_on(
                        root,
                        &route,
                        &slots,
                        &table,
                        events,
                        Some(deformation.clone()),
                    )
                    .unwrap();
                    multi.enable_dynamic_props(root).unwrap();
                    multi.parallel = parallel;
                    let drivers: Vec<AiDriver> = (0..12)
                        .map(|i| {
                            let p = Parameters::new(&data, NORMAL_DIFFICULTY, |_| 1.).unwrap();
                            AiDriver::new(p, 0x5eed + i as u32)
                        })
                        .collect();
                    (multi, drivers)
                };
                let step = |(multi, drivers): &mut (MultiRuntime, Vec<AiDriver>), tick: u64| {
                    let others: Vec<Other> = multi
                        .cars
                        .iter()
                        .enumerate()
                        .map(|(i, c)| Other::of(i as u32 + 1, c))
                        .collect();
                    let mut controls: Vec<Controls> = (0..12)
                        .map(|i| {
                            let seen: Vec<Other> = others
                                .iter()
                                .enumerate()
                                .filter(|&(j, _)| j != i)
                                .map(|(_, o)| *o)
                                .collect();
                            let view = View::of(&multi.cars[i], multi.obstruction(i));
                            drivers[i].controls(&data, &view, &seen, DELTA)
                        })
                        .collect();
                    for (car, d) in multi.cars.iter_mut().zip(drivers.iter()) {
                        car.set_ai_packet(d.reverse_request());
                    }
                    // Car 5 fails in its vehicle stage and is held on the grid.
                    if tick == 1 {
                        controls[5].throttle = f32::NAN;
                    }
                    multi
                        .tick(&controls)
                        .unwrap_or_else(|e| panic!("tick {tick}: {e}"));
                };
                let words = |multi: &MultiRuntime| -> Vec<u32> {
                    let mut all: Vec<u32> = multi.bodies().iter().flatten().copied().collect();
                    for car in &multi.cars {
                        all.extend(&car.state.car.owner.vehicle);
                        all.extend(car.state.car.owner.physical);
                        all.extend(&car.state.car.frame.body);
                        if let Some(r) = &car.deformation_registration {
                            all.extend([r.bulk_calls as u32, r.records as u32]);
                        }
                    }
                    all
                };
                let (mut serial, mut parallel) = (field(false), field(true));
                let mut car_contacts = 0;
                // 1500 ticks, and at least 200 after two cars first touched.
                let mut end = 6000;
                for tick in 1..=6000 {
                    if tick > end {
                        break;
                    }
                    step(&mut serial, tick);
                    step(&mut parallel, tick);
                    assert_eq!(
                        serial.0.last_active, parallel.0.last_active,
                        "active contacts at tick {tick}"
                    );
                    assert!(words(&serial.0) == words(&parallel.0), "state at tick {tick}");
                    car_contacts += serial.0.last_car_contacts;
                    if end == 6000 && car_contacts > 0 {
                        end = (tick + 200).clamp(1500, 5999);
                    }
                }
                let threads = crate::parallel::threads();
                eprintln!(
                    "parallel_identity threads={threads} car_contacts={car_contacts} bodies={} retired={:?}",
                    serial.0.bodies().len(),
                    serial.0.retired.iter().map(Option::is_some).collect::<Vec<_>>()
                );
                assert!(threads > 1, "the compute pool has one thread");
                assert!(car_contacts > 0, "no car-to-car contact was compared");
                assert!(serial.0.retired[5].is_some());
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
