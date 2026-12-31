//! Source-only serial driving prototype of a purchased car (Lacetti by default)
//! on a purchased route (Donington by default). No saved native state.
//! The manager's single shared physical material and serial scheduling are explicit
//! prototype choices; body events are opt-in, full factory/deformation/racing external.
use crate::{
    car::Car, contact_surfaces::Surfaces, route::Route, source_physical, standard_car,
    track::Track,
};
use grid_formats::{
    binxml, car_collision, grid, handling_damage, jpk, tuning, vehicle, vehicle_properties,
};
use grid_math::SimMath;
use grid_world::{
    Error, grouped_physical_frame, impact_frame, rectangle_cull, spawn, suspension_prepare,
    vehicle_bridge, vehicle_force, vehicle_manager, vehicle_publication, vehicle_world,
};
use std::path::Path;

pub mod assists;
pub mod condition;
pub mod multi;
pub mod player_reset;
#[cfg(test)]
mod heat_tests;
#[cfg(test)]
mod loose_hinge_tests;
#[cfg(test)]
mod wheel_detach;

pub const DELTA: f32 = 0.016;
pub const GRAVITY: f32 = f32::from_bits(0x411c_f5c3);

type GeometryProvider<'a> = dyn FnMut(
        &mut [grid_world::contact_groups::Body],
        usize,
    ) -> Result<Vec<grid_world::contact_groups::Contact>, Error>
    + 'a;

enum Geometry<'a> {
    Callback(&'a mut GeometryProvider<'a>),
    Source(&'a crate::body_geometry::BodyGeometry),
    Deforming(&'a mut crate::body_geometry::BodyGeometry),
}

/// Cloning copies the live state; the start state for [`Runtime::reset`] and
/// the track geometry are shared (flashback checkpoints, docs/FLASHBACK.md).
#[derive(Clone)]
pub struct Runtime {
    pub state: vehicle_world::State,
    initial: std::sync::Arc<vehicle_world::State>,
    initial_cache: rectangle_cull::Cache,
    track: Track,
    surfaces: std::sync::Arc<Surfaces>,
    cache: rectangle_cull::Cache,
    pair: [usize; 2],
    pub ticks: u64,
    /// The car's grid slot and, for a car placed alone (no shared field),
    /// the formation stream after its own draw: Restart Race places it again
    /// from there ([`Self::regrid`], docs/START_FORMATION.md section 8).
    grid_slot: GridSlot,
    formation: Formation,
    /// Display-only accumulator copied with the rest of a Flashback checkpoint.
    dirt: f32,
    /// The race's starting dirt: a career car's carried level (0x656F80 →
    /// 0x63D2B0 pushes it onto the mud task, career/carry.rs), else zero.
    start_dirt: f32,
    /// Fresh body records from the last successful tick; diagnostics only.
    /// Failure preserves this count and reset clears it.
    pub last_body_contacts: usize,
    /// Occupied contact records of the last successful tick; presentation only.
    pub last_active_contacts: usize,
    /// Opt-in owned static-peer event route; parameters are private source data.
    pub body_events: Option<grid_world::body_impact::Parameters>,
    /// Explicit selected source deformation ownership, never inferred from raw flags.
    pub deformation_enabled: bool,
    /// The wheels' steering (cosine, sine) to draw instead of the simulated one:
    /// another player's car (`crate::remote_car::Remote::show_steering`).
    pub(crate) steering_shown: Option<[[f32; 2]; 4]>,
    pub deformation_registration: Option<grid_world::deformation_world::Registration>,
    initial_deformation_registration: Option<std::sync::Arc<grid_world::deformation_world::Registration>>,
    rigid_dents: RigidDents,
    /// Tyre and brake heat, an extra that is off by default ([`crate::heat`]).
    heat: Option<Box<crate::heat::Heat>>,
    lap_course: Option<std::sync::Arc<grid_world::lap_timing::Course>>,
    pub lap: Option<grid_world::lap_timing::State>,
    initial_lap: Option<grid_world::lap_timing::State>,
    pub lap_events: Vec<grid_world::lap_timing::Event>,
    /// Purchased route whose track, grid, boundary, props and gates are used.
    route: Route,
    /// Purchased car model whose tuning, description and deformation are used.
    car: Car,
    /// Player driver aids (see [`assists`]); the default is the earlier
    /// fixed configuration. Change with [`Runtime::set_assists`].
    pub assists: assists::Assists,
    /// Pending one-tick gear request and the tick it belongs to.
    shift: Option<(u64, assists::Shift)>,
    /// Pending one-tick AI control packet (the reverse byte +0x1E) and the
    /// tick it belongs to.
    ai_packet: Option<(u64, bool)>,
    /// Opt-in breakable route props (`enable_dynamic_props`).
    props: Option<crate::dynamic_props::PropWorld>,
    /// The body's cached direction with each route prop box it overlaps
    /// (the broadphase pairs' +0x10, `entity_geometry::PairDirections`).
    pub(crate) pair_directions: crate::entity_geometry::PairDirections,
    /// The boxes round the wheels of an open-wheel car.
    pub(crate) wheel_boxes: Option<crate::wheel_boxes::Boxes>,
    /// The same for the pairs with a prop piece or a lost part.
    piece_directions: std::sync::Arc<crate::dynamic_props::PieceDirections>,
    /// `collision_main` bounds of the car's `.ned` (description extents).
    hull: car_collision::Bounds,
    /// The car's NED loose-part levels; the wheel rule changes driving.
    loose_parts: crate::loose_parts::Config,
    /// Tyre and wheel node bounds of the car model, read with the body
    /// geometry; a lost wheel becomes a body of these extents.
    wheel_nodes: Option<std::sync::Arc<crate::loose_wheel::WheelNodes>>,
    /// Body part node bounds of the car model, read with the body geometry;
    /// a detached part becomes a body of these extents (loose_panel).
    panel_nodes: Option<std::sync::Arc<crate::loose_panel::PanelNodes>>,
    /// The car's parts object: zone totals and part states (9EC9B0).
    parts: crate::loose_parts::Parts,
    /// Driven by another program, which says what is broken (`condition`).
    foreign: bool,
    /// Time each detached panel's body has been turned over (loose_panel::settle).
    panel_tipping: std::collections::BTreeMap<usize, crate::loose_panel::Tipping>,
}

/// The bodies of the parts that came loose and of those that detached.
type PartBodies = (
    Vec<(&'static str, crate::loose_hinge::Hung)>,
    Vec<(&'static str, crate::loose_wheel::Spawn)>,
);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Controls {
    pub throttle: f32,
    pub brake: f32,
    /// Original signed command: positive turns toward local positive X (left).
    pub steering: f32,
    pub handbrake: bool,
}

/// Read-only presentation inputs in the same rear-left/right, front-left/right
/// order as source wheel initialization. Only the drawn lean goes back to the
/// physics ([`Runtime::lean_heights`]).
#[derive(Clone, Copy, Debug)]
pub struct WheelPose {
    pub anchor: [f32; 3],
    pub axis: [f32; 3],
    pub displacement: f32,
    pub steering: [f32; 2],
    pub phase: f32,
    /// Sideways shift of the centre and lean of the drawn wheel about the
    /// car's length ([`WheelLook`]); 0 in the physical pose.
    pub shift: f32,
    pub camber: f32,
    /// How far a damaged wheel's hub tilts now ([`WheelLook::tilt`]); 0 in the
    /// physical pose.
    pub wobble: f32,
    pub deformation_translation: [f32; 3],
    pub deformation_orientation: [[f32; 4]; 4],
}

fn sin_cos(angle: f32) -> (f32, f32) {
    (f64::from(angle).sim_sin() as f32, f64::from(angle).sim_cos() as f32)
}

impl WheelPose {
    /// The hub's rotation in the car (row vectors), which the caliper, disc,
    /// rim and tyre share (0x9FA6E0). In order: the bend of a damaged wheel,
    /// the lean, the wobble, the steering yaw. The wheel spins inside the hub.
    ///
    /// The wobble tilts the hub about its upright axis turned about the axle
    /// by half the wheel's angle, so it comes round once in two turns.
    pub fn hub(&self) -> [[f32; 4]; 4] {
        let (lean, upright) = sin_cos(self.camber);
        let leaning = [[upright, lean, 0., 0.], [-lean, upright, 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.]];
        let [cos, sin] = self.steering;
        let length = cos.sim_hypot(sin);
        let (cos, sin) = if length > 0. { (cos / length, sin / length) } else { (1., 0.) };
        let steered = [[cos, 0., -sin, 0.], [0., 1., 0., 0.], [sin, 0., cos, 0.], [0., 0., 0., 1.]];
        let mut hub = crate::loose_wheel::product(&self.deformation_orientation, &leaning);
        if self.wobble != 0. {
            let (along, up) = sin_cos(self.phase * 0.5);
            let [x, y, z] = [along * sin, up, along * cos];
            let (s, c) = sin_cos(self.wobble);
            let t = 1. - c;
            hub = crate::loose_wheel::product(&hub, &[
                [c + x * x * t, z * s + x * y * t, x * z * t - y * s, 0.],
                [x * y * t - z * s, c + y * y * t, x * s + y * z * t, 0.],
                [y * s + x * z * t, y * z * t - x * s, c + z * z * t, 0.],
                [0., 0., 0., 1.],
            ]);
        }
        crate::loose_wheel::product(&hub, &steered)
    }
}

/// How far a car lets a drawn wheel follow its suspension (0x9FA6E0, read
/// from the car's `.csv`; the physics uses none of it). Travel is positive
/// when the wheel comes up into its arch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelLook {
    /// The highest drawn travel (car +0x1F84 front, +0x1F88 rear).
    pub limit: f32,
    /// Per direction of travel, up and down (car +0x12EC.. front, +0x1304..
    /// rear): the way inwards per metre and per square metre, and the lean
    /// (rad) per metre.
    pub up: [f32; 3],
    pub down: [f32; 3],
    /// The lean at no travel (wheel +0xEC with car +0x1320 front, +0x131C
    /// rear); negative leans the top inwards.
    pub camber: f32,
    /// The wobble (rad) that the wheel's damage gives it (car +0xD1C0 +
    /// 0x18 * i, the handling damage's `maxWobbleAngle` at the most).
    pub wobble: f32,
}

impl Default for WheelLook {
    /// A wheel that follows its suspension upright.
    fn default() -> Self {
        Self { limit: f32::MAX, up: [0.; 3], down: [0.; 3], camber: 0., wobble: 0. }
    }
}

impl WheelLook {
    /// The drawn travel, sideways shift and lean of a wheel at `x` (left is
    /// positive) with the travel `travel`.
    pub fn place(&self, x: f32, travel: f32) -> (f32, f32, f32) {
        let travel = travel.min(self.limit);
        let [way, square, lean] = if travel < 0. { self.down } else { self.up };
        let inwards = travel.abs() * way + travel * travel * square;
        let camber = self.camber - lean * travel;
        if x >= 0. { (travel, -inwards, -camber) } else { (travel, inwards, camber) }
    }

    /// How far the hub of a damaged wheel tilts at `spin` rad/s: the whole
    /// wobble up to 2 rad/s, a fifth of it from 30 rad/s on (0x9FBCB3).
    pub fn tilt(&self, spin: f32) -> f32 {
        self.wobble * ((1. - (spin.abs() - 2.) * (1. / 28.)).clamp(0., 1.) * 0.8 + 0.2)
    }
}

/// The height of [`Runtime::lean_heights`] for a drawn wheel of `radius` whose
/// rim spans `width` along the axle from the wheel's centre (0x9FA6E0).
fn lean_height(wheel: &WheelPose, radius: f32, width: [f32; 2]) -> Option<f32> {
    // How far the wheel's axle points up. The hub carries it, not the wheel
    // spinning on it: every car has a caliper node.
    let up = wheel.hub()[0][1];
    // The rim's lower edge: along the axle to the side that points down, then
    // the radius straight down in the wheel's plane.
    let edge = if up < 0. { width[1] } else { width[0] };
    let reach = radius * (1. - up * up).max(0.).sqrt() - edge * up;
    let height = (radius - reach).clamp(-1., 1.);
    height.is_finite().then_some(height)
}

fn read(root: &Path, relative: &str, bound: u64) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    grid_formats::game_fs::open(root.join(relative)).map_err(|e| format!("{relative}: {e}"))?
        .take(bound + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > bound {
        return Err("source resource exceeds bound".into());
    }
    Ok(bytes)
}
fn word(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn value(b: &[u8], o: usize) -> f32 {
    f32::from_bits(word(b, o))
}

fn accumulate_dirt(old: f32, delta: f32, vehicle: &[u32], rate: impl Fn(u32) -> f32) -> f32 {
    let mut total = 0.;
    for i in 0..4 {
        let wheel = (0x1990 + i * 0x150) / 4;
        let omega = f32::from_bits(vehicle[wheel + 0x104 / 4]);
        if vehicle[wheel + 0xc8 / 4] != 0 && omega.abs() > 1. {
            total += rate(vehicle[wheel + 0xc0 / 4]);
        }
    }
    (old + (total * 0.25) * delta).clamp(0., 1.)
}

/// The 911's rear wheels, by hand from 0x9FA6E0: 5 cm at most, half of the
/// travel inwards on either side, and the top leans in.
#[test]
fn a_drawn_wheel_stops_at_its_limit_and_goes_inwards() {
    let look = WheelLook { limit: 0.05, up: [0.5, 0.2, 0.5], down: [0.3, 0., 0.1], camber: -0.02, wobble: 0. };
    let near = |a: (f32, f32, f32), b: (f32, f32, f32)| {
        (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6 && (a.2 - b.2).abs() < 1e-6
    };
    assert!(near(look.place(0.8, 0.12), (0.05, -0.0255, 0.045)), "{:?}", look.place(0.8, 0.12));
    assert!(near(look.place(-0.8, 0.12), (0.05, 0.0255, -0.045)));
    assert!(near(look.place(0.8, -0.1), (-0.1, -0.03, 0.01)), "{:?}", look.place(0.8, -0.1));
    assert!(near(WheelLook::default().place(0.8, 0.12), (0.12, 0., 0.)));
}

/// The words the look is read from are the car's own: the 911 stops at 5 cm
/// on both axles, the Zonda at 6 and 10 cm, a Lacetti (0 in its table) not at
/// all; and no car's wheel goes outwards.
#[test]
#[ignore = "requires GRID_GAME_ROOT purchased source"]
fn every_car_draws_its_wheels_by_its_own_table() {
    std::thread::Builder::new().stack_size(64 << 20).spawn(drawn_wheels_of_every_car).unwrap().join().unwrap();
}

#[cfg(test)]
fn drawn_wheels_of_every_car() {
    let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
    let route = crate::route::Route::default();
    for stem in crate::series::RACEABLE {
        let car = crate::car::Car::new(stem).unwrap();
        let mut runtime = Runtime::load(&root, &route, &car, "slot_00", 200679).unwrap();
        let looks: [WheelLook; 4] = std::array::from_fn(|i| runtime.wheel_look(i));
        assert_eq!((looks[0], looks[2]), (looks[1], looks[3]), "{stem}: left as right");
        let limits = (looks[2].limit, looks[0].limit);
        match stem {
            "911" => assert_eq!(limits, (0.05, 0.05)),
            "zon" => assert_eq!(limits, (0.06, 0.1)),
            "lac" => assert_eq!(limits, (1000., 1000.)),
            _ => assert!(limits.0 > 0. && limits.1 > 0., "{stem} {limits:?}"),
        }
        for look in looks {
            let (_, shift, _) = look.place(1., 0.04);
            assert!((-0.06..=0.).contains(&shift), "{stem} {look:?}");
            assert!((-0.2..=0.05).contains(&(look.camber - look.up[2] * 0.04)), "{stem} {look:?}");
        }
        for _ in 0..50 {
            runtime.tick(Controls { throttle: 0., brake: 1., steering: 0., handbrake: true }).unwrap();
        }
        for (drawn, physical) in runtime.drawn_wheels().iter().zip(runtime.wheels()) {
            // Standing still, the drawn wheel stays where the road is.
            let lifted = drawn.displacement - physical.displacement.min(runtime.wheel_look(0).limit);
            assert!(lifted.abs() < 0.03, "{stem} {} {}", drawn.displacement, physical.displacement);
            assert_eq!((physical.shift, physical.camber), (0., 0.));
        }
    }
}

#[test]
fn a_leaning_wheel_stands_on_the_edge_of_its_rim() {
    let wheel = |camber: f32, phase: f32, orientation| WheelPose {
        anchor: [0.8, 0., 1.],
        axis: [0., 1., 0.],
        displacement: 0.,
        steering: [1., 0.],
        phase,
        shift: 0.,
        camber,
        wobble: 0.,
        deformation_translation: [0.; 3],
        deformation_orientation: orientation,
    };
    let straight = [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.]];
    let height = |camber, phase| lean_height(&wheel(camber, phase, straight), 0.33, [-0.12, 0.03]).unwrap();
    assert_eq!(height(0., 2.), 0.);
    // The top leans in on the left side: the inner edge is the lower one.
    let expected = |lean: f32, edge: f32| 0.33 - 0.33 * lean.sim_cos() - edge * lean.sim_sin();
    assert!((height(0.04, 1.) - expected(0.04, 0.12)).abs() < 1e-6);
    assert!((height(-0.04, 1.) - expected(0.04, 0.03)).abs() < 1e-6);
    // A bent axle leans the same way however far the wheel has turned.
    let (sin, cos) = 0.05_f32.sim_sin_cos();
    let bent = [[cos, sin, 0., 0.], [-sin, cos, 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.]];
    for phase in [0., std::f32::consts::FRAC_PI_2, std::f32::consts::PI] {
        let turned = lean_height(&wheel(0., phase, bent), 0.33, [-0.12, 0.03]).unwrap();
        assert!((turned - expected(0.05, 0.12)).abs() < 1e-6);
    }
}

/// By hand from 0x9FBCB3: the tilt falls with the spin, goes round with half
/// the wheel's angle, and the axle leans by all of it when it points up.
#[test]
fn a_damaged_wheel_wobbles_once_in_two_turns() {
    use std::f32::consts::{PI, TAU};
    let look = WheelLook { wobble: 0.225, ..Default::default() };
    for (spin, part) in [(0., 1.), (-2., 1.), (16., 0.6), (-30., 0.2), (200., 0.2)] {
        assert!((look.tilt(spin) - 0.225 * part).abs() < 1e-6, "{spin}");
    }
    assert_eq!(WheelLook::default().tilt(0.), 0.);
    let at = |phase: f32, yaw: f32| WheelPose {
        anchor: [0.8, 0., 1.],
        axis: [0., 1., 0.],
        displacement: 0.,
        steering: [yaw.sim_cos(), yaw.sim_sin()],
        phase,
        shift: 0.,
        camber: 0.,
        wobble: 0.2,
        deformation_translation: [0.; 3],
        deformation_orientation: std::array::from_fn(|i| std::array::from_fn(|j| f32::from(i == j))),
    };
    let axle = |phase| -> [f32; 3] { at(phase, 0.).hub()[0][..3].try_into().unwrap() };
    let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5);
    let (s, c) = 0.2_f32.sim_sin_cos();
    // Sideways, up, the other way, down, and round again after two turns.
    for (phase, expected) in [(0., [c, 0., -s]), (PI, [c, s, 0.]), (TAU, [c, 0., s]), (3. * PI, [c, -s, 0.]), (2. * TAU, [c, 0., -s])] {
        assert!(near(axle(phase), expected), "{phase} {:?}", axle(phase));
    }
    // It stays a rotation in a bend, and an axle pointing up moves the car.
    let hub = at(1.3, 0.5).hub();
    for i in 0..3 {
        for j in 0..3 {
            let dot: f32 = (0..3).map(|k| hub[i][k] * hub[j][k]).sum();
            assert!((dot - f32::from(i == j)).abs() < 1e-5);
        }
    }
    let height = |phase| lean_height(&at(phase, 0.), 0.33, [-0.12, 0.03]).unwrap();
    assert!(height(0.).abs() < 1e-6);
    assert!((height(PI) - (0.33 - 0.33 * c - 0.12 * s)).abs() < 1e-6);
}

/// Purchased cars stand at the original's recorded heights (+0x140 of the
/// standing 911 and DBR9), and every car gets a small one. All rims of the 390,
/// ccx and je4 and the front ones of the Saleen and cha lie outside their
/// node's origin, which lowers those cars instead.
#[test]
#[ignore = "requires GRID_GAME_ROOT"]
fn leaning_wheels_lift_every_car() {
    let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
    for stem in crate::series::RACEABLE {
        let car = crate::car::Car::new(stem).unwrap();
        let nodes = crate::loose_wheel::WheelNodes::read(&root, &car).unwrap();
        let runtime = Runtime::load(&root, &crate::route::Route::default(), &car, "slot_00", 200679).unwrap();
        let heights: [f32; 4] = std::array::from_fn(|i| {
            let wheel = runtime.wheel_look(i).place(runtime.wheels()[i].anchor[0], 0.);
            let radius = f32::from_bits(runtime.state.car.owner.vehicle[(0x1990 + i * 0x150 + 0xe0) / 4]);
            lean_height(&WheelPose { camber: wheel.2, ..runtime.wheels()[i] }, radius, nodes.widths[i]).unwrap()
        });
        println!("{stem} heights {heights:?} widths {:?}", nodes.widths);
        assert!(heights.iter().all(|h| (-0.015..=0.01).contains(h)), "{stem} {heights:?}");
        let recorded = match stem {
            "911" => Some([-0.00245, -0.00484]),
            "dbr" => Some([-0.00656, -0.01016]),
            _ => None,
        };
        if let Some([rear, front]) = recorded {
            for (i, h) in heights.into_iter().enumerate() {
                let expected = if i < 2 { rear } else { front };
                assert!((h - expected).abs() < 0.0002, "{stem} {i} {h} {expected}");
            }
        }
    }
}

#[test]
fn dirt_averages_over_all_four_wheels_and_requires_live_contact_and_spin() {
    let mut vehicle = vec![0; (0x1990 + 4 * 0x150) / 4];
    for (i, (omega, present)) in [(2_f32, true), (-7., true), (1., true), (10., false)]
        .into_iter()
        .enumerate()
    {
        let wheel = (0x1990 + i * 0x150) / 4;
        vehicle[wheel + 0x104 / 4] = omega.to_bits();
        vehicle[wheel + 0xc0 / 4] = i as u32 + 1;
        vehicle[wheel + 0xc8 / 4] = u32::from(present);
    }
    let rate = |token| [0., 0.125, 0.375, 0.5, 1.][token as usize];
    assert_eq!(accumulate_dirt(0., 1., &vehicle, rate), 0.125);
    assert_eq!(accumulate_dirt(0.9375, 1., &vehicle, rate), 1.);
}
/// [`Runtime::ground_below`] on a track.
fn ground_below(track: &Track, point: [f32; 3]) -> Option<f32> {
    let mut cache = grid_world::rectangle_cull::Cache::default();
    let (start, end) = (point[1] + 0.5, point[1] - 100.);
    let hit = track
        .query(
            [point[0], start, point[2], 1.],
            [point[0], end, point[2], 1.],
            &mut cache,
        )
        .ok()?
        .hit?;
    Some(start + (end - start) * hit.contact.fraction)
}
fn byte(b: &mut [u32], o: usize, v: u8) {
    let shift = o % 4 * 8;
    b[o / 4] = (b[o / 4] & !(255 << shift)) | (u32::from(v) << shift);
}

/// Ground-placement wheels of 0x9DE4E0: anchor, radius (+E0) and the
/// current vertical displacement (+40).
fn placement_wheels(owner: &[u32]) -> [spawn::Wheel; 4] {
    std::array::from_fn(|i| {
        let w = (0x1990 + i * 0x150) / 4;
        spawn::Wheel {
            position: std::array::from_fn(|j| f32::from_bits(owner[w + j])),
            radius: f32::from_bits(owner[w + 0xe0 / 4]),
            vertical_displacement: f32::from_bits(owner[w + 0x40 / 4]),
        }
    })
}

/// Physical body words a re-placement writes (pose setter 0xA696F0 and the
/// velocity setters): published copy +40, derived +D0/+110, center +190,
/// published +1D0, angular +210 and linear velocity +220.
const PLACED_WORDS: [std::ops::Range<usize>; 3] = [
    0x40 / 4..0x80 / 4,
    0xd0 / 4..0x150 / 4,
    0x190 / 4..0x230 / 4,
];

/// Seed of the grid manager's generator (+0x24C): its constructor 0x916DB0
/// seeds it with 0x12345678 and nothing reseeds it [D, docs/START_FORMATION.md].
pub const FORMATION_SEED: u32 = 0x1234_5678;

/// The start formation's random stream: one per placed field. Every car the
/// original places through 0x915270 in mode one (all race, rolling, touge,
/// test-drive and drift-intro groups) draws a lateral offset from it, in
/// placement order, when its slot is wider than the car.
#[derive(Clone)]
pub struct Formation {
    rng: crate::series::Mt,
}

impl Default for Formation {
    fn default() -> Self {
        Self { rng: crate::series::Mt::new(FORMATION_SEED) }
    }
}

impl Formation {
    /// 0x915270 mode one: the offset along B - A, `float(-slack, slack)`
    /// (0xA683B0, `lo + u * (hi - lo)` with `u = genrand * 2^-32`, x87; the
    /// port computes in f64), where `slack` is half the slot width less the
    /// car's half width. No draw and 0 when the car fills the slot.
    pub fn lateral(&mut self, marker: &grid::Marker, half_width: f32) -> Result<f32, Error> {
        Ok(self.draw(marker, half_width)?.unwrap_or(0.))
    }

    /// [`Self::lateral`], `None` when the car fills the slot (no draw).
    pub fn draw(&mut self, marker: &grid::Marker, half_width: f32) -> Result<Option<f32>, Error> {
        let Some(slack) = spawn::reference_lateral_slack(marker.corners, half_width)? else {
            return Ok(None);
        };
        let (lo, hi) = (f64::from(-0.0 - slack), f64::from(slack));
        let u = f64::from(self.rng.next_u32()) * (1. / 4_294_967_296.);
        Ok(Some((lo + u * (hi - lo)) as f32))
    }
}

/// A car's grid slot, kept for Restart Race ([`Runtime::regrid`]).
#[derive(Clone, Copy)]
struct GridSlot {
    raw_transform: [f32; 16],
    corners: [[f32; 3]; 3],
    center: [f32; 3],
    forward: [f32; 3],
}

impl GridSlot {
    fn of(m: &grid::Marker) -> Self {
        Self { raw_transform: m.raw_transform, corners: m.corners, center: m.center, forward: m.forward }
    }

    fn marker(&self) -> grid::Marker {
        grid::Marker {
            raw_transform: self.raw_transform,
            corners: self.corners,
            center: self.center,
            forward: self.forward,
        }
    }
}

fn grounded_grid_pose(
    track: &Track,
    owner: &[u32],
    marker: &grid::Marker,
    front_extent: f32,
    lateral: f32,
    cache: &mut rectangle_cull::Cache,
) -> Result<[f32; 16], Error> {
    let center = spawn::reference_front_aligned_center(marker.corners, front_extent, lateral)?;
    let heading = std::array::from_fn(|i| marker.corners[0][i] - marker.corners[2][i]);
    Ok(spawn::align_with_normalization(
        center,
        heading,
        placement_wheels(owner),
        spawn::Normalization::ReferenceSse,
        |x, z, upper, lower| {
            Ok(track
                .query([x, upper, z, 1.], [x, lower, z, 1.], cache)?
                .hit
                .map(|hit| upper - (upper - lower) * hit.contact.fraction))
        },
    )?
    .matrix())
}

/// Copy the words a re-placement wrote from `placed` into `body`.
pub(crate) fn apply_placement(
    body: &mut grid_world::contact_groups::Body,
    placed: &grid_world::contact_groups::Body,
) {
    for range in PLACED_WORDS {
        body[range.clone()].copy_from_slice(&placed[range]);
    }
}

/// A car re-placed at rest: its car words, physical body and query cache.
pub(crate) struct Placement {
    vehicle: grid_world::vehicle_record::Record,
    physical: grid_world::contact_groups::Body,
    cache: rectangle_cull::Cache,
}

impl Runtime {
    /// Source terminal wheel state; ordinal order is rear L/R, front L/R.
    /// Status 3 disables driving controls on the following synchronization,
    /// while the physical simulation and reset remain active.
    /// The wheel of terminal damage: status 3 (9F2F80, wheel damage above
    /// terminalDamagePercentage) or 4 (9E65B0, a detached wheel).
    pub fn terminal_wheel(&self) -> Option<usize> {
        let b = &self.state.car.owner.vehicle;
        matches!(b[0xd234 / 4], 3 | 4).then_some((b[0xd238 / 4] & 255) as usize)
    }
    /// Out by an engine failure (status 5): a body impact above
    /// `terminalDamageSpeed` (0xA032F5, `deformation_publication`).
    pub fn engine_failed(&self) -> bool {
        self.state.car.owner.vehicle[0xd234 / 4] == 5
    }
    /// Terminal damage of any kind: a wheel (3, 4) or the engine (5).
    pub fn wrecked(&self) -> bool {
        matches!(self.state.car.owner.vehicle[0xd234 / 4], 3..=5)
    }
    /// Disqualify the car: 0x9E64E0(6, 0) sets the handling status +0x444 to
    /// 6 (from a running car, status 7) and its argument byte +0x448 to 0;
    /// the next synchronisation disables the controls as for terminal
    /// damage (vehicle_sync, status != 7) [V]. The gate's other conditions
    /// (+0x214, +0x442, 0xA14E40) are not modelled [I]. Returns whether the
    /// status changed.
    pub fn disqualify(&mut self) -> bool {
        let b = &mut self.state.car.owner.vehicle;
        if b[0xd234 / 4] != 7 {
            return false;
        }
        b[0xd234 / 4] = 6;
        b[0xd238 / 4] &= !0xff;
        true
    }
    /// Disqualified (status 6, [`Self::disqualify`]).
    pub fn disqualified(&self) -> bool {
        self.state.car.owner.vehicle[0xd234 / 4] == 6
    }
    /// The car is out of the running: its handling status +0x444 is not 7
    /// (0x99A720 `[ecx+0x444] != 7`): terminal wheel damage (3), a lost
    /// wheel (4), an engine failure (5) or a disqualification
    /// (6). The original copies it into the AI car-state byte +0xE3 every
    /// update (0x401080, from 0x406F50) [V].
    pub fn not_running(&self) -> bool {
        self.state.car.owner.vehicle[0xd234 / 4] != 7
    }
    /// Whether the terminal damage is a lost wheel (status 4).
    pub fn lost_wheel(&self) -> bool {
        self.state.car.owner.vehicle[0xd234 / 4] == 4
    }

    /// Brake temperatures in Kelvin, in the same source-wheel order as `wheels`.
    pub fn brake_temperatures(&self) -> [f32; 4] {
        let body = &self.state.car.owner.vehicle;
        std::array::from_fn(|i| f32::from_bits(body[(0x1990 + i * 0x150 + 0x13c) / 4]))
    }

    pub fn dirt(&self) -> f32 {
        self.dirt
    }

    /// Starts this race (and every reset of it) at `dirt`, clamped to 0..1:
    /// the career's carried level (0x63D2B0 sets the mud task's starting
    /// scalar; 0x9AC080 accumulates on top of it).
    pub fn set_start_dirt(&mut self, dirt: f32) {
        let dirt = if dirt.is_finite() { dirt.clamp(0., 1.) } else { 0. };
        self.start_dirt = dirt;
        self.dirt = dirt;
    }

    fn accumulate_dirt(&mut self) {
        // 0x009AC080 reads the selected ray's material only for contacting,
        // rotating wheels. +C8 is presence in the port; the material key is +C0.
        // The original uses the variable frame step; the port samples each
        // committed simulation step to keep replay and Flashback deterministic.
        self.dirt = accumulate_dirt(
            self.dirt,
            DELTA,
            &self.state.car.owner.vehicle,
            |token| self.surfaces.vehicle_dirt_rate(token),
        );
    }

    pub fn wheels(&self) -> [WheelPose; 4] {
        let b = &self.state.car.owner.vehicle;
        let f = |o: usize| f32::from_bits(b[o / 4]);
        std::array::from_fn(|i| {
            let w = 0x1990 + i * 0x150;
            let c = 0x3d0 + i * 0x170;
            WheelPose {
                anchor: std::array::from_fn(|j| f(w + j * 4)),
                axis: std::array::from_fn(|j| f(c + 0x50 + j * 4)),
                displacement: f(w + 0x40).min(f(w + 0x4c)),
                steering: [f(w + 0x20), f(w + 0x24)],
                phase: f(w + 0x110),
                shift: 0.,
                camber: 0.,
                wobble: 0.,
                deformation_translation: std::array::from_fn(|a| {
                    if self.deformation_enabled {
                        f(0x1650 + i * 16 + a * 4)
                    } else {
                        0.
                    }
                }),
                deformation_orientation: std::array::from_fn(|a| {
                    std::array::from_fn(|j| {
                        if self.deformation_enabled {
                            f(0x1690 + i * 64 + a * 16 + j * 4)
                        } else if a == j {
                            1.
                        } else {
                            0.
                        }
                    })
                }),
            }
        })
    }

    /// The drawn placement of wheel `i` (0x9FA6E0).
    pub fn wheel_look(&self, i: usize) -> WheelLook {
        let b = &self.state.car.owner.vehicle;
        let f = |o: usize| f32::from_bits(b[o / 4]);
        let front = f(0x1990 + i * 0x150 + 8) > 0.;
        let row = |o: usize| [f(o), f(o + 4), f(o + 8)];
        let (limit, curves, camber) = if front { (0x1f84, 0x12ec, 0x1320) } else { (0x1f88, 0x1304, 0x131c) };
        let look = WheelLook {
            limit: f(limit),
            up: row(curves),
            down: row(curves + 12),
            camber: f(0x1990 + i * 0x150 + 0xec) + f(camber),
            wobble: f(0xd1c0 + i * 0x18),
        };
        let words = look.up.iter().chain(&look.down).chain([&look.limit, &look.camber, &look.wobble]);
        if words.into_iter().all(|v| v.is_finite()) { look } else { WheelLook::default() }
    }

    /// The travel at which each drawn wheel stands on its road (0x9FA6E0):
    /// the physical one with the floor lift (wheel +0x40, +0x44) less the way
    /// that the drawn body's sway (car +0x10) moves the wheel's anchor along
    /// the body's up axis.
    pub fn road_travel(&self) -> [f32; 4] {
        let b = &self.state.car.owner.vehicle;
        let f = |o: usize| f32::from_bits(b[o / 4]);
        let pose = self.pose();
        let turn = |v: [f32; 3], m: &dyn Fn(usize, usize) -> f32| -> [f32; 3] {
            std::array::from_fn(|c| v[0] * m(0, c) + v[1] * m(1, c) + v[2] * m(2, c))
        };
        // As the camera's model frame: rows that are no rotation turn nothing.
        let rigid = (0..3).all(|r| {
            let length: f32 = (0..3).map(|c| f(0x10 + r * 16 + c * 4).powi(2)).sum();
            (length - 1.).abs() < 1e-3
        });
        std::array::from_fn(|i| {
            let w = 0x1990 + i * 0x150;
            let at = turn([f(w), f(w + 4), f(w + 8)], &|r, c| pose[r * 4 + c]);
            let swayed = turn(at, &|r, c| f(0x10 + r * 16 + c * 4));
            let sway: f32 = (0..3).map(|c| (swayed[c] - at[c]) * pose[4 + c]).sum();
            f(w + 0x40) + f(w + 0x44) - if rigid { sway } else { 0. }
        })
    }

    /// Wheel +0x140, the height that the suspension's road contact takes off:
    /// how much less an upright wheel of the radius +0xE0 reaches down than the
    /// drawn, leaning one, whose rim stands on its lower edge. The scene update
    /// writes it for every attached wheel (0x9FD71F) and the next step reads
    /// it, so the look of a wheel does move the car (docs/DRAWN_WHEELS.md).
    /// `None` keeps the wheel's value: a lost wheel, or no model read.
    fn lean_heights(&self) -> [Option<f32>; 4] {
        let Some(nodes) = &self.wheel_nodes else {
            return [None; 4];
        };
        let b = &self.state.car.owner.vehicle;
        let wheels = self.drawn_wheels();
        std::array::from_fn(|i| {
            if (b[(0x22e4 + i) / 4] >> ((0x22e4 + i) % 4 * 8)) & 255 != 0 {
                return None;
            }
            let radius = f32::from_bits(b[(0x1990 + i * 0x150 + 0xe0) / 4]);
            lean_height(&wheels[i], radius, nodes.widths[i])
        })
    }

    /// The wheels as the original draws them (0x9FA6E0): on the road
    /// ([`Self::road_travel`]), placed by the car's [`WheelLook`]. For
    /// drawing and for [`Self::lean_heights`]; tyre marks, smoke and the rest
    /// of the physics keep [`Self::wheels`].
    pub fn drawn_wheels(&self) -> [WheelPose; 4] {
        let travel = self.road_travel();
        let mut wheels = self.wheels();
        for (i, wheel) in wheels.iter_mut().enumerate() {
            let look = self.wheel_look(i);
            (wheel.displacement, wheel.shift, wheel.camber) = look.place(wheel.anchor[0], travel[i]);
            wheel.wobble =
                look.tilt(f32::from_bits(self.state.car.owner.vehicle[(0x1990 + i * 0x150 + 0x104) / 4]));
            wheel.steering = self.drawn_steering(i);
        }
        wheels
    }

    /// Wheel `i`'s cosine and sine of its steering as drawn.
    pub fn drawn_steering(&self, i: usize) -> [f32; 2] {
        let w = (0x1990 + i * 0x150 + 0x20) / 4;
        let own = &self.state.car.owner.vehicle[w..w + 2];
        self.steering_shown.map_or_else(|| [f32::from_bits(own[0]), f32::from_bits(own[1])], |shown| shown[i])
    }

    /// Draw the wheels as this steering command turns them without the steering
    /// aid; `None`: as simulated. The physics does not read it.
    pub(crate) fn show_steering(&mut self, command: Option<f32>) {
        self.steering_shown =
            command.and_then(|c| grid_world::vehicle_controls::wheels_steered(&self.state.car.owner.vehicle, self.pair, c).ok());
    }

    /// Load purchased source files directly. The selected assisted automatic
    /// preferences/readiness and serial manager configuration are supplied here,
    /// rather than pretending to execute the original resource/preferences layer.
    pub fn lacetti(root: &Path, slot: &str, seed: u32) -> Result<Self, Box<dyn std::error::Error>> {
        Self::lacetti_on(root, &Route::default(), slot, seed)
    }

    /// As [`Self::lacetti`], on the grid slot of the given route.
    pub fn lacetti_on(
        root: &Path,
        route: &Route,
        slot: &str,
        seed: u32,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::load(root, route, &Car::default(), slot, seed)
    }

    /// The given purchased car on the grid slot of the given route, placed
    /// as the first car of a fresh [`Formation`].
    pub fn load(
        root: &Path,
        route: &Route,
        model: &Car,
        slot: &str,
        seed: u32,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::load_in_formation(root, route, model, slot, seed, &mut Formation::default(), &mut None)
    }

    /// As [`Self::load`], drawing the slot's lateral offset from the field's
    /// shared `formation`. The field's first car reads the route's `track`,
    /// the others share its geometry.
    pub fn load_in_formation(
        root: &Path,
        route: &Route,
        model: &Car,
        slot: &str,
        seed: u32,
        formation: &mut Formation,
        track: &mut Option<Track>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        if !slot.starts_with("slot_")
            || slot.len() > 32
            || !slot.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        {
            return Err("invalid grid slot".into());
        }
        let csv_bytes = read(root, &model.file(".csv"), 4 * 1024 * 1024)?;
        let csv = tuning::read(&csv_bytes)?;
        if csv.rows.len() != 1 {
            return Err("expected one car tuning row".into());
        }
        let properties = vehicle_properties::read(&csv.rows[0], 0x2008)?;
        let ned_bytes = read(root, &model.file(".ned"), 16 * 1024 * 1024)?;
        let ned = binxml::read(&ned_bytes)?;
        let geometry = vehicle::read_wheel_geometry(&ned)?;
        let loose_parts = crate::loose_parts::Config::from_ned(&ned)?;
        let widths_node = ned
            .elements
            .iter()
            .find(|e| e.name == "WHEELS")
            .ok_or("missing wheels")?;
        let mut widths = [0.; 4];
        for (slot, name) in widths.iter_mut().zip([
            "m_rear_l_width",
            "m_rear_r_width",
            "m_front_l_width",
            "m_front_r_width",
        ]) {
            *slot = widths_node
                .attributes
                .iter()
                .find(|(k, _)| *k == name)
                .ok_or("missing width")?
                .1
                .parse::<f64>()? as f32;
        }
        let archive_bytes = read(root, "raceload.jpk", 256 * 1024 * 1024)?;
        let archive = jpk::inspect(&archive_bytes)?;
        let hdm = archive
            .entries
            .iter()
            .find(|e| e.name == b"standard.hdm")
            .ok_or("missing Standard HDM")?;
        if hdm.uncompressed_size as usize != hdm.stored_data.len() {
            return Err("compressed HDM unsupported".into());
        }
        let settings =
            handling_damage::read_configuration(&archive_bytes[hdm.stored_data.clone()])?;
        let mut car = standard_car::initialize_with_outer_wheels(
            &properties,
            geometry,
            widths,
            GRAVITY,
            seed,
        )?;
        car.configure_suspension(geometry)?;
        car.configure_damage_regions(&ned)?;
        car.configure_handling(&settings, true)?;
        car.reset_engine();
        // The reset A09CE0 calls 996AD0 after 996C70; the car's loader seed
        // stands in for the CRT state, so each car gets its own tables [I].
        car.fill_chassis_noise(seed);
        let mut owner = car.bytes().to_vec();
        owner.resize(source_physical::CAR_BYTES, 0);
        let factory = source_physical::initialize(
            &owner,
            std::array::from_fn(|i| value(properties.bytes(), 0x130 + 4 * i)),
            0,
            0,
        )?;
        let mut owner: Vec<u32> = factory.car[..0x21000]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|w| u32::from_le_bytes(*w))
            .collect();
        // Explicit owned wrapper/shape identities, assisted automatic boot contract.
        owner[0xdb0 / 4] = 0;
        owner[0xdc8 / 4] = 1;
        owner[0x3d0 / 4] = 1f32.to_bits();
        // Observed outer A0E880 defaults preserved by the Standard constructor:
        // history factor and engine torque multiplier. Zero torque multiplier
        // leaves only idle/drag behavior despite an otherwise exact update.
        owner[0x2fc / 4] = 1f32.to_bits();
        owner[0x188c / 4] = 1f32.to_bits();
        // The default car setup's downforce and drag (F414).
        standard_car::apply_default_downforce_setup(&mut owner);
        standard_car::apply_default_wheel_setup(&mut owner);
        let shape = car_collision::read(&ned)?;
        standard_car::cap_suspension_travel(&mut owner, shape.bounds.min[1])?;
        // Running engine on the grid. The native no-input stationary reference
        // (F275 stationary-idle01) holds 232.6573..232.6873, the idle governor
        // target idle*1.01 that the reconstructed post-force stage maintains
        // once reached. Reset A0C9F0 zeroes RPM; a zero start only cranks after
        // throttle, delaying a standing start by about one second.
        let idle = f32::from_bits(owner[0x17a8 / 4]) * f32::from_bits(0x3f81_47ae);
        if !(idle.is_finite() && idle > 0.) {
            return Err("invalid source idle engine speed".into());
        }
        owner[0x1894 / 4] = idle.to_bits();
        owner[0x1f00 / 4] = idle.to_bits();
        // The runtime already owns all four wheel records by ordinal. The
        // context initializer's explicit relative owner links are not addresses
        // to retain or follow at this pointer-free contact boundary.
        for i in 0..4 {
            let o = (0x3d0 + i * 0x170 + 0x178) / 4;
            if owner[o] != (0x1990 + i * 0x150) as u32 {
                return Err("invalid initialized suspension wheel identity".into());
            }
            owner[o] = 0;
        }
        byte(&mut owner, 4, 0);
        byte(&mut owner, 0x1970, 1);
        byte(&mut owner, 0x1971, 1);
        // Explicit keyboard preference: brake selects reverse near rest; the
        // original automatic control helper consumes the two raw pedal slots.
        byte(&mut owner, 0x1972, 1);
        byte(&mut owner, 0x20fb4, 1);
        let mut physical: [u32; 0x424 / 4] = factory.physical.body[..0x424 / 4].try_into().unwrap();
        for o in [0x32c, 0x334, 0x338, 0x33c, 0x340] {
            physical[o / 4] = 0;
        }
        let track = match track {
            Some(track) => track.clone(),
            None => {
                let bytes = read(root, &route.file("track.jpk"), 256 * 1024 * 1024)?;
                track.insert(Track::read(&bytes)?).clone()
            }
        };
        let surfaces = Surfaces::read(&read(root, "surface_materials.xml", 16 * 1024 * 1024)?)?;
        let marker = crate::start_grid::StartGrid::read(root, route)?.slot(slot)?;
        let front_extent = shape.bounds.max[2] + f32::from_bits(owner[0x1638 / 4]);
        let mut cache = rectangle_cull::Cache::default();
        let lateral = formation.lateral(&marker, shape.bounds.max[0])?;
        let pose = grounded_grid_pose(&track, &owner, &marker, front_extent, lateral, &mut cache)?;
        owner[0x15e0 / 4..0x1620 / 4].copy_from_slice(&pose.map(f32::to_bits));
        let bridge = vehicle_bridge::calculate(
            &vehicle_bridge::State {
                physical,
                vehicle: suspension_prepare::State {
                    words: owner[..vehicle_force::BODY_WORDS].try_into().unwrap(),
                },
                shapes: Vec::new(),
            },
            &vehicle_bridge::Settings {
                notify: true,
                advance: None,
                correction: None,
                group_head: false,
            },
        )?
        .written;
        owner[..vehicle_force::BODY_WORDS].copy_from_slice(&bridge.vehicle.words);
        physical = bridge.physical;
        let pair =
            std::array::from_fn(|i| ((owner[(0x21cc + 4 * i) / 4] - 0x1990) / 0x150) as usize);
        // Solver settings captured live from the running original (Lacetti /
        // Donington race, world +788 block, WORLD_STEPPING_RESEARCH.md): globalCFM 0,
        // globalERP 0.2, minPenetrationDepth 0.003, quickStepW 1.0, 5 iterations;
        // first-order correction CFM 0, ERP 1.0, min penetration/constraint error
        // 0.02, W 1.0, 3 iterations. Indices 9/10 (angular scale/threshold) unchanged.
        let manager = grouped_physical_frame::Manager {
            parameters: [DELTA, 1., 1., 1., 1., 0., 0.2, 0.003, 1., 0.2, 0.2],
            gravity: [0., -GRAVITY, 0., 0.],
            correction: Some(impact_frame::Correction {
                iterations: 3,
                softness: 0.,
                scale: 1.,
                threshold: 0.02,
                relaxation: 1.,
            }),
            // Purchased surface_materials.xml row for the car body (CAR_). Every
            // barrier/track key it meets on Donington (CONC, PLAS, SIGN, SHTC,
            // ROCK, FENC, WALL, TARM) has the same solver values: restitution 0,
            // friction 0.4, cfm 0.01, correction velocity 1, no softness, dynamic
            // threshold 10, so the mixed pair equals this row. Formerly an authored
            // restitution-0.3 soft material.
            // The second one is for the boxes round open wheels (friction 0.1).
            materials: vec![surfaces.physical(*b"CAR_")?.1, surfaces.physical(*b"CARW")?.1],
            rows: vec![[0; 48]; 16],
            capacity: 16,
            iterations: 5,
            ends: [0; 4],
            properties: vec![(
                f32::from_bits(physical[0x3f4 / 4]),
                std::array::from_fn(|i| {
                    std::array::from_fn(|j| f32::from_bits(physical[0x150 / 4 + 4 * i + j]))
                }),
            )],
            workspace: vec![[[0.; 4]; 2]],
            cached_pair: None,
            cached_material: [0.; 13],
            park: None,
            parked: 0,
        };
        let state = vehicle_world::from_registered(
            vehicle_manager::State {
                frame: Box::new(vehicle_force::Frame {
                    body: owner[..vehicle_force::BODY_WORDS].try_into().unwrap(),
                    view: [0; vehicle_force::VIEW_WORDS],
                    solver: [0; 884],
                    driven: car.driven,
                    material_multipliers: [None; 4],
                    diagnostics: [0.; 8],
                }),
                owner: vehicle_publication::State {
                    damage_random_state: Some(car.random_state),
                    vehicle: owner.into(),
                    physical,
                },
            },
            manager,
            track.shape_count(),
        )?;
        Ok(Self {
            initial: std::sync::Arc::new(state.clone()),
            initial_cache: cache,
            state,
            track,
            surfaces: std::sync::Arc::new(surfaces),
            cache,
            pair,
            ticks: 0,
            grid_slot: GridSlot::of(&marker),
            formation: formation.clone(),
            dirt: 0.,
            start_dirt: 0.,
            last_body_contacts: 0,
            last_active_contacts: 0,
            body_events: None,
            deformation_enabled: false,
            steering_shown: None,
            deformation_registration: None,
            initial_deformation_registration: None,
            rigid_dents: RigidDents::default(),
            heat: None,
            lap_course: None,
            lap: None,
            initial_lap: None,
            lap_events: Vec::new(),
            route: route.clone(),
            car: model.clone(),
            assists: assists::Assists::default(),
            foreign: false,
            shift: None,
            ai_packet: None,
            props: None,
            pair_directions: Default::default(),
            wheel_boxes: None,
            piece_directions: Default::default(),
            hull: shape.bounds,
            loose_parts,
            wheel_nodes: None,
            panel_nodes: None,
            parts: Default::default(),
            panel_tipping: Default::default(),
        })
    }

    /// Stage controls, queries and the complete world. A failed tick preserves
    /// all authoritative state, including the query cache and tick counter.
    pub fn tick(&mut self, controls: Controls) -> Result<(), Error> {
        self.tick_owned(controls, None)
    }
    pub fn enable_lap_timing(&mut self, root: &Path) -> Result<(), Box<dyn std::error::Error>> {
        if self.ticks != 0 || self.lap_course.is_some() {
            return Err("invalid source lap timing startup boundary".into());
        }
        // Freestyle drift ignores race progress [V 0x5F8705]: no lap timing.
        if self.route.ignores_progress() {
            return Ok(());
        }
        let prepared = crate::lap_progress::load_route(root, &self.route)?;
        let position = std::array::from_fn(|i| self.pose()[12 + i]);
        let lap = grid_world::lap_timing::State::new(&prepared.course, position)?;
        self.initial_lap = Some(lap.clone());
        self.lap = Some(lap);
        self.lap_course = Some(std::sync::Arc::new(prepared.course));
        Ok(())
    }
    pub fn lap_gate_count(&self) -> usize {
        self.lap_course.as_ref().map_or(0, |c| c.gate_count())
    }
    pub fn lap_required_gate_count(&self) -> usize {
        self.lap_course
            .as_ref()
            .map_or(0, |c| c.required_gates().len())
    }

    /// Enlarge the initial stable pool and solver rows for a geometry provider.
    /// Reset retains this reservation. Call before the first driving tick.
    /// After enlarging beyond four slots, use `tick_with_geometry` for all ticks.
    pub fn reserve_geometry_pool(&mut self, capacity: usize) -> Result<(), Error> {
        if self.ticks != 0
            || !(4..=64).contains(&capacity)
            || self.state.world.groups.contacts.len() != 4
        {
            return Err(Error("invalid initial geometry reservation"));
        }
        self.state
            .world
            .groups
            .contacts
            .resize(capacity, grid_world::contact_groups::EMPTY_CONTACT);
        self.state.world.manager.rows.resize(capacity * 4, [0; 48]);
        self.state.world.manager.capacity = capacity * 4;
        self.initial = std::sync::Arc::new(self.state.clone());
        Ok(())
    }

    /// Prepare the selected source body shape and reserve four wheel plus sixteen
    /// geometric slots. Sampling remains an explicit locally prepared input.
    pub fn prepare_body_geometry(
        &mut self,
        root: &Path,
        table: &[u8],
    ) -> Result<crate::body_geometry::BodyGeometry, Box<dyn std::error::Error>> {
        let props = crate::entity_geometry::Props::read_route(root, &self.route)?;
        self.prepare_body_geometry_with(root, table, props)
    }

    /// [`Self::prepare_body_geometry`] with this runtime's route props already
    /// read (`Props::read_route`), so a field parses them once. The boxes are
    /// shared copy-on-write: a car that changes a box gets its own copy.
    pub fn prepare_body_geometry_with(
        &mut self,
        root: &Path,
        table: &[u8],
        props: crate::entity_geometry::Props,
    ) -> Result<crate::body_geometry::BodyGeometry, Box<dyn std::error::Error>> {
        let ned = read(root, &self.car.file(".ned"), 16 * 1024 * 1024)?;
        let offset =
            std::array::from_fn(|j| f32::from_bits(self.state.car.owner.vehicle[0x1630 / 4 + j]));
        let geometry = crate::body_geometry::BodyGeometry::read_on_track(
            &ned,
            offset,
            table,
            self.route.additional_ground_clearance(root)?,
        )?;
        self.wheel_boxes = crate::wheel_boxes::required(&grid_formats::binxml::read(&ned)?)
            .then(|| crate::wheel_boxes::Boxes::new(&self.state.car.owner.vehicle, geometry.query().directions))
            .transpose()?;
        let boundary = crate::cqtc_geometry::Geometry::read(&read(
            root,
            &self.route.file("boundarylines.cqtc"),
            2 * 1024 * 1024,
        )?)?;
        let wheel_nodes = crate::loose_wheel::WheelNodes::read(root, &self.car)?;
        let panel_nodes = crate::loose_panel::PanelNodes::read(root, &self.car)?;
        if self.track.has_boundary() || self.state.shapes.len() != self.track.shape_count() + 1 {
            return Err("body boundary already prepared or shape registration differs".into());
        }
        // Four wheel slots, then sixteen per shape pair: route props, the
        // boundary and the road chunks under the car (the road pair had no
        // room once props and boundary were full, F342).
        self.reserve_geometry_pool(64)?;
        self.track.attach_boundary(boundary);
        self.state.shapes.push(grid_world::contact_groups::Shape {
            angular: true,
            ..Default::default()
        });
        // One registered static shape for all route entity boxes (objects.ens),
        // after the boundary so packed road and boundary identities are unchanged.
        self.track.attach_props(props);
        self.state.shapes.push(grid_world::contact_groups::Shape {
            angular: true,
            ..Default::default()
        });
        self.initial = std::sync::Arc::new(self.state.clone());
        self.wheel_nodes = Some(std::sync::Arc::new(wheel_nodes));
        self.parts = crate::loose_parts::Parts::new(panel_nodes.bounds.keys().copied());
        self.panel_nodes = Some(std::sync::Arc::new(panel_nodes));
        Ok(geometry)
    }

    pub fn tick_with_geometry(
        &mut self,
        controls: Controls,
        mut geometry: impl FnMut(
            &mut [grid_world::contact_groups::Body],
            usize,
        ) -> Result<Vec<grid_world::contact_groups::Contact>, Error>,
    ) -> Result<(), Error> {
        self.tick_owned(controls, Some(Geometry::Callback(&mut geometry)))
    }

    /// Experimental actual-track body geometry. Uses the existing selected
    /// shared solver material and selected collision damage. Notifications remain
    /// explicitly guarded until their original event behavior is implemented.
    pub fn tick_with_body_geometry(
        &mut self,
        controls: Controls,
        geometry: &crate::body_geometry::BodyGeometry,
    ) -> Result<(), Error> {
        self.tick_owned(controls, Some(Geometry::Source(geometry)))
    }

    /// Selected player LOD1 source initialization and actual startup consumers.
    /// Retain Standard history/settings roles; no capture is used as state.
    pub fn enable_deformation(
        &mut self,
        root: &Path,
        geometry: &mut crate::body_geometry::BodyGeometry,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.enable_deformation_in(root, geometry, &mut Default::default())
    }

    /// The same for a car of a field.
    pub(crate) fn enable_deformation_in(
        &mut self,
        root: &Path,
        geometry: &mut crate::body_geometry::BodyGeometry,
        field: &mut crate::source_deformation::Field,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if self.ticks != 0 || self.deformation_enabled || !self.track.has_boundary() {
            return Err("invalid source deformation startup boundary".into());
        }
        let mut next = self.state.clone();
        next.car.owner.vehicle =
            field.initialize(root, self.car.stem(), &next.car.owner.vehicle)?.into();
        let mut staged_geometry = geometry.clone();
        next.car.owner = staged_geometry.publish_deformation(&next.car.owner, 0.)?;
        next.car
            .frame
            .body
            .copy_from_slice(&next.car.owner.vehicle[..vehicle_force::BODY_WORDS]);
        next.world.groups.bodies[0] = next.car.owner.physical;
        self.state = next;
        self.initial = std::sync::Arc::new(self.state.clone());
        self.deformation_enabled = true;
        *geometry = staged_geometry;
        Ok(())
    }

    /// The deformation snapshot a race end stores for the owned car
    /// (0x60F950 → `deformation_snapshot_pack` 0x98A5E0, row 144,
    /// docs/CAREER_DAMAGE_CARRY.md). None without the deformation body.
    pub fn deformation_snapshot(&self) -> Option<grid_world::deformation_snapshot::Snapshot> {
        self.deformation_enabled
            .then(|| grid_world::deformation_snapshot::pack(&self.state.car.owner.vehicle[0x2300 / 4..]))
    }

    /// Restores a carried snapshot before the first tick, as
    /// `car_apply_damage_snapshot` 0x63D380 does when the cars load:
    /// `deformation_snapshot_unpack` 0x9A73D0, then the body refresh. A restart
    /// returns to the restored body.
    pub fn apply_deformation_snapshot(
        &mut self,
        snapshot: &grid_world::deformation_snapshot::Snapshot,
        geometry: &mut crate::body_geometry::BodyGeometry,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if self.ticks != 0 || !self.deformation_enabled {
            return Err("deformation snapshot outside the startup boundary".into());
        }
        let mut next = self.state.clone();
        grid_world::deformation_snapshot::unpack(&mut next.car.owner.vehicle[0x2300 / 4..], snapshot);
        // [I] 0x63D380 follows the unpack with 0x9BFD60, 0xA076F0, 0x9A2110,
        // 0x9EA460, 0x9D1A90 and 0x9DE440 (not all traced). The port marks
        // the body dirty as an impact does (all five bytes, impact
        // generation), so the publication rebuilds the hull, the wheel state
        // and the light smash (0x9D1A90) from the restored nodes.
        for at in 0xc7f0..0xc7f5 {
            byte(&mut next.car.owner.vehicle, at, 1);
        }
        let mut staged_geometry = geometry.clone();
        next.car.owner = staged_geometry.publish_deformation(&next.car.owner, 0.)?;
        next.car
            .frame
            .body
            .copy_from_slice(&next.car.owner.vehicle[..vehicle_force::BODY_WORDS]);
        next.world.groups.bodies[0] = next.car.owner.physical;
        self.state = next;
        self.initial = std::sync::Arc::new(self.state.clone());
        *geometry = staged_geometry;
        Ok(())
    }

    pub fn tick_with_deforming_body_geometry(
        &mut self,
        controls: Controls,
        geometry: &mut crate::body_geometry::BodyGeometry,
    ) -> Result<(), Error> {
        self.tick_owned(controls, Some(Geometry::Deforming(geometry)))
    }
    pub fn register_deformation_callbacks(
        &mut self,
        limit: grid_world::deformation_contact_limit::Parameters,
        bulk: grid_world::deformation_callback_state::Parameters,
        random_seed: u32,
    ) -> Result<(), Error> {
        if !self.deformation_enabled || self.ticks != 0 || self.deformation_registration.is_some() {
            return Err(Error("invalid source deformation callback registration"));
        }
        let registration = grid_world::deformation_world::Registration {
            owner: self.state.car.owner.vehicle.clone(),
            limit,
            bulk,
            random_seed,
            bulk_calls: 0,
            records: 0,
            owner_toggle: false,
            rigid: false,
        };
        self.initial_deformation_registration = Some(std::sync::Arc::new(registration.clone()));
        self.deformation_registration = Some(registration);
        Ok(())
    }

    /// Validated controls written to a staged copy of the car state.
    fn staged_controls(&self, controls: Controls) -> Result<vehicle_world::State, Error> {
        Ok(vehicle_world::State {
            car: self.staged_car(controls, None)?,
            world: self.state.world.clone(),
            shapes: self.state.shapes.clone(),
        })
    }

    /// [`Self::staged_controls`] for the car alone (the shared world owns
    /// the bodies in [`multi::MultiRuntime`]), in the memory of `spare` if
    /// there is one.
    fn staged_car(
        &self,
        controls: Controls,
        spare: Option<vehicle_manager::State>,
    ) -> Result<vehicle_manager::State, Error> {
        if [controls.throttle, controls.brake]
            .iter()
            .any(|v| !v.is_finite() || !(0. ..=1.).contains(v))
            || !controls.steering.is_finite()
            || !(-1. ..=1.).contains(&controls.steering)
        {
            return Err(Error("invalid driving controls"));
        }
        let mut car = match spare {
            Some(mut spare) => {
                spare.refill(&self.state.car);
                spare
            }
            None => self.state.car.clone(),
        };
        let steering = self.stage_driver(&mut car, controls.steering);
        if !(steering.is_finite() && (-1. ..=1.).contains(&steering)) {
            return Err(Error("invalid shaped steering command"));
        }
        for (o, v) in [
            (0xe1c, controls.throttle),
            (0xe20, controls.brake),
            (0xe3c, controls.throttle),
            (0xe40, controls.brake),
            (0xe30, steering),
        ] {
            car.owner.vehicle.front_mut()[o / 4] = v.to_bits();
            car.frame.body[o / 4] = v.to_bits();
        }
        for (i, height) in self.lean_heights().into_iter().enumerate() {
            if let Some(height) = height {
                let o = (0x1990 + i * 0x150 + 0x140) / 4;
                car.owner.vehicle.front_mut()[o] = height.to_bits();
                car.frame.body[o] = height.to_bits();
            }
        }
        byte(car.owner.vehicle.front_mut(), 0xe38, u8::from(controls.handbrake));
        byte(&mut car.frame.body, 0xe38, u8::from(controls.handbrake));
        Ok(car)
    }

    fn tick_owned(
        &mut self,
        controls: Controls,
        geometry: Option<Geometry<'_>>,
    ) -> Result<(), Error> {
        if self.deformation_enabled != matches!(&geometry, Some(Geometry::Deforming(_))) {
            return Err(Error(
                "source deformation requires its owned geometry publication route",
            ));
        }
        let staged = self.staged_controls(controls)?;
        // Every race frame (row 365), with or without props.
        self.state.world.manager.park = Some(crate::dynamic_props::park_reference(
            &self.state.world.groups.bodies[0],
        ));
        let mut cache = self.cache;
        let query = |_, ray: grid_world::contact_ray::Ray| {
            self.track
                .query(ray.start, ray.end, &mut cache)?
                .hit
                .map(|h| {
                    let (index, material) = self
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
        let material = |token| self.surfaces.joined(token);
        let mut body_contacts = 0;
        let mut recorded = Vec::new();
        let mut rebuilt_geometry = None;
        let mut next_registration = None;
        // The car hull the prop contacts used (`fresh_contacts`), for the
        // debris release after the step; a callback geometry has none.
        let source_geometry = match &geometry {
            Some(Geometry::Source(geometry)) => Some(*geometry),
            _ => None,
        };
        // Updated by every contact collection of this tick; kept on success.
        let directions = std::cell::RefCell::new(self.pair_directions.clone());
        let piece_directions = std::cell::RefCell::new(self.piece_directions.clone());
        let output = match geometry {
            Some(Geometry::Deforming(geometry)) => {
                let resource = std::cell::RefCell::new(geometry.clone());
                let mut publication = |owner: vehicle_publication::State, delta| {
                    resource.borrow_mut().publish_deformation(&owner, delta)
                };
                let mut provider_calls = 0;
                let provider = |bodies: &mut [grid_world::contact_groups::Body], remaining| {
                    // A second call collects again after a wake (B184F0); the
                    // continuous stage ran in the first.
                    provider_calls += 1;
                    recorded.clear();
                    // World phase 2 (continuous) before the contacts: the car
                    // body (body 0) first, then the prop pieces against the
                    // static shapes, then the pairs between bodies; the bodies
                    // move once every sweep is done (B10680/B14550).
                    if provider_calls == 1 {
                        let geometry = resource.borrow();
                        let mut responses = grid_world::continuous::Responses::default();
                        let mut records = crate::body_geometry::continuous_cars(
                            &self.track,
                            &self.surfaces,
                            &[(0, &*geometry, self.wheel_boxes.as_ref().map_or(&[][..], |b| b.parts()))],
                            bodies,
                            false,
                            &mut responses,
                        )?;
                        let props = self.props.as_ref().filter(|p| p.has_bodies());
                        if let Some(props) = props {
                            records = props.continuous(
                                &self.track,
                                &self.surfaces,
                                bodies,
                                geometry.query(),
                                true,
                                records,
                                &mut responses,
                            )?;
                        }
                        let car = crate::dynamic_props::PairCar {
                            geometry: &geometry,
                            body: 0,
                            moving: true,
                            ghost: false,
                        };
                        crate::dynamic_props::continuous_pairs(
                            props,
                            &[car],
                            bodies,
                            geometry.query(),
                            records,
                            &mut responses,
                        )?;
                        responses.apply(bodies)?;
                    }
                    let bodies: &[grid_world::contact_groups::Body] = bodies;
                    let contacts = self.fresh_contacts(
                        &resource.borrow(),
                        bodies,
                        remaining,
                        &mut recorded,
                        &mut directions.borrow_mut(),
                        &mut piece_directions.borrow_mut(),
                    )?;
                    body_contacts = contacts.len();
                    Ok(contacts)
                };
                let output = if let Some(registration) = &self.deformation_registration {
                    let (output, next) = vehicle_world::calculate_with_deformation(
                        &staged,
                        self.pair,
                        GRAVITY,
                        query,
                        material,
                        provider,
                        self.body_events,
                        &mut publication,
                        registration,
                    )?;
                    next_registration = Some(next);
                    output
                } else {
                    vehicle_world::calculate_with_geometry_events_publication(
                        &staged,
                        self.pair,
                        GRAVITY,
                        query,
                        material,
                        provider,
                        self.body_events,
                        &mut publication,
                    )?
                };
                rebuilt_geometry = Some((geometry, resource.into_inner()));
                output
            }
            Some(Geometry::Callback(geometry)) => vehicle_world::calculate_with_geometry_events(
                &staged,
                self.pair,
                GRAVITY,
                None,
                query,
                material,
                |bodies, remaining| {
                    let contacts = geometry(bodies, remaining)?;
                    body_contacts = contacts.len();
                    Ok(contacts)
                },
                self.body_events,
            )?,
            Some(Geometry::Source(geometry)) => vehicle_world::calculate_with_geometry_events(
                &staged,
                self.pair,
                GRAVITY,
                None,
                query,
                material,
                |bodies, remaining| {
                    let contacts = self.fresh_contacts(
                        geometry,
                        bodies,
                        remaining,
                        &mut recorded,
                        &mut directions.borrow_mut(),
                        &mut piece_directions.borrow_mut(),
                    )?;
                    body_contacts = contacts.len();
                    Ok(contacts)
                },
                self.body_events,
            )?,
            None => vehicle_world::calculate_with_events(
                &staged,
                self.pair,
                GRAVITY,
                None,
                query,
                material,
                self.body_events,
            )?,
        };
        let timed = if let (Some(course), Some(lap)) = (&self.lap_course, &self.lap) {
            let position = std::array::from_fn(|i| {
                f32::from_bits(output.state.car.owner.physical[0x1d0 / 4 + 12 + i])
            });
            Some(lap.advance(course, position, (self.ticks + 1) as f64 * f64::from(DELTA))?)
        } else if self.lap_course.is_some() || self.lap.is_some() {
            return Err(Error("inconsistent source lap timing ownership"));
        } else {
            None
        };
        let mut state = output.state;
        // The next step's contacts take the boxes where this one left the
        // wheels: here the wheels move inside the call that also collects.
        let mut wheel_boxes = self.wheel_boxes.clone();
        if let Some(boxes) = &mut wheel_boxes {
            boxes.step(&state.car.owner.vehicle)?;
        }
        let mut props = None;
        if let Some(current) = &self.props {
            let mut next = current.clone();
            next.detect(
                &state.world.groups.contacts,
                &recorded,
                &state.world.groups.bodies,
            );
            if let Some(geometry) = (rebuilt_geometry.as_ref().map(|(_, g)| g)).or(source_geometry) {
                next.break_ahead(
                    &self.track,
                    geometry,
                    &self.state.world.groups.bodies[0],
                    &state.world.groups.bodies[0],
                    DELTA,
                )?;
            }
            next.hold_lost(&mut state.world.groups.bodies, self.track.bounds()[1]);
            if let Some(geometry) = (rebuilt_geometry.as_ref().map(|(_, g)| g)).or(source_geometry) {
                next.release_from_cars(
                    &state.world.groups.bodies,
                    &std::iter::once(crate::dynamic_props::CarHull { geometry, body: 0, token: 1, part: 0 })
                        .chain(crate::dynamic_props::CarHull::wheels(self.wheel_boxes.as_ref(), 0, 1))
                        .collect::<Vec<_>>(),
                    DELTA,
                )?;
            }
            next.lift_sunk(&self.track, &mut state.world.groups.bodies, true)?;
            let switched = next.apply(&mut state.world, &mut state.shapes, self.ticks + 1)?;
            // Appending links the car body (chain tail) to the first piece.
            state.car.owner.physical = state.world.groups.bodies[0];
            props = Some((next, switched));
        }
        if let Some((geometry, next)) = rebuilt_geometry {
            *geometry = next;
        }
        if let Some((next, switched)) = props {
            crate::dynamic_props::PropWorld::switch(&mut self.track, &switched);
            self.props = Some(next);
        }
        self.last_active_contacts = output.active_contacts;
        self.wheel_boxes = wheel_boxes;
        self.pair_directions = directions.into_inner();
        self.piece_directions = piece_directions.into_inner();
        self.state = state;
        if let Some(registration) = next_registration {
            self.deformation_registration = Some(registration);
        }
        self.lap_events.clear();
        if let Some(timed) = timed {
            self.lap = Some(timed.state);
            self.lap_events = timed.events;
        }
        self.cache = cache;
        self.ticks += 1;
        self.last_body_contacts = body_contacts;
        // Detached panels standing on an edge are turned over (AUTHORED).
        if let Some(props) = &self.props {
            let track = &self.track;
            if crate::loose_panel::settle(
                props,
                &mut self.state.world,
                |p| ground_below(track, p),
                &mut self.panel_tipping,
                DELTA,
            ) {
                self.state.car.owner.physical = self.state.world.groups.bodies[0];
            }
        }
        if let Some(props) = &mut self.props {
            let groups = &mut self.state.world.groups;
            props.rest_on_road(&mut groups.bodies, &mut groups.joints, 0, |a, b| self.track.cut(a, b))?;
        }
        let impacts = self.impacts();
        let broken = (self.props.as_ref())
            .map_or_else(Vec::new, |p| p.broken_hinges(&self.state.world.groups.joints, 0));
        let shut = (self.props.as_ref())
            .map_or_else(Vec::new, |p| p.shut_doors(&self.state.world.groups.bodies, 0));
        let lost = self.detach_wheels(&impacts, &broken, &shut);
        self.add_loose_wheels(lost)?;
        if let Some(props) = &self.props {
            let owner = &self.state.car.owner.vehicle;
            props.follow_dents(&mut self.state.world.groups.joints, 0, |points| {
                crate::body_deformation::move_points(owner, points);
            });
            props.lift_lids(&mut self.state.world.groups.bodies, 0, DELTA);
        }
        self.accumulate_dirt();
        self.step_heat();
        Ok(())
    }

    /// Switch the heat extras on for a car that has not raced yet
    /// (docs/HEAT_MODEL.md).
    pub fn set_heat(&mut self, options: crate::heat::Options, class: crate::heat::Class) {
        if !options.any() {
            return;
        }
        let b = &self.state.car.owner.vehicle;
        let builds = std::array::from_fn(|i| {
            let f = |o: usize| f32::from_bits(b[(0x1990 + i * 0x150 + o) / 4]);
            crate::heat::Build { radius: f(0xe0), width: f(0xf8), grip: f(0xe4), torque: f(0x108) }
        });
        self.heat = Some(Box::new(crate::heat::Heat::new(options, class, builds)));
        self.write_heat();
    }

    pub fn heat(&self) -> Option<&crate::heat::Heat> {
        self.heat.as_deref()
    }

    /// Start with these tyre and disc temperatures (°C), for tests and probes.
    pub fn set_temperatures(&mut self, tyre: f32, disc: f32) {
        if let Some(heat) = &mut self.heat {
            heat.set_temperatures(tyre, disc);
        }
        self.write_heat();
    }

    /// The wheels' grip (+0xE4) and brake torque (+0x108): the car's own
    /// values times the heat's factors, in both copies of the vehicle. Nothing
    /// else writes these words. They lie in the front of the record, so its
    /// mark stays and the next tick copies no more than without the extras.
    fn write_heat(&mut self) {
        let Some(heat) = &self.heat else { return };
        for (i, wheel) in heat.wheels.iter().enumerate() {
            let w = 0x1990 + i * 0x150;
            for (word, value) in [
                (w + 0xe4, wheel.build.grip * heat.grip(i)),
                (w + 0x108, wheel.build.torque * heat.brake(i)),
            ] {
                self.state.car.owner.vehicle.front_mut()[word / 4] = value.to_bits();
                self.state.car.frame.body[word / 4] = value.to_bits();
            }
        }
    }

    /// What each wheel did in the last step.
    pub fn wheel_work(&self) -> [crate::heat::Work; 4] {
        let b = &self.state.car.owner.vehicle;
        let (pose, velocity, turning) = (self.pose(), self.velocity(), self.angular_velocity());
        let row = |k: usize| [pose[4 * k], pose[4 * k + 1], pose[4 * k + 2]];
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        // Both velocities in the car's own axes.
        let local = |v: [f32; 4]| -> [f32; 3] { std::array::from_fn(|k| dot([v[0], v[1], v[2]], row(k))) };
        let (v, turn) = (local(velocity), local(turning));
        std::array::from_fn(|i| {
            let f = |o: usize| f32::from_bits(b[(0x1990 + i * 0x150 + o) / 4]);
            if b[(0x1990 + i * 0x150 + 0xc0) / 4] == 0 {
                return crate::heat::Work { brake: f(0x118), spin: f(0x104), ..Default::default() };
            }
            // The contact point's velocity along the wheel's axes: across
            // (w+20, 0, -w+24) and forward (w+24, 0, w+20).
            let arm = [f(0), f(4) - f(0xe0), f(8)];
            let x = v[0] + turn[1] * arm[2] - turn[2] * arm[1];
            let z = v[2] + turn[0] * arm[1] - turn[1] * arm[0];
            crate::heat::Work {
                load: f(0x138),
                force: [f(0xb0), f(0xb4)],
                slip: [f(0x20) * x - f(0x24) * z, f(0x24) * x + f(0x20) * z - f(0x104) * f(0xe0)],
                brake: f(0x118),
                spin: f(0x104),
            }
        })
    }

    fn step_heat(&mut self) {
        if self.heat.is_none() {
            return;
        }
        let work = self.wheel_work();
        let speed = f32::from_bits(self.state.car.owner.vehicle[0x1648 / 4]);
        if let Some(heat) = &mut self.heat {
            heat.step(&work, speed, DELTA);
        }
        self.write_heat();
    }

    /// Add the bodies of the wheels `lost` this tick and of the body parts
    /// detached this tick to the world (creating an empty prop world if
    /// needed).
    pub(crate) fn add_loose_wheels(&mut self, lost: [bool; 4]) -> Result<(), Error> {
        let shut = std::mem::take(&mut self.parts.pending_shut);
        if let Some(props) = self.props.as_mut().filter(|_| !shut.is_empty()) {
            for part in shut {
                props.latch(&mut self.state.world, 0, part);
            }
            self.state.car.owner.physical = self.state.world.groups.bodies[0];
        }
        let spawns = self.loose_wheels(lost, 0)?;
        let hanging = self.hanging_poses(self.props.as_ref(), &self.state.world.groups.bodies, 0);
        let (loose, panels) = self.loose_panels(&hanging)?;
        if !spawns.is_empty() || !loose.is_empty() || !panels.is_empty() {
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
                    &mut self.state.world,
                    &mut self.state.shapes,
                    0,
                    wheel,
                    s.spec,
                    s.linear,
                    s.angular,
                )?;
            }
            props.add_parts(&mut self.state.world, &mut self.state.shapes, 0, loose, panels)?;
            // Appending links the car body (chain tail) to the wheel.
            self.state.car.owner.physical = self.state.world.groups.bodies[0];
        }
        Ok(())
    }

    /// The debris bodies of the wheels `lost` this tick (9DC270 state 4,
    /// loose_wheel), by wheel record, each followed by its brake caliper's
    /// (`true`) on a car with `m_calipers_come_off_with_wheels` whose model
    /// has the caliper node (9FA6E0's order). `index` is the car's place in
    /// its world (the authored kick seed). Empty without body geometry.
    pub(crate) fn loose_wheels(
        &self,
        lost: [bool; 4],
        index: usize,
    ) -> Result<Vec<(usize, bool, crate::loose_wheel::Spawn)>, Error> {
        let Some(nodes) = &self.wheel_nodes else {
            return Ok(Vec::new());
        };
        let v = &self.state.car.owner.vehicle;
        let p = &self.state.car.owner.physical;
        let f = |o: usize| f32::from_bits(v[o / 4]);
        let g = |o: usize| -> [f32; 3] { std::array::from_fn(|j| f32::from_bits(p[o / 4 + j])) };
        let car = crate::loose_wheel::CarMotion {
            pose: self.pose(),
            centre: g(0x1c0),
            velocity: g(0x220),
            angular: g(0x210),
            mass: f(0x15a0),
            offset: [f(0x1630), f(0x1634), f(0x1638)],
            lift: f(0x1564),
        };
        // +C754 while a deformation impact is active (+C7A0 = 1).
        let strength = (v[0xc7a0 / 4] == 1).then(|| f(0xc754));
        let poses = self.wheels();
        let mut out = Vec::new();
        for (i, _) in lost.iter().enumerate().filter(|(_, l)| **l) {
            // 98C5C0: the lost wheel takes the spin of its axle partner.
            let partner = [1, 0, 3, 2][i];
            let spin = f(0x1990 + partner * 0x150 + 0x104);
            let deflated = (v[(0x22e0 + i) / 4] >> ((0x22e0 + i) % 4 * 8)) & 255 != 0;
            let seed = (self.ticks as u32) ^ (((index * 4 + i) as u32) << 24);
            let spin = if spin.is_finite() { spin } else { 0. };
            out.push((
                i,
                false,
                crate::loose_wheel::spawn(
                    nodes,
                    i,
                    deflated,
                    &car,
                    &crate::loose_wheel::wheel_motion(&poses[i]),
                    spin,
                    crate::loose_wheel::kick(strength, seed),
                )?,
            ));
            if self.loose_parts.calipers_with_wheels && nodes.calipers[i].is_some() {
                // The caliper node steers and travels with the wheel but
                // does not spin (9FA6E0's caliper pose).
                let still = WheelPose {
                    phase: 0.,
                    ..poses[i]
                };
                out.push((
                    i,
                    true,
                    crate::loose_wheel::spawn_caliper(
                        nodes,
                        i,
                        &car,
                        &crate::loose_wheel::wheel_motion(&still),
                        spin,
                        crate::loose_wheel::kick(
                            strength,
                            crate::loose_wheel::caliper_seed(seed),
                        ),
                    )?,
                ));
            }
        }
        Ok(out)
    }

    /// Where the parts waiting to detach hang now, on their own joint or
    /// carried by a part that does (a mirror by its door), as car `index` of
    /// `props`.
    pub(crate) fn hanging_poses(
        &self,
        props: Option<&crate::dynamic_props::PropWorld>,
        bodies: &[grid_world::contact_groups::Body],
        index: usize,
    ) -> Vec<(&'static str, [[f32; 4]; 4])> {
        (self.parts.pending.iter())
            .filter_map(|&part| {
                let props = props?;
                let f = |o: usize| f32::from_bits(self.state.car.owner.vehicle[o / 4]);
                let offset = [f(0x1630), f(0x1634) - f(0x1564), f(0x1638)];
                let (lo, hi) = self.panel_nodes.as_ref()?.bounds.get(part)?;
                // The middle of the part's box at rest in the car's frame.
                let middle: [f32; 3] = std::array::from_fn(|k| (hi[k] + lo[k]) * 0.5 + offset[k]);
                if let Some(own) = props.hanging(index, part) {
                    let mut pose = crate::dynamic_props::body_pose(bodies.get(own.body)?);
                    // A counterweighted part's body lies elsewhere.
                    let from = std::array::from_fn(|k| middle[k] - own.local[k]);
                    if from != [0.; 3] {
                        pose[3] = std::array::from_fn(|c| {
                            pose[3][c] + (0..3).map(|k| from[k] * pose[k][c]).sum::<f32>()
                        });
                    }
                    return Some((part, pose));
                }
                let carrier = self.loose_parts.carrier(part, |p| props.hanging(index, p).is_some())?;
                let mut pose = props.hanging(index, carrier)?.frame(bodies)?;
                pose[3] = std::array::from_fn(|c| {
                    pose[3][c] + (0..3).map(|k| middle[k] * pose[k][c]).sum::<f32>()
                });
                Some((part, pose))
            })
            .collect()
    }

    /// The bodies of the body parts that came loose (9DC270 state 2,
    /// loose_hinge) and detached (state 4, loose_panel) since the last call,
    /// taking them from the parts' queues; a detached part starts where it
    /// was `hanging`. Empty without body geometry.
    pub(crate) fn loose_panels(
        &mut self,
        hanging: &[(&'static str, [[f32; 4]; 4])],
    ) -> Result<PartBodies, Error> {
        let pending = std::mem::take(&mut self.parts.pending);
        let pending_loose = std::mem::take(&mut self.parts.pending_loose);
        let Some(nodes) = &self.panel_nodes else {
            return Ok(Default::default());
        };
        if pending.is_empty() && pending_loose.is_empty() {
            return Ok(Default::default());
        }
        let v = &self.state.car.owner.vehicle;
        let p = &self.state.car.owner.physical;
        let f = |o: usize| f32::from_bits(v[o / 4]);
        let g = |o: usize| -> [f32; 3] { std::array::from_fn(|j| f32::from_bits(p[o / 4 + j])) };
        let car = crate::loose_wheel::CarMotion {
            pose: self.pose(),
            centre: g(0x1c0),
            velocity: g(0x220),
            angular: g(0x210),
            mass: f(0x15a0),
            // The part meshes are drawn at the model offset less +1564.
            offset: [f(0x1630), f(0x1634) - f(0x1564), f(0x1638)],
            lift: f(0x1564),
        };
        let mut loose = Vec::new();
        for part in pending_loose {
            let left = self.parts.bumper_left;
            if let Some(hinge) = crate::loose_hinge::hinge(part, nodes, &self.loose_parts, left) {
                let dents = |p: [f32; 3]| {
                    let mut point = [[p[0], p[1], p[2], 1.]];
                    crate::body_deformation::move_points(v, &mut point);
                    [point[0][0], point[0][1], point[0][2]]
                };
                loose.push((part, crate::loose_hinge::hang(nodes, part, hinge, &car, dents)?));
            }
        }
        let mut detached = Vec::new();
        for part in pending.into_iter().filter(|part| nodes.bounds.contains_key(part)) {
            let pose = hanging.iter().find(|h| h.0 == part).map(|h| h.1);
            detached.push((part, crate::loose_panel::detached(nodes, part, &car, pose)?));
        }
        Ok((loose, detached))
    }

    /// The car's parts object: part states, zone totals and the changes of
    /// the last committed tick (9EC9B0).
    pub fn parts(&self) -> &crate::loose_parts::Parts {
        &self.parts
    }

    /// Diagnostics: every detached panel's body and how it lies on the
    /// track ([`crate::loose_panel::poses`]).
    pub fn panels(&self) -> Vec<crate::loose_panel::PanelPose> {
        self.props.as_ref().map_or_else(Vec::new, |props| {
            crate::loose_panel::poses(props, self.bodies(), |p| self.ground_below(p))
        })
    }

    /// Wheels lost to the loose-part rule (car +22E4..+22E7, RL, RR, FL, FR).
    pub fn detached_wheels(&self) -> [bool; 4] {
        let v = &self.state.car.owner.vehicle;
        std::array::from_fn(|i| (v[(0x22e4 + i) / 4] >> ((0x22e4 + i) % 4 * 8)) & 255 != 0)
    }

    /// The loose-part user after a committed tick: 9A7670 -> 98B430 for each
    /// solved body notification of this car, then the 9EC9B0 wheel rule, which
    /// sets car +22E4 + i. The next tick's 9BD7F0 copy (vehicle_sync) makes
    /// the suspension, grip, contacts and handling treat the wheel as gone.
    /// Returns the newly detached wheels.
    ///
    /// Then 9FF4F0's pass over the loose parts: the speed timers and the
    /// parts whose joint `broken` names and the doors that swung `shut`.
    pub(crate) fn detach_wheels(
        &mut self,
        impacts: &[crate::body_impacts::Impact],
        broken: &[&'static str],
        shut: &[&'static str],
    ) -> [bool; 4] {
        if self.foreign {
            // Only a joint that broke in this world still takes its part.
            self.parts.changes.clear();
            self.parts.step_loose(&self.loose_parts, 0., 0., false, broken, &[]);
            return [false; 4];
        }
        let lost = self.decide_parts(impacts);
        let speed = f32::from_bits(self.state.car.owner.vehicle[0x1648 / 4]);
        let lid = self.panel_nodes.as_ref().is_some_and(|n| crate::loose_hinge::faces_wind("bonnet", n));
        self.parts.step_loose(&self.loose_parts, DELTA, speed, lid, broken, shut);
        if self.parts.has_wipers() && self.windscreen_smashed() {
            self.parts.detach_wipers();
        }
        lost
    }

    /// The windscreen's glass rule at the car's dents of this tick (9D12B0,
    /// car +C8A0); an undented car costs one flag read.
    pub fn windscreen_smashed(&self) -> bool {
        use crate::loose_parts::{Glass, WINDOWS, glass_state};
        let Some(rest) = self.panel_nodes.as_ref().and_then(|n| n.windscreen) else { return false };
        let points = rest.map(|[x, y, z]| [x, y, z, 1.]);
        let Some(now) = crate::body_deformation::moved(&self.state.car.owner.vehicle, points) else { return false };
        let crack_only = WINDOWS.iter().position(|w| w.0 == "window_f").is_some_and(|w| self.loose_parts.crack_only[w]);
        glass_state(&rest, &now.map(|[x, y, z, _]| [x, y, z]), &self.loose_parts, crack_only) == Glass::Smashed
    }

    fn decide_parts(&mut self, impacts: &[crate::body_impacts::Impact]) -> [bool; 4] {
        self.parts.changes.clear();
        let v = &self.state.car.owner.vehicle;
        let flag = |o: usize| (v[o / 4] >> (o % 4 * 8)) & 255 != 0;
        // 9A7670 forwards notifications only while car B13 and B14 are set;
        // the damage option's mode 0 clears B14.
        if !flag(0xb13) || !flag(0xb14) || impacts.is_empty() {
            return [false; 4];
        }
        let f = |o: usize| f32::from_bits(v[o / 4]);
        let frame = crate::loose_parts::Frame {
            pose: self.pose(),
            offset: [f(0x1630), f(0x1634), f(0x1638)],
        };
        let mut zones = [0.; crate::loose_parts::ZONES];
        for impact in impacts {
            frame.classify(&self.loose_parts, impact, &mut zones);
        }
        let mass = f32::from_bits(self.state.car.owner.physical[0x3f0 / 4]);
        // The body-part rules of the same 9EC9B0 pass; a detached part waits
        // in `parts.pending` for its body (`add_loose_wheels`).
        self.parts.step(&self.loose_parts, &zones, mass);
        let new = crate::loose_parts::wheels_to_detach(
            &self.loose_parts,
            &zones,
            mass,
            self.detached_wheels(),
        );
        for (i, &lost) in new.iter().enumerate() {
            if lost {
                // The frame keeps the car's body words in step with the owner.
                byte(&mut self.state.car.owner.vehicle, 0x22e4 + i, 1);
                byte(&mut self.state.car.frame.body, 0x22e4 + i, 1);
            }
        }
        new
    }

    /// Diagnostics: flag `wheel` detached now, as the loose-part rule would
    /// (+22E4 + wheel), while damage is on and the wheel is still attached.
    pub(crate) fn force_detach(&mut self, wheel: usize) -> [bool; 4] {
        let v = &self.state.car.owner.vehicle;
        let flag = |o: usize| (v[o / 4] >> (o % 4 * 8)) & 255 != 0;
        let mut lost = [false; 4];
        if wheel < 4 && flag(0xb13) && flag(0xb14) && !self.detached_wheels()[wheel] {
            byte(&mut self.state.car.owner.vehicle, 0x22e4 + wheel, 1);
            byte(&mut self.state.car.frame.body, 0x22e4 + wheel, 1);
            lost[wheel] = true;
        }
        lost
    }
    pub fn reset(&mut self) {
        self.state = (*self.initial).clone();
        self.deformation_registration = self.initial_deformation_registration.as_deref().cloned();
        self.rigid_dents = RigidDents::default();
        if let Some(heat) = self.heat.take() {
            self.set_heat(heat.options, heat.class);
        }
        self.lap = self.initial_lap.clone();
        self.lap_events.clear();
        self.shift = None;
        self.ai_packet = None;
        // The external geometry may still carry damage. Reconstruct it at the
        // next job publication before any advanced-pose contact query.
        if self.deformation_enabled {
            byte(&mut self.state.car.owner.vehicle, 0xc7f2, 1);
        }
        self.cache = self.initial_cache;
        self.pair_directions = Default::default();
        if let Some(boxes) = &mut self.wheel_boxes {
            boxes.forget();
        }
        self.piece_directions = Default::default();
        self.ticks = 0;
        self.dirt = self.start_dirt;
        self.last_body_contacts = 0;
        self.last_active_contacts = 0;
        if let Some(props) = &mut self.props {
            // Re-arming only fails without route props, which enabling requires.
            let _ = props.reset(&mut [&mut self.track]);
        }
        self.parts = crate::loose_parts::Parts::new(
            self.panel_nodes
                .iter()
                .flat_map(|n| n.bounds.keys().copied()),
        );
        self.panel_tipping.clear();
    }
    /// Mid-race re-placement at rest, the original reset placement 0x9145D0
    /// with speed 0 (docs/RESET_AND_RESPAWN_RESEARCH.md 3.3):
    /// - upper limit max(point Y + 1, ground + 1) from an upward vertical cast;
    /// - grid-spawn setter 0x9EF040: ground placement 0x9DE4E0 below the
    ///   limit with the current wheel displacements, heading along `heading`;
    ///   pose set, linear and angular velocity zero, wheel spin 0, gear
    ///   chosen again for speed 0.
    ///
    /// Damage, deformation, suspension and lap state are kept. A failed
    /// placement (center cast miss, steep ground) changes nothing.
    pub fn place_at_rest(&mut self, point: [f32; 3], heading: [f32; 3]) -> Result<(), Error> {
        let placement = self.placement(&self.state.car.owner.physical, point, heading)?;
        // The solo world's car body follows the car's physical record.
        let body = self
            .state
            .world
            .groups
            .bodies
            .first_mut()
            .ok_or(Error("missing car body"))?;
        let from = crate::dynamic_props::body_pose(body);
        apply_placement(body, &placement.physical);
        let to = crate::dynamic_props::body_pose(body);
        if let Some(props) = &self.props {
            props.carry_loose(&mut self.state.world, 0, &from, &to)?;
        }
        self.commit_placement(placement);
        Ok(())
    }

    /// The car reset of the original's reset job before its placement
    /// ([`grid_world::reset_lines::reset_car`]): brakes, tyres, engine,
    /// gearbox and suspension as at the start, damage kept.
    pub(crate) fn reset_car(&mut self) {
        let car = &mut self.state.car;
        grid_world::reset_lines::reset_car(car.owner.vehicle.front_mut());
        car.frame.body.copy_from_slice(&car.owner.vehicle[..vehicle_force::BODY_WORDS]);
    }

    /// The placement of [`Self::place_at_rest`] for the physical record
    /// `physical` (the shared world's body in [`multi::MultiRuntime`]).
    pub(crate) fn placement(
        &self,
        physical: &grid_world::contact_groups::Body,
        point: [f32; 3],
        heading: [f32; 3],
    ) -> Result<Placement, Error> {
        use grid_world::reset_lines;
        if point.iter().chain(&heading).any(|v| !v.is_finite()) {
            return Err(Error("invalid reset placement target"));
        }
        let mut cache = self.cache;
        let [start, end] = reset_lines::limit_cast(point[1]);
        let fraction = self
            .track
            .query(
                [point[0], start, point[2], 1.],
                [point[0], end, point[2], 1.],
                &mut cache,
            )?
            .hit
            .map(|h| h.contact.fraction);
        let limit = reset_lines::placement_limit(point[1], fraction);
        let vehicle = self.state.car.owner.vehicle.clone();
        let pose = spawn::align_below(
            [point[0], limit, point[2]],
            heading,
            placement_wheels(&vehicle),
            spawn::Normalization::ReferenceSse,
            limit,
            |x, z, upper, lower| {
                Ok(self
                    .track
                    .query([x, upper, z, 1.], [x, lower, z, 1.], &mut cache)?
                    .hit
                    .map(|h| upper - (upper - lower) * h.contact.fraction))
            },
        )?
        .matrix();
        let mut placement = Self::posed(physical, vehicle, pose)?;
        reset_lines::stop_drivetrain(&mut placement.vehicle);
        placement.cache = cache;
        Ok(placement)
    }

    /// The car words and `physical` with `pose` set through the pose setter
    /// and both velocities zero; the query cache is filled in by the caller.
    fn posed(
        physical: &grid_world::contact_groups::Body,
        vehicle: grid_world::vehicle_record::Record,
        pose: [f32; 16],
    ) -> Result<Placement, Error> {
        // Linear +15C0 and angular +15D0: every lane zero (0xA69840/0xA69860).
        Self::posed_moving(physical, vehicle, pose, [0.; 4], [0.; 4])
    }

    /// [`Self::posed`] with the given linear and angular velocity lanes.
    fn posed_moving(
        physical: &grid_world::contact_groups::Body,
        mut vehicle: grid_world::vehicle_record::Record,
        pose: [f32; 16],
        linear: [f32; 4],
        angular: [f32; 4],
    ) -> Result<Placement, Error> {
        vehicle[0x15e0 / 4..0x1620 / 4].copy_from_slice(&pose.map(f32::to_bits));
        vehicle[0x15c0 / 4..0x15d0 / 4].copy_from_slice(&linear.map(f32::to_bits));
        vehicle[0x15d0 / 4..0x15e0 / 4].copy_from_slice(&angular.map(f32::to_bits));
        let mut bridged = *physical;
        // Interface-only zero slots of the bridge (as at construction); only
        // the pose and velocity words are taken back.
        for o in [0x328, 0x32c, 0x334, 0x338, 0x33c, 0x340] {
            bridged[o / 4] = 0;
        }
        let written = vehicle_bridge::calculate(
            &vehicle_bridge::State {
                physical: bridged,
                vehicle: suspension_prepare::State {
                    words: vehicle[..vehicle_force::BODY_WORDS].try_into().unwrap(),
                },
                shapes: Vec::new(),
            },
            &vehicle_bridge::Settings {
                notify: true,
                advance: None,
                correction: None,
                group_head: false,
            },
        )?
        .written;
        vehicle[..vehicle_force::BODY_WORDS].copy_from_slice(&written.vehicle.words);
        let mut placed = *physical;
        apply_placement(&mut placed, &written.physical);
        Ok(Placement {
            vehicle,
            physical: placed,
            cache: rectangle_cull::Cache::default(),
        })
    }

    /// Test set-up: put the car at `pose` at rest, keeping everything else.
    #[cfg(test)]
    pub(crate) fn set_pose_at_rest(&mut self, pose: [f32; 16]) {
        let mut placement = Self::posed(
            &self.state.car.owner.physical,
            self.state.car.owner.vehicle.clone(),
            pose,
        )
        .unwrap();
        placement.cache = self.cache;
        apply_placement(&mut self.state.world.groups.bodies[0], &placement.physical);
        self.commit_placement(placement);
    }

    /// Diagnostic: the car moved to `pose` with the given linear and angular
    /// velocity (through the same pose and velocity setters as a re-placement),
    /// keeping its wheels, suspension and query cache.
    pub(crate) fn moving_placement(
        &self,
        physical: &grid_world::contact_groups::Body,
        pose: [f32; 16],
        linear: [f32; 4],
        angular: [f32; 4],
    ) -> Result<Placement, Error> {
        let mut placement =
            Self::posed_moving(physical, self.state.car.owner.vehicle.clone(), pose, linear, angular)?;
        // The suspension takes the change since the saved pose and velocities
        // (+0xB40, +0xB80) for wheel travel: save the new ones, as the
        // vehicle manager does at the end of a tick (`vehicle_manager::repair`).
        placement.vehicle.copy_within(0x15e0 / 4..0x1620 / 4, 0xb40 / 4);
        placement.vehicle.copy_within(0x15c0 / 4..0x15e0 / 4, 0xb80 / 4);
        placement.cache = self.cache;
        Ok(placement)
    }

    pub(crate) fn commit_placement(&mut self, placement: Placement) {
        let car = &mut self.state.car;
        car.frame
            .body
            .copy_from_slice(&placement.vehicle[..vehicle_force::BODY_WORDS]);
        if let Some(registration) = &mut self.deformation_registration {
            registration.owner.clone_from(&placement.vehicle);
        }
        car.owner.vehicle = placement.vehicle;
        car.owner.physical = placement.physical;
        self.cache = placement.cache;
        self.shift = None;
        self.ai_packet = None;
    }

    /// Solved contact notifications of the last successful solo tick
    /// (presentation only; the shared world reports through `MultiRuntime`).
    pub fn impacts(&self) -> Vec<crate::body_impacts::Impact> {
        let contacts = &self.state.world.groups.contacts;
        crate::body_impacts::collect(
            &contacts[..self.last_active_contacts.min(contacts.len())],
            1,
        )
    }

    /// [`Self::impacts`] with what each record touched (packed track chunk
    /// or other static geometry; the solo world has no other cars).
    pub fn contact_impacts(&self) -> Vec<(crate::body_impacts::Impact, multi::Contacted)> {
        let contacts = &self.state.world.groups.contacts;
        contacts[..self.last_active_contacts.min(contacts.len())]
            .iter()
            .filter_map(|c| {
                let impact = crate::body_impacts::collect(std::slice::from_ref(c), 1).pop()?;
                let other = if c[0x28 / 4] == 1 { c[0x2c / 4] } else { c[0x28 / 4] };
                let contacted = if self.track.is_chunk_token(other) {
                    multi::Contacted::Track
                } else {
                    multi::Contacted::Static
                };
                Some((impact, contacted))
            })
            .collect()
    }

    /// Mechanics name of the packed track triangle under a body contact
    /// (presentation only): a short ray through `point` along `normal`, both
    /// ways. Body contact records keep no triangle (their material words are
    /// solver indices), so the surface is queried again.
    pub fn track_surface_at(&self, point: [f32; 3], normal: [f32; 3]) -> Option<&str> {
        let mut cache = grid_world::rectangle_cull::Cache::default();
        let at = |s: f32| [point[0] + normal[0] * s, point[1] + normal[1] * s, point[2] + normal[2] * s, 1.];
        for (a, b) in [(0.25, -0.25), (-0.25, 0.25)] {
            if let Ok(q) = self.track.query(at(a), at(b), &mut cache)
                && let Some(hit) = q.hit
                && let Ok((index, _)) = self.surfaces.contact(hit.contact.material)
            {
                return self.surfaces.mechanics_name(index as u32 + 1);
            }
        }
        None
    }

    /// Height of the packed track surface below `point` (where a detached
    /// body part lands), from a vertical cast starting half a metre above
    /// the point and reaching 100 m below it.
    pub fn ground_below(&self, point: [f32; 3]) -> Option<f32> {
        ground_below(&self.track, point)
    }

    /// [`Self::impacts`] without the records against packed track chunks,
    /// which the drift collision listener 0x64D840 skips (type 11).
    pub fn impacts_off_track(&self) -> Vec<crate::body_impacts::Impact> {
        let contacts = &self.state.world.groups.contacts;
        contacts[..self.last_active_contacts.min(contacts.len())]
            .iter()
            .filter(|c| {
                let other = if c[0x28 / 4] == 1 { c[0x2c / 4] } else { c[0x28 / 4] };
                !self.track.is_chunk_token(other)
            })
            .flat_map(|c| crate::body_impacts::collect(std::slice::from_ref(c), 1))
            .collect()
    }

    /// Opt in to breakable route props (after `prepare_body_geometry`, before
    /// the first tick): breakable boxes get their threshold as contact limit
    /// and break into dynamic pieces (DYNAMIC_PROPS_RESEARCH.md).
    pub fn enable_dynamic_props(&mut self, root: &Path) -> Result<(), Box<dyn std::error::Error>> {
        if self.ticks != 0 || self.props.is_some() {
            return Err("dynamic props must be enabled once before the first tick".into());
        }
        let props = self
            .track
            .props()
            .ok_or("dynamic props require prepared body geometry")?;
        let catalog = crate::dynamic_props::Catalog::read(root, &self.route, props)?;
        let world = crate::dynamic_props::PropWorld::new(catalog);
        world.arm(&mut self.track)?;
        self.props = Some(world);
        Ok(())
    }

    /// Breakable route props when enabled, and the bodies of lost wheels.
    pub fn dynamic_props(&self) -> Option<&crate::dynamic_props::PropWorld> {
        self.props.as_ref()
    }

    /// World bodies: the car, then pieces and lost wheels.
    pub fn bodies(&self) -> &[grid_world::contact_groups::Body] {
        &self.state.world.groups.bodies
    }

    /// Car body contacts plus, with dynamic props, every live piece's contacts.
    /// Prop contacts are recorded with their pool index for break detection.
    fn fresh_contacts(
        &self,
        geometry: &crate::body_geometry::BodyGeometry,
        bodies: &[grid_world::contact_groups::Body],
        remaining: usize,
        recorded: &mut Vec<(usize, crate::dynamic_props::PropContact)>,
        directions: &mut crate::entity_geometry::PairDirections,
        piece_directions: &mut std::sync::Arc<crate::dynamic_props::PieceDirections>,
    ) -> Result<Vec<grid_world::contact_groups::Contact>, Error> {
        let Some(props) = &self.props else {
            let mut out: Vec<_> = geometry
                .contacts_with_props(&self.track, &self.surfaces, bodies, remaining, Some(directions))?
                .into_iter()
                .map(|(c, _)| c)
                .collect();
            if let Some(boxes) = &self.wheel_boxes {
                let more = boxes.with_props(&self.track, &bodies[0], 0, 1, remaining - out.len())?;
                out.extend(more.into_iter().map(|(c, _)| c));
            }
            return Ok(out);
        };
        // The provider fills the world's contact arena after the external
        // (wheel) prefix, so its first slot is the arena less what remains
        // (physical_world, row 15), not the retained pool's length.
        let first = grid_world::MAX_WORLD_CONTACTS
            .checked_sub(remaining)
            .ok_or(Error("invalid geometry capacity"))?;
        let mut out = Vec::new();
        for (c, prop) in geometry.contacts_with_props(
            &self.track,
            &self.surfaces,
            bodies.get(..1).ok_or(Error("missing car body"))?,
            remaining,
            Some(directions),
        )? {
            if let Some(prop) = prop {
                recorded.push((
                    first + out.len(),
                    crate::dynamic_props::PropContact {
                        contact: c,
                        prop,
                        body: 0,
                    },
                ));
            }
            out.push(c);
        }
        if let Some(boxes) = &self.wheel_boxes {
            for (contact, prop) in boxes.with_props(&self.track, &bodies[0], 0, 1, remaining - out.len())? {
                recorded.push((first + out.len(), crate::dynamic_props::PropContact { contact, prop, body: 0 }));
                out.push(contact);
            }
        }
        if props.has_bodies() {
            let more = props.contacts(
                &self.track,
                &self.surfaces,
                bodies,
                &crate::dynamic_props::CarHull::parts(geometry, 0, 1)
                    .chain(crate::dynamic_props::CarHull::wheels(self.wheel_boxes.as_ref(), 0, 1))
                    .collect::<Vec<_>>(),
                geometry.query(),
                remaining - out.len(),
                true,
                piece_directions,
            )?;
            out.extend(more);
        }
        Ok(out)
    }
    pub fn pose(&self) -> [f32; 16] {
        std::array::from_fn(|i| f32::from_bits(self.state.car.owner.physical[0x1d0 / 4 + i]))
    }
    /// Read-only collision world (diagnostics and presentation).
    pub fn route(&self) -> &Route {
        &self.route
    }
    /// The purchased car model this runtime drives.
    pub fn car(&self) -> &Car {
        &self.car
    }
    /// The car's AI traffic extents (AI car state +0x110/+0x114 and bumper
    /// points), from its collision hull and current wheel words.
    /// Each wheel's rolling speed, wheel +0xE0 × +0x104 (0x990FB0 × 0x990DB0,
    /// as the AI car-state update 0x402D20 multiplies them).
    pub fn wheel_rolling_speeds(&self) -> [f32; 4] {
        let b = &self.state.car.owner.vehicle;
        let f = |o: usize| f32::from_bits(b[o / 4]);
        std::array::from_fn(|i| {
            let w = 0x1990 + i * 0x150;
            f(w + 0xe0) * f(w + 0x104)
        })
    }
    /// The AI braking-table grip, 0x9AD500 of the vehicle, which 0x402D20
    /// stores at AI car state +0x144 every update: the mean over the four
    /// wheels of the wheel-history grip factor 0x98DB40, times the contact
    /// material's tyre factor (0x998690) and grip (+8) on a wheel with
    /// contact, scaled by (m·g + D)/(D/(ρ + 0.01) + m·g) with the downforce
    /// D (+0x1F10) and air density ρ (+0x21C4). The tyre factor is 1, as in
    /// the wheel grip of the vehicle step (inactive tyre table,
    /// docs/WHEEL_HISTORY.md). NaN when an input is not finite.
    pub fn ai_table_grip(&self) -> f32 {
        let b = &self.state.car.owner.vehicle;
        let f = |o: usize| f32::from_bits(b[o / 4]);
        let mut sum = 0f32;
        for i in 0..4 {
            let w = 0x1990 + i * 0x150;
            let history = grid_world::grip_history::factor(grid_world::grip_history::Input {
                history: [f(w + 0x11c), f(w + 0x120), f(w + 0x124)],
                scalar_1ffc: f(0x1ffc),
                scalar_1f24: f(0x1f24),
                scalar_1fa4: f(0x1fa4),
                scalar_1fa8: f(0x1fa8),
                wheel_coordinate_z: f(w + 8),
                flag_b12: (b[0xb10 / 4] >> 16) & 255 != 0,
                flag_227c: (b[0x227c / 4] >> (i * 8)) & 255 != 0,
            });
            let Ok(mut grip) = history else {
                return f32::NAN;
            };
            match self.surfaces.history(b[(w + 0xc0) / 4]) {
                Ok(Some(material)) => {
                    grip = (f64::from(material.speed_grip[2]) * f64::from(grip)) as f32;
                }
                Ok(None) => {}
                Err(_) => return f32::NAN,
            }
            sum += grip * 0.25;
        }
        let weight = f64::from(f(0x15a0)) * 9.81;
        let downforce = f64::from(f(0x1f10));
        let grip = (((weight + downforce) / (downforce / (f64::from(f(0x21c4)) + 0.01) + weight))
            * f64::from(sum)) as f32;
        // With the heat extras he knows his cold tyres and faded brakes.
        self.heat.as_ref().map_or(grip, |heat| {
            let own = heat.wheels.iter().map(|w| w.build.grip).sum::<f32>() / 4.;
            grip * heat.braking(own * weight as f32)
        })
    }
    /// Each wheel's ground contact (0x990FC0: the contact material token
    /// wheel +0xC0 is not 0).
    pub fn wheels_in_contact(&self) -> [bool; 4] {
        let b = &self.state.car.owner.vehicle;
        std::array::from_fn(|i| b[(0x1990 + i * 0x150 + 0xc0) / 4] != 0)
    }
    /// Each wheel's driven flag as the AI car state keeps it (+0x250, filled
    /// from 0x990EC0): the wheel's drive share +0x10C is not 0.0 (NaN counts).
    pub fn driven_wheels(&self) -> [bool; 4] {
        let b = &self.state.car.owner.vehicle;
        std::array::from_fn(|i| {
            let share = f32::from_bits(b[(0x1990 + i * 0x150 + 0x10c) / 4]);
            share != 0.
        })
    }
    /// The body dimensions of 0x9B8750 alone: the collision hull's front
    /// (+0xED6C, maximum Z), rear (+0xED88, minimum Z) and half width
    /// (+0xED70, maximum X), without the body offset or the tyres.
    pub fn body_extents(&self) -> crate::ai_driver::Extents {
        crate::ai_driver::Extents {
            half_width: self.hull.max[0],
            front: self.hull.max[2],
            rear: self.hull.min[2],
        }
    }

    /// The normal ground-aligned starting pose at an alternate marker,
    /// without moving the live race car; the lateral offset comes from
    /// `formation` as in [`Self::load_in_formation`].
    pub fn grid_pose(
        &self,
        marker: &grid::Marker,
        formation: &mut Formation,
    ) -> Result<[f32; 16], Error> {
        let owner = &self.state.car.owner.vehicle;
        let front_extent = self.hull.max[2] + f32::from_bits(owner[0x1638 / 4]);
        let lateral = formation.lateral(marker, self.hull.max[0])?;
        grounded_grid_pose(
            &self.track, owner, marker, front_extent, lateral, &mut rectangle_cull::Cache::default(),
        )
    }

    /// Restart Race for a car placed alone: the car takes the next draw of
    /// its formation stream, as the original's race reset (0x65B2C0) places
    /// the field again (0x916F20) on the same grid manager, whose stream is
    /// not reseeded. A car that fills its slot draws nothing and keeps its
    /// starting pose. Call after [`Self::reset`].
    pub fn regrid(&mut self) -> Result<(), Error> {
        let mut formation = self.formation.clone();
        let body = *self.state.world.groups.bodies.first().ok_or(Error("missing car body"))?;
        if let Some(placement) = self.regrid_placement(&body, &mut formation)? {
            apply_placement(&mut self.state.world.groups.bodies[0], &placement.physical);
            self.commit_placement(placement);
        }
        self.formation = formation;
        Ok(())
    }

    /// The car at rest on its slot with the next lateral draw of
    /// `formation`; `None` (no draw) when the car fills the slot.
    pub(crate) fn regrid_placement(
        &self,
        physical: &grid_world::contact_groups::Body,
        formation: &mut Formation,
    ) -> Result<Option<Placement>, Error> {
        let marker = self.grid_slot.marker();
        let Some(lateral) = formation.draw(&marker, self.hull.max[0])? else {
            return Ok(None);
        };
        let owner = &self.state.car.owner.vehicle;
        let front_extent = self.hull.max[2] + f32::from_bits(owner[0x1638 / 4]);
        let mut cache = self.cache;
        let pose = grounded_grid_pose(&self.track, owner, &marker, front_extent, lateral, &mut cache)?;
        self.moving_placement(physical, pose, [0.; 4], [0.; 4]).map(Some)
    }
    pub fn ai_extents(&self) -> crate::ai_driver::Extents {
        crate::ai_driver::Extents::from_vehicle(self.hull, &self.state.car.owner.vehicle)
    }
    pub fn track(&self) -> &Track {
        &self.track
    }
    /// Registered static track shapes (packed chunks, boundary, route props).
    pub fn track_shape_count(&self) -> usize {
        self.track.shape_count()
    }
    /// Read-only purchased surface table (presentation such as tyre audio).
    pub fn surfaces(&self) -> &Surfaces {
        &self.surfaces
    }
    pub fn velocity(&self) -> [f32; 4] {
        std::array::from_fn(|i| f32::from_bits(self.state.car.owner.physical[0x220 / 4 + i]))
    }
    /// World angular velocity of the physical body (rad/s).
    pub fn angular_velocity(&self) -> [f32; 4] {
        std::array::from_fn(|i| f32::from_bits(self.state.car.owner.physical[0x210 / 4 + i]))
    }
    /// Steering lock (vehicle +E54, radians): the wheel angle of a full
    /// steering command; used to normalise AI steering.
    pub fn maximum_steering_angle(&self) -> f32 {
        f32::from_bits(self.state.car.owner.vehicle[0xe54 / 4])
    }
    /// The assisted automatic gearbox has selected reverse (vehicle +196C = 9).
    pub fn reverse_gear(&self) -> bool {
        self.state.car.owner.vehicle[0x196c / 4] == 9
    }
    /// AI race-manager inputs for the next tick (docs/AI_MISTAKES_PACING_RESEARCH.md
    /// §4): the engine torque factor at engine +0xE8 (vehicle +1888, already
    /// clamped as 0x98F2D0 does) and each wheel's grip scale at wheel +0x80
    /// (0x408710), rear L/R, front L/R. Written for AI cars only.
    pub fn set_ai_pacing(&mut self, torque: f32, grip: [f32; 4]) {
        self.state.car.owner.vehicle.front_mut()[0x1888 / 4] = torque.to_bits();
        self.set_ai_grip(grip);
    }

    /// Only the wheel grip scales of [`Self::set_ai_pacing`] (headless runs
    /// without a race manager apply the AI request grips this way).
    pub fn set_ai_grip(&mut self, grip: [f32; 4]) {
        let b = self.state.car.owner.vehicle.front_mut();
        for (i, g) in grip.iter().enumerate() {
            b[(0x1990 + i * 0x150 + 0x80) / 4] = g.to_bits();
        }
    }

    /// Inertia factor of the suspension step (vehicle +21C0, 0x98DC60).
    /// Written for AI cars only; every other car keeps the constructor's 1.
    pub fn set_ai_inertia(&mut self, factor: f32) {
        self.state.car.owner.vehicle.front_mut()[0x21c0 / 4] = factor.to_bits();
    }

    /// Engine damage level (vehicle +CDFC, level 3 of 0x99A4D0).
    pub fn engine_damage(&self) -> f32 {
        f32::from_bits(self.state.car.owner.vehicle[0xcdfc / 4])
    }

    /// Engine failure event 0x401730: raises the radiator (+CDF8) and engine
    /// (+CDFC) damage levels to at least the given ones.
    pub fn raise_engine_damage(&mut self, radiator: f32, engine: f32) {
        self.write_vehicle(|b| {
            for (o, level) in [(0xcdf8, radiator), (0xcdfc, engine)] {
                if level > f32::from_bits(b[o / 4]) {
                    b[o / 4] = level.to_bits();
                }
            }
        });
    }

    /// Tyre failure event 0x404200 on one wheel (RL, RR, FL, FR).
    pub fn blow_tyre(&mut self, wheel: usize) {
        let geometry = self.deformation_enabled;
        let dents = std::mem::take(&mut self.rigid_dents);
        self.write_vehicle(|b| {
            deflate_wheel(b, wheel, geometry);
            if geometry {
                let before = b.to_vec();
                if dents.hide(b, &before, true).is_ok() {
                    b[CENTRE_SHIFT].copy_from_slice(&before[CENTRE_SHIFT]);
                }
            }
        });
        self.rigid_dents = dents;
    }

    /// Edits the vehicle words between ticks; the frame keeps the car's body
    /// words in step with the owner.
    fn write_vehicle(&mut self, edit: impl FnOnce(&mut [u32])) {
        let car = &mut self.state.car;
        edit(&mut car.owner.vehicle);
        car.frame
            .body
            .copy_from_slice(&car.owner.vehicle[..vehicle_force::BODY_WORDS]);
        if let Some(registration) = &mut self.deformation_registration {
            registration.owner.clone_from(&car.owner.vehicle);
        }
    }
}

/// First lattice node (vehicle +0x4880), 400 nodes of 80 bytes.
const LATTICE: std::ops::Range<usize> = 0x4880 / 4..0x4880 / 4 + 400 * 20;
/// The lattice's own shift (+0xC740), which the wheel damage check subtracts
/// from a wheel's displacement.
const CENTRE_SHIFT: std::ops::Range<usize> = 0xc740 / 4..0xc750 / 4;
/// The words the wheel geometry update 0x9BB1E0 writes: displacement, angles
/// and orientation; radius samples; deflated flags.
const WHEEL_GEOMETRY: [std::ops::Range<usize>; 3] =
    [0x1650 / 4..0x17a0 / 4, 0x30c / 4..0x3ac / 4, 0x22e0 / 4..0x22e4 / 4];

/// What the car's lattice moved in ticks in which the car took its contacts as
/// a rigid body (`Registration::rigid`). These dents show, but never bend a
/// wheel, near or far.
#[derive(Clone, Default)]
struct RigidDents {
    /// Per lattice node; empty while there were none.
    nodes: Vec<[f32; 4]>,
    shift: [f32; 4],
}

impl RigidDents {
    /// Adds what the lattice moved from `before` to `after`.
    fn add(&mut self, before: &[u32], after: &[u32]) {
        if before[LATTICE] == after[LATTICE] {
            return;
        }
        self.nodes.resize(400, [0.; 4]);
        let moved = |after: u32, before: u32| f32::from_bits(after) - f32::from_bits(before);
        let nodes = before[LATTICE].as_chunks::<20>().0.iter().zip(after[LATTICE].as_chunks::<20>().0);
        for (dent, (before, after)) in self.nodes.iter_mut().zip(nodes) {
            for (lane, dent) in dent.iter_mut().enumerate() {
                *dent += moved(after[lane], before[lane]);
            }
        }
        for (shift, at) in self.shift.iter_mut().zip(CENTRE_SHIFT) {
            *shift += moved(after[at], before[at]);
        }
    }

    /// Takes these dents out of what the wheels see in `b`: the centre shift
    /// and, after the body was `rebuilt`, the wheel geometry, computed anew
    /// from the wheel words of `before`. The lattice itself stays.
    fn hide(&self, b: &mut [u32], before: &[u32], rebuilt: bool) -> Result<(), Error> {
        if self.nodes.is_empty() {
            return Ok(());
        }
        if rebuilt {
            let mut view = b.to_vec();
            for words in WHEEL_GEOMETRY {
                view[words.clone()].copy_from_slice(&before[words]);
            }
            for (node, dent) in view[LATTICE].as_chunks_mut::<20>().0.iter_mut().zip(&self.nodes) {
                for (word, dent) in node.iter_mut().zip(dent) {
                    *word = (f32::from_bits(*word) - dent).to_bits();
                }
            }
            let view = grid_world::wheel_deformation_state::calculate(&view)?;
            for words in WHEEL_GEOMETRY {
                b[words.clone()].copy_from_slice(&view[words]);
            }
        }
        for (at, shift) in CENTRE_SHIFT.zip(self.shift) {
            b[at] = (f32::from_bits(b[at]) - shift).to_bits();
        }
        Ok(())
    }
}

/// The damage-state apply 0x9DE440 with one more wheel flagged (+22E0): queues
/// the tyre event of a newly flagged wheel, runs the flagged wheels on the
/// deflated radius and, with a deformation grid (`geometry`), refreshes the
/// wheel geometry (0x9BB1E0). The event also sets wheel byte +7C for the AI's
/// failure list, which the port keeps in its race manager.
fn deflate_wheel(b: &mut [u32], wheel: usize, geometry: bool) {
    let flag = |b: &[u32], i: usize| (b[(0x22e0 + i) / 4] >> ((0x22e0 + i) % 4 * 8)) & 255 != 0;
    let events = b[0x21ec / 4] as usize;
    if !flag(b, wheel) && events < 4 {
        b[0x21dc / 4 + events] = 2;
        b[0x21ec / 4] += 1;
    }
    byte(b, 0x22e0 + wheel, 1);
    for i in 0..4 {
        let w = 0x1990 + i * 0x150;
        let radius = if flag(b, i) { 0xf8 } else { 0xf4 };
        b[(w + 0xe0) / 4] = b[(w + radius) / 4];
    }
    if geometry && let Ok(next) = grid_world::wheel_deformation_state::calculate(b) {
        b.copy_from_slice(&next);
        byte(b, 4, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dents_taken_as_a_rigid_body_never_bend_a_wheel() {
        // A 2 x 2 x 2 lattice around four wheels; its front nodes are pushed back.
        let mut b = vec![0u32; 0x21000 / 4];
        let mut set = |o: usize, v: f32| b[o / 4] = v.to_bits();
        for i in 0..4 {
            let w = 0x1990 + i * 0x150;
            set(w, if i % 2 == 0 { -0.7 } else { 0.7 });
            set(w + 8, if i < 2 { -1.3 } else { 1.3 });
            for (at, v) in [(0xe0, 0.33), (0xf4, 0.33), (0xf8, 0.3)] {
                set(w + at, v);
            }
        }
        for (at, v) in [(0xc720, 5.), (0xc730, -2.5), (0xc734, -2.5), (0xc738, -2.5), (0xeefc, 1.), (0xd070, 25.), (0xe25c, 1.), (0xe260, 1.)] {
            set(at, v);
        }
        for node in 0..8 {
            for (lane, bit) in [(0, 1), (1, 2), (2, 4)] {
                set(0x4880 + node * 80 + lane * 4, if node & bit == 0 { -2.5 } else { 2.5 });
            }
        }
        b[0x1620 / 4] = 4;
        b[0xc714 / 4..0xc720 / 4].fill(2);
        byte(&mut b, 0xc7ad, 1);
        let straight = grid_world::wheel_deformation_state::calculate(&b).unwrap();
        let mut dented = straight.clone();
        for node in 4..8 {
            let z = 0x4880 / 4 + node * 20 + 2;
            dented[z] = (f32::from_bits(dented[z]) - 0.4).to_bits();
        }
        dented[0xc748 / 4] = (-0.2f32).to_bits();
        let mut dents = RigidDents::default();
        dents.add(&straight, &dented);
        let bent = grid_world::wheel_deformation_state::calculate(&dented).unwrap();
        let mut kept = bent.clone();
        dents.hide(&mut kept, &straight, true).unwrap();
        let bend = |b: &[u32]| (0..4).map(|i| f32::from_bits(b[0x1658 / 4 + i * 4]).abs()).fold(0., f32::max);
        assert!(bend(&bent) > 0.05, "{}", bend(&bent));
        assert!((bend(&kept) - bend(&straight)).abs() < 1e-5, "{}", bend(&kept));
        // The wheel damage check sees no shift either; the dents stay on the body.
        assert_eq!(f32::from_bits(kept[0xc748 / 4]), 0.);
        assert_eq!(kept[LATTICE], dented[LATTICE]);
        // A later dent of a car that gives way does bend a wheel.
        let mut again = dented.clone();
        for node in 4..8 {
            let z = 0x4880 / 4 + node * 20 + 2;
            again[z] = (f32::from_bits(again[z]) - 0.4).to_bits();
        }
        dents.hide(&mut again, &straight, true).unwrap();
        assert!((bend(&again) - bend(&bent)).abs() < 0.02, "{} {}", bend(&again), bend(&bent));
    }

    #[test]
    fn a_blown_tyre_runs_on_the_deflated_radius_and_reports_once() {
        let mut b = vec![0u32; 0x21000 / 4];
        for i in 0..4 {
            let w = 0x1990 + i * 0x150;
            b[(w + 0xe0) / 4] = 0.33f32.to_bits();
            b[(w + 0xf4) / 4] = 0.33f32.to_bits();
            b[(w + 0xf8) / 4] = 0.25f32.to_bits();
        }
        let radii = |b: &[u32]| -> [f32; 4] {
            std::array::from_fn(|i| f32::from_bits(b[(0x1990 + i * 0x150 + 0xe0) / 4]))
        };
        deflate_wheel(&mut b, 2, false);
        assert_eq!(radii(&b), [0.33, 0.33, 0.25, 0.33]);
        assert_eq!((b[0x21dc / 4], b[0x21ec / 4]), (2, 1));
        assert_eq!(b[0x22e0 / 4], 0x0001_0000);
        // The same wheel again: no second event. Another wheel adds one.
        deflate_wheel(&mut b, 2, false);
        assert_eq!(b[0x21ec / 4], 1);
        deflate_wheel(&mut b, 0, false);
        assert_eq!(radii(&b), [0.25, 0.33, 0.25, 0.33]);
        assert_eq!(b[0x21ec / 4], 2);
    }

    #[test]
    #[ignore = "requires purchased GRID source progress and vehicle resources"]
    fn source_driving_lap_progress() {
        std::thread::Builder::new().stack_size(16*1024*1024).spawn(||{
            use grid_world::lap_timing::{State as Lap,Event};
            let root=std::env::var_os("GRID_GAME_ROOT").unwrap();let root=Path::new(&root);
            let prepared=crate::lap_progress::load(root).unwrap();assert_eq!(prepared.course.gate_count(),71);assert_eq!(prepared.progress.points.len(),389);
            let (center,forward)=prepared.course.gate_frame(0).unwrap();
            let at=|sign:f64|[(center[0]+sign*2.*forward[0]) as f32,center[1] as f32,(center[2]+sign*2.*forward[1]) as f32];
            let mut positions=vec![at(1.)];positions.extend(prepared.progress.points.iter().filter(|p|p.distance>2.).map(|p|p.position));positions.push(at(1.));
            let traverse=||{
                let mut state=Lap::new(&prepared.course,at(-1.)).unwrap();let mut events=Vec::new();
                for (i,&position) in positions.iter().enumerate(){let output=state.advance(&prepared.course,position,(i+1) as f64*0.1).unwrap();state=output.state;events.extend(output.events);}
                (state,events)
            };
            let (lap,events)=traverse();assert_eq!((lap.attempts,lap.valid_laps),(1,1));assert!(lap.last_lap.as_ref().unwrap().valid);assert_eq!(lap.last_lap.as_ref().unwrap().sectors.len(),3);assert!(lap.last_lap.as_ref().unwrap().sectors.iter().all(Option::is_some));assert_eq!(events.iter().filter(|e|matches!(e,Event::Checkpoint{..})).count(),2);
            assert_eq!(traverse(),(lap.clone(),events));
            let mut reverse=Lap::new(&prepared.course,at(-1.)).unwrap();
            let mut reversed:Vec<_>=prepared.progress.points.iter().filter(|p|p.distance>2.).rev().map(|p|p.position).collect();reversed.push(at(-1.));
            for (i,&p) in reversed.iter().enumerate(){reverse=reverse.advance(&prepared.course,p,(i+1) as f64*0.1).unwrap().state;}
            assert_eq!(reverse.valid_laps,0);assert!(reverse.elapsed().is_none());
            // Actual car ticks retain all existing vehicle/world behavior.
            let mut baseline=Runtime::lacetti(root,"slot_00",200679).unwrap();let mut timed=Runtime::lacetti(root,"slot_00",200679).unwrap();timed.enable_lap_timing(root).unwrap();
            let mut started=0;let controls=Controls{throttle:1.,..Default::default()};
            for _ in 0..300{
                baseline.tick(controls).unwrap();timed.tick(controls).unwrap();started+=timed.lap_events.iter().filter(|e|matches!(e,Event::Started{..})).count();
                assert_eq!(timed.state.car.owner.vehicle,baseline.state.car.owner.vehicle);assert_eq!(timed.state.car.owner.physical,baseline.state.car.owner.physical);assert_eq!(timed.state.world.groups.contacts,baseline.state.world.groups.contacts);assert_eq!(timed.state.world.manager.rows,baseline.state.world.manager.rows);
            }
            assert_eq!(started,1);assert_eq!(timed.lap.as_ref().unwrap().valid_laps,0);assert_eq!(timed.lap.as_ref().unwrap().passed_gates(),1);assert_eq!(timed.lap.as_ref().unwrap().next_gate,22);assert!(timed.lap.as_ref().unwrap().elapsed().unwrap()>0.);
            timed.lap.as_mut().unwrap().next_gate=71;
            let before=timed.state.clone();let before_lap=timed.lap.clone();let cache=timed.cache;let tick=timed.ticks;
            assert!(timed.tick(controls).is_err());assert_eq!(timed.state.car.owner.vehicle,before.car.owner.vehicle);assert_eq!(timed.state.car.owner.physical,before.car.owner.physical);assert_eq!(timed.state.world.groups.contacts,before.world.groups.contacts);assert_eq!(timed.state.world.manager.rows,before.world.manager.rows);assert_eq!(timed.lap,before_lap);assert_eq!(timed.cache.plane,cache.plane);assert_eq!(timed.ticks,tick);
            timed.reset();assert_eq!(timed.ticks,0);assert!(timed.lap.as_ref().unwrap().elapsed().is_none());assert!(timed.lap_events.is_empty());
            // Row 144: a carried start dirt survives a reset; it clamps to 0..1.
            timed.set_start_dirt(0.4);timed.reset();assert_eq!(timed.dirt(),0.4);timed.set_start_dirt(2.);assert_eq!(timed.dirt(),1.);timed.set_start_dirt(0.);timed.reset();assert_eq!(timed.dirt(),0.);
            eprintln!("source_lap_progress gates=71 points=389 sectors=3 ordered_kinematic_lap_valid=1 source_path_repeat_exact=1 reverse_path_valid_laps=0 actual_driving_ticks=300 actual_start_events={started} no_vehicle_world_feedback=1 late_timing_failure_atomic=1 reset_waits_for_finish=1");
        }).unwrap().join().unwrap();
    }

    fn marker(width: f32) -> grid::Marker {
        let h = width * 0.5;
        grid::Marker {
            raw_transform: [0.; 16],
            corners: [[h, 0., 2.], [-h, 0., 2.], [h, 0., -2.]],
            center: [0.; 3],
            forward: [0., 0., 1.],
        }
    }

    #[test]
    fn formation_draws_only_where_the_slot_is_wider_than_the_car() {
        let mut reference = crate::series::Mt::new(FORMATION_SEED);
        let mut formation = Formation::default();
        // A car that fills its slot takes no draw from the field's stream.
        assert_eq!(formation.lateral(&marker(1.612), 0.913).unwrap(), 0.);
        for _ in 0..3 {
            let slack = 1. - 0.913f32;
            let u = f64::from(reference.next_u32()) / 4_294_967_296.;
            let expected = (f64::from(-slack) + u * f64::from(2. * slack)) as f32;
            let lateral = formation.lateral(&marker(2.), 0.913).unwrap();
            assert!((lateral - expected).abs() < 1e-6, "{lateral} {expected}");
            assert!(lateral.abs() <= slack);
        }
    }

    #[test]
    #[ignore = "requires purchased GRID car and route resources"]
    fn formation_offsets_follow_each_routes_slot_widths() {
        // Validation over start layouts: Milan and Donington slots (1.61 m,
        // 1.0 m) hold a Lacetti without room, Shibuya and the Detroit
        // stadium (2.0 m) leave it 0.087 m each side; the Milan 1.61 m slots
        // still leave room for the narrow open-wheelers (fmj).
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let half = |stem: &str| -> f32 {
            let car = Car::new(stem).unwrap();
            let bytes = read(root, &car.file(".ned"), 16 << 20).unwrap();
            let ned = binxml::read(&bytes).unwrap();
            car_collision::read(&ned).unwrap().bounds.max[0]
        };
        for (path, stem, room) in [
            (crate::route::MILAN, "lac", false),
            (crate::route::DONINGTON, "lac", false),
            (crate::route::SHIBUYA, "lac", true),
            (crate::route::DETROIT_STADIUM, "lac", true),
            (crate::route::MILAN, "fmj", true),
        ] {
            let route = Route::new(path).unwrap();
            let bytes = read(root, &route.file("grids.pssg"), 256 << 20).unwrap();
            let tree = grid_formats::pssg::read_tree(&bytes).unwrap();
            let half_width = half(stem);
            let mut formation = Formation::default();
            for slot in 0..8 {
                let name = format!("slot_{slot:02}");
                let m = grid::read_slot(&tree, name.as_bytes(), route.subroute()).unwrap();
                let slack = spawn::reference_lateral_slack(m.corners, half_width).unwrap();
                let lateral = formation.lateral(&m, half_width).unwrap();
                assert_eq!(slack.is_some(), room, "{path} {stem} {name}");
                assert!(lateral.abs() <= slack.unwrap_or(0.), "{path} {name}");
                assert_eq!(lateral != 0., room, "{path} {stem} {name}");
            }
        }
    }

    #[test]
    #[ignore = "requires purchased GRID car and route resources"]
    fn ai_extents_are_each_cars_hull_and_body_offset() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                // collision_main bounds (docs/CAR_COLLISION.md) and body
                // offset Z (+0x1638) of each car; no tyre reaches past them.
                for (stem, half_width, max_z, min_z, offset_z) in [
                    (
                        "lac",
                        0.913279f32,
                        2.241661f32,
                        -2.237876f32,
                        -0.14642298f32,
                    ),
                    ("bmw", 0.947784, 2.258862, -2.237876, -0.1827681),
                ] {
                    let car = Car::new(stem).unwrap();
                    let runtime =
                        Runtime::load(root, &Route::default(), &car, "slot_01", 200679).unwrap();
                    assert_eq!(
                        f32::from_bits(runtime.state.car.owner.vehicle[0x1638 / 4]),
                        offset_z
                    );
                    let e = runtime.ai_extents();
                    assert_eq!(
                        (e.half_width, e.front, e.rear),
                        (half_width, max_z + offset_z, min_z + offset_z),
                        "{stem}"
                    );
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// 0x9AD500 on a settled car: every wheel on the slot's tarmac (grip
    /// 2.2, docs/SURFACE_MECHANICS.md) with a full grip history and no
    /// downforce gives 2.2, the live Lacetti +0x144 of F469 (2.18-2.20).
    #[test]
    #[ignore = "requires purchased GRID car and route resources"]
    fn ai_table_grip_of_a_settled_car_is_the_tarmac_grip() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let car = Car::new("lac").unwrap();
                let mut runtime =
                    Runtime::load(root, &Route::default(), &car, "slot_01", 200679).unwrap();
                for _ in 0..200 {
                    runtime.tick(Controls::default()).unwrap();
                }
                assert!(runtime.wheels_in_contact().iter().all(|&c| c));
                let grip = runtime.ai_table_grip();
                assert!((grip - 2.2).abs() < 0.005, "{grip}");
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    #[ignore = "requires purchased GRID car and route resources"]
    fn track_surface_under_a_body_contact() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let car = Car::new("lac").unwrap();
                let runtime =
                    Runtime::load(root, &Route::default(), &car, "slot_01", 200679).unwrap();
                let p = runtime.pose();
                let (start, end) = ([p[12], p[13] + 1., p[14], 1.], [p[12], p[13] - 4., p[14], 1.]);
                let mut cache = rectangle_cull::Cache::default();
                let hit = runtime.track.query(start, end, &mut cache).unwrap().hit.unwrap();
                let t = hit.contact.fraction;
                let ground = std::array::from_fn(|j| start[j] + (end[j] - start[j]) * t);
                let name = runtime.track_surface_at(ground, [0., 1., 0.]).unwrap();
                println!("grid_slot_surface name={name}");
                let bank = crate::collision_audio::Bank::load(root).unwrap();
                assert_eq!(bank.car_scrape.get(name).map(String::as_str), Some("CarScrapeSideRoad"));
                // A metre off the surface the short ray finds nothing.
                let above = [ground[0], ground[1] + 1., ground[2]];
                assert_eq!(runtime.track_surface_at(above, [0., 1., 0.]), None);
                assert!(runtime.contact_impacts().is_empty());
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    #[ignore = "requires purchased sources and private contact/event/deformation parameters"]
    fn source_driving_deformation_callbacks() {
        std::thread::Builder::new().stack_size(16*1024*1024).spawn(||{
            let root=std::env::var_os("GRID_GAME_ROOT").unwrap();let root=Path::new(&root);
            let read_env=|name|grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
            let table=read_env("GRID_CONTACT_DIRECTIONS");
            let (limit,bulk)=crate::deformation_parameters::read(&read_env("GRID_DEFORMATION_PARAMETERS")).unwrap();
            let mut runtime=Runtime::lacetti(root,"slot_00",200679).unwrap();
            let mut geometry=runtime.prepare_body_geometry(root,&table).unwrap();
            runtime.enable_deformation(root,&mut geometry).unwrap();
            runtime.body_events=Some(crate::body_impact_parameters::read(&read_env("GRID_BODY_EVENT_PARAMETERS")).unwrap());
            runtime.register_deformation_callbacks(limit,bulk,1).unwrap();
            runtime.enable_lap_timing(root).unwrap();
            let pristine=runtime.state.car.owner.vehicle[0x4880/4..0xc580/4].to_vec();
            let controls=Controls{throttle:1.,steering:0.25,..Default::default()};
            // Inconsistent globals fail inside the physical phase after the
            // driver/publication/query stage, preserving all committed owners.
            runtime.deformation_registration.as_mut().unwrap().bulk.generation[0]+=1.;
            let before=runtime.state.clone();let seed=runtime.deformation_registration.as_ref().unwrap().random_seed;let cache=runtime.cache;
            let shape_contacts=geometry.contacts(&runtime.track,&runtime.surfaces,&before.world.groups.bodies[..1],64).unwrap();
            assert!(runtime.tick_with_deforming_body_geometry(controls,&mut geometry).is_err());
            assert_eq!(runtime.state.car.owner.vehicle,before.car.owner.vehicle);assert_eq!(runtime.state.car.owner.physical,before.car.owner.physical);
            assert_eq!(runtime.state.world.groups.contacts,before.world.groups.contacts);assert_eq!(runtime.state.world.manager.rows,before.world.manager.rows);
            assert_eq!(runtime.deformation_registration.as_ref().unwrap().random_seed,seed);assert_eq!(runtime.ticks,0);assert_eq!(runtime.cache.plane,cache.plane);
            assert_eq!(geometry.contacts(&runtime.track,&runtime.surfaces,&before.world.groups.bodies[..1],64).unwrap(),shape_contacts);
            runtime.reset();
            let drive=|runtime:&mut Runtime,geometry:&mut crate::body_geometry::BodyGeometry|{
                let mut contacts=0;
                // First mid-run tick (>=150) with pending deformed geometry
                // (C7F2). Its timing follows the launch (165 before the F417
                // engine reset; now 160).
                let mut checked=None;
                for _ in 0..600 {
                    if checked.is_none() && runtime.ticks>=150 && runtime.state.car.owner.vehicle[0xc7f0/4]&0xff0000!=0 {
                        let tick=runtime.ticks;checked=Some(tick);
                        let good_lap=runtime.lap.clone();
                        runtime.lap.as_mut().unwrap().next_gate=71;
                        let before=runtime.state.clone();let before_lap=runtime.lap.clone();let cache=runtime.cache;
                        let registration=runtime.deformation_registration.as_ref().unwrap().clone();
                        let shape_contacts=geometry.contacts(&runtime.track,&runtime.surfaces,&before.world.groups.bodies[..1],64).unwrap();
                        assert_eq!(runtime.tick_with_deforming_body_geometry(controls,geometry).err().unwrap().0,"invalid prototype lap interval");
                        assert_eq!(runtime.state.car.owner.vehicle,before.car.owner.vehicle);assert_eq!(runtime.state.car.owner.physical,before.car.owner.physical);
                        assert_eq!(runtime.state.world.groups.contacts,before.world.groups.contacts);assert_eq!(runtime.state.world.manager.rows,before.world.manager.rows);
                        assert_eq!(runtime.lap,before_lap);assert_eq!(runtime.ticks,tick);assert_eq!(runtime.cache.plane,cache.plane);
                        let after=runtime.deformation_registration.as_ref().unwrap();
                        assert_eq!((after.random_seed,after.bulk_calls,after.records),(registration.random_seed,registration.bulk_calls,registration.records));
                        assert_eq!(geometry.contacts(&runtime.track,&runtime.surfaces,&before.world.groups.bodies[..1],64).unwrap(),shape_contacts);
                        runtime.lap=good_lap;
                    }
                    runtime.tick_with_deforming_body_geometry(controls,geometry).unwrap_or_else(|e|panic!("callback tick {}: {e}",runtime.ticks+1));contacts+=runtime.last_body_contacts;
                }
                eprintln!("source_deformation_pending_geometry_check_tick={checked:?}");
                assert!(checked.is_some());
                contacts
            };
            let contacts=drive(&mut runtime,&mut geometry);let first=runtime.state.clone();let registration=runtime.deformation_registration.as_ref().unwrap().clone();let first_cache=runtime.cache;
            assert!(contacts>0);assert!(registration.bulk_calls>0);
            let changed=runtime.state.car.owner.vehicle[0x4880/4..0xc580/4]!=pristine;
            let owner=&runtime.state.car.owner.vehicle;
            let node_count=(0..3).map(|i|owner[0xc714/4+i] as usize).product::<usize>();
            let moved_positions=(0..node_count).filter(|&i|(0..3).any(|a|owner[0x4880/4+i*20+a]!=pristine[i*20+a])).count();
            let maximum_displacement=(0..node_count).map(|i|{(0..3).map(|a|{let d=f32::from_bits(owner[0x4880/4+i*20+a])-f32::from_bits(pristine[i*20+a]);d*d}).sum::<f32>().sqrt()}).fold(0f32,f32::max);
            assert!(moved_positions>0 && maximum_displacement>0.);
            runtime.reset();let repeated=drive(&mut runtime,&mut geometry);
            assert_eq!(contacts,repeated);assert_eq!(runtime.state.car.owner.vehicle,first.car.owner.vehicle);assert_eq!(runtime.state.car.owner.physical,first.car.owner.physical);
            assert_eq!(runtime.state.car.owner.damage_random_state,first.car.owner.damage_random_state);
            assert_eq!(runtime.state.world.groups.bodies,first.world.groups.bodies);assert_eq!(runtime.state.world.groups.contacts,first.world.groups.contacts);assert_eq!(runtime.state.world.groups.world,first.world.groups.world);
            assert_eq!(runtime.state.world.manager.rows,first.world.manager.rows);assert_eq!(runtime.state.world.manager.workspace,first.world.manager.workspace);
            let replay=runtime.deformation_registration.as_ref().unwrap();assert_eq!((replay.random_seed,replay.bulk_calls,replay.records),(registration.random_seed,registration.bulk_calls,registration.records));assert_eq!(runtime.cache.plane,first_cache.plane);
            eprintln!("source_deformation_callbacks ticks=600 replay_ticks=600 body_contacts={contacts} bulk_calls={} records={} crt_seed={:08x} nodes_changed={changed} moved_positions={moved_positions} maximum_displacement={maximum_displacement} late_physical_failure_atomic=1 late_timing_failure_after_dirty_geometry_atomic=1 reset_replay_exact=1 authored_grid_changes=0",registration.bulk_calls,registration.records,registration.random_seed);
        }).unwrap().join().unwrap();
    }

    /// Row 767: an impact strong enough for the car's body destroys the engine
    /// (status 5), the car loses its drive for good, and a reset repairs it.
    /// The Lacetti's walls near the grid are hit at 15 to 20 m/s, so the test
    /// lowers the speed the impact needs (`policy_global_factor`, +D22C); the
    /// same drive with the game's value keeps the car running.
    #[test]
    #[ignore = "requires purchased sources and private contact/event/deformation parameters"]
    fn a_strong_impact_destroys_the_engine_until_a_reset() {
        std::thread::Builder::new().stack_size(16 * 1024 * 1024).spawn(|| {
            let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
            let root = Path::new(&root);
            let read_env = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
            let table = read_env("GRID_CONTACT_DIRECTIONS");
            let (limit, bulk) = crate::deformation_parameters::read(&read_env("GRID_DEFORMATION_PARAMETERS")).unwrap();
            let events = crate::body_impact_parameters::read(&read_env("GRID_BODY_EVENT_PARAMETERS")).unwrap();
            let start = |factor: f32| {
                let mut bulk = bulk.clone();
                bulk.policy_global_factor *= factor;
                let mut car = Runtime::lacetti(root, "slot_00", 200679).unwrap();
                let mut geometry = car.prepare_body_geometry(root, &table).unwrap();
                car.enable_deformation(root, &mut geometry).unwrap();
                car.body_events = Some(events);
                car.register_deformation_callbacks(limit, bulk, 1).unwrap();
                (car, geometry)
            };
            let speed = |car: &Runtime| car.velocity().iter().map(|v| v * v).sum::<f32>().sqrt();
            let full = Controls { throttle: 1., steering: 0.25, ..Default::default() };
            let (mut car, mut geometry) = start(0.05);
            while !car.engine_failed() {
                assert!(car.ticks < 600, "no impact destroyed the engine");
                car.tick_with_deforming_body_geometry(full, &mut geometry).unwrap();
            }
            let (tick, before) = (car.ticks, speed(&car));
            assert_eq!(car.state.car.owner.vehicle[0xc7a0 / 4], 1, "the impact is active");
            assert!(car.wrecked() && car.not_running() && car.terminal_wheel().is_none());
            for _ in 0..600 {
                car.tick_with_deforming_body_geometry(full, &mut geometry).unwrap();
                assert!(car.engine_failed());
            }
            println!("engine destroyed at tick {tick}, {before} m/s, {} m/s ten seconds later", speed(&car));
            assert!(speed(&car) < 1.0_f32.max(before * 0.5), "the car drives on at {} m/s", speed(&car));
            car.reset();
            assert!(!car.wrecked() && !car.not_running());
            for _ in 0..60 {
                car.tick_with_deforming_body_geometry(Controls { steering: 0., ..full }, &mut geometry).unwrap();
            }
            assert!(!car.wrecked());
            let (mut car, mut geometry) = start(1.);
            while car.ticks < tick + 60 {
                car.tick_with_deforming_body_geometry(full, &mut geometry).unwrap();
            }
            assert!(!car.wrecked(), "the game's own limit");
        }).unwrap().join().unwrap();
    }

    /// Row 144: a dented body packed at a race end (0x98A5E0) comes back in
    /// the next race's fresh car (0x9A73D0) to a seventh of each axis's
    /// largest dent, with the hull rebuilt, and a restart keeps it.
    #[test]
    #[ignore = "requires purchased sources and private contact/event/deformation parameters"]
    fn a_carried_deformation_snapshot_restores_the_dents() {
        std::thread::Builder::new().stack_size(16*1024*1024).spawn(||{
            let root=std::env::var_os("GRID_GAME_ROOT").unwrap();let root=Path::new(&root);
            let read_env=|name|grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
            let table=read_env("GRID_CONTACT_DIRECTIONS");
            let (limit,bulk)=crate::deformation_parameters::read(&read_env("GRID_DEFORMATION_PARAMETERS")).unwrap();
            let events=crate::body_impact_parameters::read(&read_env("GRID_BODY_EVENT_PARAMETERS")).unwrap();
            let start=|| {
                let mut runtime=Runtime::lacetti(root,"slot_00",200679).unwrap();
                let mut geometry=runtime.prepare_body_geometry(root,&table).unwrap();
                runtime.enable_deformation(root,&mut geometry).unwrap();
                runtime.body_events=Some(events);
                runtime.register_deformation_callbacks(limit,bulk.clone(),1).unwrap();
                (runtime,geometry)
            };
            let (mut raced,mut geometry)=start();
            let controls=Controls{throttle:1.,steering:0.25,..Default::default()};
            for _ in 0..600 { raced.tick_with_deforming_body_geometry(controls,&mut geometry).unwrap(); }
            let snapshot=raced.deformation_snapshot().unwrap();
            let (mut next,mut next_geometry)=start();
            let pristine=next.state.car.owner.vehicle.clone();
            assert!(Runtime::lacetti(root,"slot_00",200679).unwrap().deformation_snapshot().is_none());
            next.apply_deformation_snapshot(&snapshot,&mut next_geometry).unwrap();
            let (a,b,p)=(&raced.state.car.owner.vehicle,&next.state.car.owner.vehicle,&pristine);
            let scale:[f32;3]=std::array::from_fn(|i|f32::from_le_bytes(snapshot[i*4..i*4+4].try_into().unwrap()));
            assert!(scale.iter().any(|s|*s>0.01),"{scale:?}");
            let node_count=(0..3).map(|i|b[0xc714/4+i] as usize).product::<usize>();
            let mut moved=0;
            for i in 0..node_count {
                for (axis,s) in scale.iter().enumerate() {
                    let at=0x4880/4+i*20+axis;
                    let (raced,restored)=(f32::from_bits(a[at]),f32::from_bits(b[at]));
                    assert!((raced-restored).abs()<=s/14.+1e-5,"node {i} axis {axis}: {raced} {restored}");
                    moved+=usize::from(b[at]!=p[at]);
                }
                let health=(b[0xc580/4+i/4]>>(i%4*8)) as u8;
                assert!([0,85,170,255].contains(&health));
            }
            assert!(moved>0);
            // The hull rebuilt from the restored nodes (C7F2 consumed) and a
            // second pack gives the same nodes.
            assert_eq!((b[0xc7f0/4]>>16)&255,0);
            assert_eq!(next.deformation_snapshot().unwrap()[0xc..],snapshot[0xc..]);
            let restored=next.state.car.owner.vehicle.clone();
            for _ in 0..10 { next.tick_with_deforming_body_geometry(Controls::default(),&mut next_geometry).unwrap(); }
            next.reset();
            // A restart returns to the restored body; reset re-arms the hull
            // rebuild (C7F2) so the external geometry follows those nodes.
            let mut expected=restored;
            byte(&mut expected,0xc7f2,1);
            assert_eq!(next.state.car.owner.vehicle,expected);
            eprintln!("deformation_snapshot scale={scale:?} moved_axes={moved} nodes={node_count}");
        }).unwrap().join().unwrap();
    }

    #[test]
    #[ignore = "requires purchased GRID sources and private contact directions"]
    fn source_driving_source_deformation() {
        std::thread::Builder::new().stack_size(16*1024*1024).spawn(||{
            let root=std::env::var_os("GRID_GAME_ROOT").unwrap();let root=Path::new(&root);
            let table=grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
            let mut runtime=Runtime::lacetti(root,"slot_00",200679).unwrap();
            let history=runtime.state.car.owner.vehicle[0x290/4..0x300/4].to_vec();
            let preserved=runtime.state.car.owner.vehicle[0xc780/4];
            let mut geometry=runtime.prepare_body_geometry(root,&table).unwrap();
            runtime.enable_deformation(root,&mut geometry).unwrap();
            assert_eq!(&runtime.state.car.owner.vehicle[0x290/4..0x300/4],history);
            assert_eq!(runtime.state.car.owner.vehicle[0xc780/4],preserved);
            assert_eq!(runtime.state.car.owner.vehicle[0xc7f8/4],0xd240);
            assert_eq!(f32::from_bits(runtime.state.car.owner.vehicle[0xee40/4]),0.1);
            assert_eq!(f32::from_bits(runtime.state.car.owner.vehicle[0xeef8/4]),0.001);
            assert_eq!(f32::from_bits(runtime.state.car.owner.vehicle[0xeefc/4]),1.);
            let controls=Controls{throttle:1.,steering:0.25,..Default::default()};
            assert!(runtime.tick_with_body_geometry(controls,&geometry).is_err());
            // Fail after the driver and staged geometry update, before world
            // commit. Preserve physical/world/cache and actual query geometry.
            byte(&mut runtime.state.car.owner.vehicle,0xc7f2,1);
            runtime.state.car.owner.vehicle[0xcd9c/4]=0;
            let before=runtime.state.clone();let cache=runtime.cache;
            let actual=geometry.contacts(&runtime.track,&runtime.surfaces,&before.world.groups.bodies,64).unwrap();
            assert!(runtime.tick_with_deforming_body_geometry(controls,&mut geometry).is_err());
            assert_eq!(runtime.state.car.owner.vehicle,before.car.owner.vehicle);
            assert_eq!(runtime.state.car.owner.physical,before.car.owner.physical);
            assert_eq!(runtime.state.world.groups.contacts,before.world.groups.contacts);
            assert_eq!(runtime.state.world.manager.rows,before.world.manager.rows);
            assert_eq!(runtime.cache.plane,cache.plane);assert_eq!(runtime.ticks,0);
            assert_eq!(geometry.contacts(&runtime.track,&runtime.surfaces,&before.world.groups.bodies,64).unwrap(),actual);
            runtime.reset();
            let drive=|runtime:&mut Runtime,geometry:&mut crate::body_geometry::BodyGeometry|{
                let mut contacts=0;
                for tick in 0..600 {
                    if tick==80 {
                        // Explicit authored grid displacement to exercise the
                        // integrated consumer; not a collision-production claim.
                        let b=&mut runtime.state.car.owner.vehicle;
                        let count=(0..3).map(|i|b[0xc714/4+i] as usize).product::<usize>();
                        for i in 0..count{let at=(0x4880+i*80)/4;b[at]=(f32::from_bits(b[at])+0.1).to_bits();}
                        byte(b,0xc7f2,1);
                    }
                    runtime.tick_with_deforming_body_geometry(controls,geometry).unwrap();
                    contacts+=runtime.last_body_contacts;
                    assert_eq!(runtime.state.car.owner.vehicle[0xc7f0/4]>>16&255,0);
                    assert_eq!(runtime.state.car.owner.vehicle[0xc7f8/4],0xd240);
                }
                contacts
            };
            let contacts=drive(&mut runtime,&mut geometry);assert!(contacts>0);
            let first=runtime.state.clone();let first_cache=runtime.cache;let last=runtime.last_body_contacts;
            runtime.reset();let repeated=drive(&mut runtime,&mut geometry);
            assert_eq!(contacts,repeated);assert_eq!(runtime.state.car.owner.vehicle,first.car.owner.vehicle);
            assert_eq!(runtime.state.car.owner.physical,first.car.owner.physical);
            assert_eq!(runtime.state.car.owner.damage_random_state,first.car.owner.damage_random_state);
            assert_eq!(runtime.state.car.frame.body,first.car.frame.body);assert_eq!(runtime.state.car.frame.solver,first.car.frame.solver);
            assert_eq!(runtime.state.world.groups.bodies,first.world.groups.bodies);
            assert_eq!(runtime.state.world.groups.contacts,first.world.groups.contacts);
            assert_eq!(runtime.state.world.groups.world,first.world.groups.world);
            assert_eq!(runtime.state.world.manager.rows,first.world.manager.rows);
            assert_eq!(runtime.state.world.manager.workspace,first.world.manager.workspace);
            assert_eq!(runtime.state.world.manager.ends,first.world.manager.ends);
            assert_eq!(runtime.cache.plane,first_cache.plane);assert_eq!(runtime.last_body_contacts,last);assert_eq!(runtime.ticks,600);
            eprintln!("source_deformation_runtime ticks=600 replay_ticks=600 body_contacts={contacts} source_history_preserved=1 late_failure_atomic=1 reset_replay_exact=1 supplied_grid_change=1 physical_bulk_callbacks=0");
        }).unwrap().join().unwrap();
    }

    #[test]
    #[ignore = "requires purchased GRID sources and private contact directions"]
    fn source_driving_deformed_body_geometry() {
        std::thread::Builder::new().stack_size(16*1024*1024).spawn(|| {
            let root=std::env::var_os("GRID_GAME_ROOT").unwrap();let root=Path::new(&root);
            let runtime=Runtime::lacetti(root,"slot_00",200679).unwrap();
            let table=grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
            let ned=read(root,"cars/lac/lac.ned",16*1024*1024).unwrap();
            let offset=std::array::from_fn(|j|f32::from_bits(runtime.state.car.owner.vehicle[0x1630/4+j]));
            let mut geometry=crate::body_geometry::BodyGeometry::read(&ned,offset,&table).unwrap();
            let prepared=crate::source_deformation::load(root,"lac").unwrap();let d=&prepared.construction().unwrap().initialized;
            let dimensions:[usize;3]=std::array::from_fn(|i|d[0xa414/4+i] as usize);
            let spacing=f32::from_bits(d[0xa420/4]);let minimum=std::array::from_fn(|i|f32::from_bits(d[0xa430/4+i]));
            let positions:Vec<[f32;4]>=(0..dimensions.iter().product::<usize>()).map(|i|std::array::from_fn(|a|f32::from_bits(d[(0x2580+i*80)/4+a]))).collect();
            let grid=|positions|grid_world::deformation_grid::Grid{dimensions,spacing,minimum,positions};
            geometry.rebuild_from_deformation(&grid(&positions)).unwrap();
            let mut lowered=runtime.state.car.owner.physical;lowered[0x1c4/4]=(f32::from_bits(lowered[0x1c4/4])-0.5).to_bits();
            let contacts=|geometry:&crate::body_geometry::BodyGeometry|geometry.contacts(&runtime.track,&runtime.surfaces,&[lowered],64).unwrap();
            let pristine=contacts(&geometry);assert!(!pristine.is_empty());
            let displaced:Vec<_>=positions.iter().map(|p|[p[0]+0.25,p[1],p[2],p[3]]).collect();
            geometry.rebuild_from_deformation(&grid(&displaced)).unwrap();
            let deformed=contacts(&geometry);assert!(!deformed.is_empty());assert_ne!(deformed,pristine);
            let mut invalid=displaced.clone();invalid.last_mut().unwrap()[0]=f32::NAN;
            assert!(geometry.rebuild_from_deformation(&grid(&invalid)).is_err());
            assert_eq!(contacts(&geometry),deformed);
            geometry.rebuild_from_deformation(&grid(&positions)).unwrap();assert_eq!(contacts(&geometry),pristine);
            // Actual geometry + complete owned wheel/view publication, including
            // a failure reached after successful staged shape construction.
            let mut publication=runtime.state.car.owner.clone();
            publication.vehicle[0x2300/4..0xc800/4].copy_from_slice(d);
            publication.vehicle[0xd240/4..0xd240/4+prepared.settings.len()].copy_from_slice(&prepared.settings);
            publication.vehicle[0xc7f8/4]=0xd240;
            publication.vehicle[0xee40/4]=0.1f32.to_bits();
            publication.vehicle[0xeefc/4]=1f32.to_bits();
            for at in [0xcd90,0xcd94,0xcd98,0xcd9c]{publication.vehicle[at/4]=0.1f32.to_bits();}
            for i in 0..4 {
                let anchor: [u32;4]=publication.vehicle[(0x1990+i*0x150)/4..(0x1990+i*0x150)/4+4].try_into().unwrap();
                publication.vehicle[(0xcda0+i*16)/4..(0xcda0+i*16)/4+4].copy_from_slice(&anchor);
            }
            let published=geometry.publish_deformation(&publication,DELTA).unwrap();
            assert_eq!(contacts(&geometry),pristine);
            assert_eq!((published.vehicle[0xc7f0/4]>>16)&255,0);
            assert_eq!(published.vehicle[1]&255,1);
            let mut pending=published.clone();
            byte(&mut pending.vehicle,0xc7f2,1);
            for (i,p) in displaced.iter().enumerate(){pending.vehicle[(0x4880+i*80)/4..(0x4880+i*80)/4+4].copy_from_slice(&p.map(f32::to_bits));}
            // Invalid view range is checked after geometry and wheel updates.
            pending.vehicle[0xcd9c/4]=0;
            let before=pending.clone();
            assert!(geometry.publish_deformation(&pending,DELTA).is_err());
            assert_eq!(contacts(&geometry),pristine);
            assert_eq!(pending.vehicle,before.vehicle);assert_eq!(pending.physical,before.physical);
            pending.vehicle[0xcd9c/4]=0.1f32.to_bits();
            let published=geometry.publish_deformation(&pending,DELTA).unwrap();
            assert_eq!(contacts(&geometry),deformed);
            assert_ne!(&published.vehicle[0x1650/4..0x1690/4],&before.vehicle[0x1650/4..0x1690/4]);
            assert_eq!((published.vehicle[0xc7f0/4]>>16)&255,0);
            assert_eq!(publication.vehicle[0xc7f0/4]>>16&255,1);
            assert_eq!(runtime.ticks,0);
            eprintln!("deformed_source_geometry pristine_contacts={} deformed_contacts={} failure_preserves_contacts=1 source_rebuild_restores_contacts=1 atomic_geometry_wheels_view=1 late_view_failure_preserves_all=1",pristine.len(),deformed.len());
        }).unwrap().join().unwrap();
    }

    #[test]
    #[ignore = "requires purchased GRID sources and private body parameters"]
    fn source_driving_active_grid() {
        // Two complete owned worlds need more than the default test-thread stack.
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let root = Path::new(&root);
                let table =
                    grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
                let data =
                    grid_formats::game_fs::read(std::env::var_os("GRID_BODY_EVENT_PARAMETERS").unwrap()).unwrap();
                let parameters = crate::body_impact_parameters::read(&data).unwrap();
                let mut baseline = Runtime::lacetti(root, "slot_00", 200679).unwrap();
                let mut active = Runtime::lacetti(root, "slot_00", 200679).unwrap();
                let geometry = baseline.prepare_body_geometry(root, &table).unwrap();
                let active_geometry = active.prepare_body_geometry(root, &table).unwrap();
                baseline.body_events = Some(parameters);
                active.body_events = Some(parameters);
                // Explicit authored grid: this does not claim source initialization.
                let owner = &mut active.state.car.owner.vehicle;
                owner[0x4880 / 4..0xc580 / 4].fill(0);
                for (node, displacement) in [(0, 0.125f32), (1, 0.25), (4, 0.5), (5, 1.)] {
                    owner[(0x4880 + node * 80 + 12) / 4] = displacement.to_bits();
                }
                owner[0xc714 / 4..0xc720 / 4].fill(2);
                owner[0xc7c4 / 4..0xc7ec / 4].fill(0);
                byte(owner, 0xc7b1, 1);
                let pool = owner[0x4880 / 4..0xc580 / 4].to_vec();
                let mut contacts = 0;
                for _ in 0..600 {
                    let controls = Controls {
                        throttle: 1.,
                        steering: 0.25,
                        ..Default::default()
                    };
                    baseline
                        .tick_with_body_geometry(controls, &geometry)
                        .unwrap();
                    active
                        .tick_with_body_geometry(controls, &active_geometry)
                        .unwrap();
                    contacts += active.last_body_contacts;
                    assert_eq!(
                        active.state.car.owner.physical,
                        baseline.state.car.owner.physical
                    );
                    assert_eq!(
                        active.state.car.owner.damage_random_state,
                        baseline.state.car.owner.damage_random_state
                    );
                    assert_eq!(active.state.car.frame.body, baseline.state.car.frame.body);
                    assert_eq!(active.state.car.frame.view, baseline.state.car.frame.view);
                    assert_eq!(
                        active.state.car.frame.solver,
                        baseline.state.car.frame.solver
                    );
                    assert_eq!(
                        active.state.world.groups.bodies,
                        baseline.state.world.groups.bodies
                    );
                    assert_eq!(
                        active.state.world.groups.contacts,
                        baseline.state.world.groups.contacts
                    );
                    assert_eq!(active.last_body_contacts, baseline.last_body_contacts);
                    assert_eq!(active.ticks, baseline.ticks);
                    assert_eq!(active.cache.plane, baseline.cache.plane);
                    let mut expected = baseline.state.car.owner.vehicle.clone();
                    expected[0x4880 / 4..0xc580 / 4].copy_from_slice(&pool);
                    expected[0xc714 / 4..0xc720 / 4].fill(2);
                    for (i, value) in [0.125f32, 0.25, 0.5, 1.].into_iter().enumerate() {
                        expected[0xc7b4 / 4 + i] = value.to_bits();
                    }
                    assert_eq!(active.state.car.owner.vehicle, expected);
                }
                assert!(contacts > 0);
                println!(
                    "active_grid_source ticks={} contacts={} four_corner_scores_verified=1",
                    active.ticks, contacts
                );
                // A reached bad rest point rejects the entire runtime step,
                // including controls, RNG, frame buffers and metadata.
                byte(&mut active.state.car.owner.vehicle, 0xc7b1, 1);
                active.state.car.owner.vehicle[(0x4880 + 7 * 80 + 28) / 4] = f32::NAN.to_bits();
                let before = active.state.clone();
                let before_meta = (active.ticks, active.last_body_contacts, active.cache.plane);
                assert_eq!(
                    active
                        .tick_with_body_geometry(Controls::default(), &geometry)
                        .err()
                        .unwrap()
                        .0,
                    "invalid synchronized deformation node"
                );
                assert_eq!(active.state.car.owner.vehicle, before.car.owner.vehicle);
                assert_eq!(active.state.car.owner.physical, before.car.owner.physical);
                assert_eq!(
                    active.state.car.owner.damage_random_state,
                    before.car.owner.damage_random_state
                );
                assert_eq!(active.state.car.frame.body, before.car.frame.body);
                assert_eq!(active.state.car.frame.view, before.car.frame.view);
                assert_eq!(active.state.car.frame.solver, before.car.frame.solver);
                assert_eq!(
                    active.state.world.groups.contacts,
                    before.world.groups.contacts
                );
                assert_eq!(
                    (active.ticks, active.last_body_contacts, active.cache.plane),
                    before_meta
                );
                active.reset();
                baseline.reset();
                assert_eq!(
                    active.state.car.owner.vehicle,
                    baseline.state.car.owner.vehicle
                );
                assert_eq!(
                    active.state.car.owner.physical,
                    baseline.state.car.owner.physical
                );
                assert_eq!(
                    active.state.car.owner.damage_random_state,
                    baseline.state.car.owner.damage_random_state
                );
                assert_eq!(active.ticks, 0);
                assert_eq!(active.last_body_contacts, 0);
                assert!(active.body_events.is_some());
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    #[ignore = "requires purchased GRID sources and private body parameters"]
    fn source_driving_body_events() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        let data = grid_formats::game_fs::read(std::env::var_os("GRID_BODY_EVENT_PARAMETERS").unwrap()).unwrap();
        let parameters = crate::body_impact_parameters::read(&data).unwrap();
        let mut runtime = Runtime::lacetti(root, "slot_00", 200679).unwrap();
        let geometry = runtime.prepare_body_geometry(root, &table).unwrap();
        runtime.body_events = Some(parameters);
        let trace = |r: &Runtime| {
            let mut w = r.state.car.owner.vehicle.to_vec();
            w.extend(r.state.car.owner.physical);
            w.extend(r.state.car.frame.body);
            w.extend(r.state.car.frame.view);
            w.extend(r.state.car.frame.solver);
            for b in &r.state.world.groups.bodies {
                w.extend(b);
            }
            for c in &r.state.world.groups.contacts {
                w.extend(c);
            }
            w.extend(r.state.world.groups.world);
            for row in &r.state.world.manager.rows {
                w.extend(row);
            }
            for pair in &r.state.world.manager.workspace {
                w.extend(pair.iter().flatten().map(|v| v.to_bits()));
            }
            w.extend([
                r.state.car.owner.damage_random_state.unwrap_or(0),
                u32::from(r.state.car.owner.damage_random_state.is_some()),
                u32::from(r.cache.plane),
                r.ticks as u32,
                r.last_body_contacts as u32,
            ]);
            w
        };
        let initial = trace(&runtime);
        let mut expected = Vec::new();
        let mut contacts = 0;
        for _ in 0..600 {
            runtime
                .tick_with_body_geometry(
                    Controls {
                        throttle: 1.,
                        steering: 0.25,
                        ..Default::default()
                    },
                    &geometry,
                )
                .unwrap();
            contacts += runtime.last_body_contacts;
            expected.push(trace(&runtime));
        }
        assert!(contacts > 0);
        assert!(runtime.pose()[13] > -30.);
        println!(
            "body_event_source ticks={} contacts={} rng={:08x} suspension_gain={}",
            runtime.ticks,
            contacts,
            runtime.state.car.owner.damage_random_state.unwrap(),
            f32::from_bits(runtime.state.car.owner.vehicle[0x3d0 / 4])
        );
        runtime.reset();
        assert_eq!(trace(&runtime), initial);
        for frame in expected {
            runtime
                .tick_with_body_geometry(
                    Controls {
                        throttle: 1.,
                        steering: 0.25,
                        ..Default::default()
                    },
                    &geometry,
                )
                .unwrap();
            assert_eq!(trace(&runtime), frame);
        }
        runtime.reset();
        // Settle before an explicit valid-then-invalid geometric sequence.
        // A stationary car need not produce transient wheel records.
        for _ in 0..32 {
            runtime
                .tick_with_body_geometry(Controls::default(), &geometry)
                .unwrap();
        }
        runtime.state.car.owner.vehicle[0x1568 / 4] = 1.25f32.to_bits();
        runtime.state.car.frame.body[0x1568 / 4] = 1.25f32.to_bits();
        let before = trace(&runtime);
        let good_point: [f32; 4] = runtime.pose()[12..16].try_into().unwrap();
        let invalid = |_: &mut [grid_world::contact_groups::Body], _: usize| {
            let mut c = [0; 32];
            c[1] = 1;
            c[0xc / 4] = 0x01000000;
            c[0x1c / 4] = u32::MAX;
            c[0x20 / 4] = u32::MAX;
            c[0x24 / 4] = 1;
            c[0x28 / 4] = 1;
            c[0x2c / 4] = 2;
            c[0x3c / 4] = f32::MAX.to_bits();
            // A homogeneous W other than one is outside the event contract.
            c[0x50 / 4..0x60 / 4].copy_from_slice(&[0, 0, 0, 0.5f32.to_bits()]);
            c[0x60 / 4] = 1f32.to_bits();
            c[0x70 / 4] = 1 << 24;
            let mut good = c;
            good[0x50 / 4..0x60 / 4].copy_from_slice(&good_point.map(f32::to_bits));
            Ok(vec![good, c])
        };
        let error = runtime
            .tick_with_geometry(Controls::default(), invalid)
            .err()
            .unwrap();
        assert_eq!(error.0, "unsupported body impact context");
        assert_eq!(trace(&runtime), before);
        runtime.body_events = None;
        runtime
            .tick_with_geometry(Controls::default(), invalid)
            .unwrap();
        let first = &runtime.state.world.groups.contacts[0];
        println!(
            "late_event_probe first_point={:?} first_shapes={:?} first_impulse={} velocity={:?}",
            &first[0x50 / 4..0x60 / 4],
            &first[0x28 / 4..0x30 / 4],
            f32::from_bits(first[0x3c / 4]),
            runtime.velocity()
        );
        let early = grid_world::body_impact::calculate(
            &runtime.state.car.owner,
            grid_world::body_impact::Event {
                point: std::array::from_fn(|j| f32::from_bits(first[0x50 / 4 + j])),
                normal: std::array::from_fn(|j| f32::from_bits(first[0x60 / 4 + j])),
                impact: f32::from_bits(first[0x3c / 4]),
                parameter: DELTA,
                other_registration: 0,
                other_word: first[0x34 / 4],
            },
            0,
            parameters,
            &[None; 11],
            runtime.state.car.owner.damage_random_state.unwrap(),
        )
        .unwrap();
        assert_ne!(
            early.state.vehicle[0x1568 / 4],
            runtime.state.car.owner.vehicle[0x1568 / 4]
        );
        assert_eq!(early.state.vehicle[0x1568 / 4], 0);

        // 9E6660/9EF360 have no coordinate domain. The same car and impact
        // moved to Le Mans/Haruna distances give the same damage, up to the
        // f32 rounding of `point - translation`.
        let shift = [2928f32, 0., -2416., 0.];
        let point: [f32; 4] = std::array::from_fn(|j| f32::from_bits(first[0x50 / 4 + j]));
        let mut moved = runtime.state.car.owner.clone();
        for (word, offset) in moved.physical[0x200 / 4..0x20c / 4].iter_mut().zip(shift) {
            *word = (f32::from_bits(*word) + offset).to_bits();
        }
        let moved_point: [f32; 4] = std::array::from_fn(|j| point[j] + shift[j]);
        let rng = runtime.state.car.owner.damage_random_state.unwrap();
        let close = |a: &[u32], b: &[u32]| {
            a.len() == b.len()
                && a.iter()
                    .zip(b)
                    .all(|(&x, &y)| x == y || (f32::from_bits(x) - f32::from_bits(y)).abs() <= 1e-3)
        };
        for impact in [0., 1e4, 1e8] {
            let home = grid_world::collision_damage::calculate(
                &runtime.state.car.owner,
                point,
                impact,
                false,
                rng,
            )
            .unwrap();
            let away =
                grid_world::collision_damage::calculate(&moved, moved_point, impact, false, rng)
                    .unwrap();
            println!("far_damage impact={impact} applied={}", home.applied);
            assert_eq!(home.applied, away.applied);
            assert_eq!(home.random_state, away.random_state);
            assert!(close(&home.state.vehicle, &away.state.vehicle));
        }
        let event = |point| grid_world::body_impact::Event {
            point,
            normal: std::array::from_fn(|j| f32::from_bits(first[0x60 / 4 + j])),
            impact: f32::from_bits(first[0x3c / 4]),
            parameter: DELTA,
            other_registration: 0,
            other_word: first[0x34 / 4],
        };
        let away = grid_world::body_impact::calculate(
            &moved,
            event(moved_point),
            0,
            parameters,
            &[None; 11],
            rng,
        )
        .unwrap();
        assert_eq!(away.random_state, early.random_state);
        assert!(close(&away.state.vehicle, &early.state.vehicle));

        // A whole tick with a body event 3.8 km from the car no longer pauses.
        let far = |_: &mut [grid_world::contact_groups::Body], _: usize| {
            let mut c = invalid(&mut [], 0)?;
            c[1][0x50 / 4..0x60 / 4].copy_from_slice(&[2928f32, 0., -2416., 1.].map(f32::to_bits));
            Ok(c)
        };
        runtime.body_events = Some(parameters);
        runtime
            .tick_with_geometry(Controls::default(), far)
            .unwrap();
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
    fn a_car_at_rest_sinks_half_a_substep_and_stays() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        for id in ["lac", "911", "dbr"] {
            let route = crate::route::Route::new(crate::route::DONINGTON).unwrap();
            let mut car = Runtime::load(root, &route, &Car::new(id).unwrap(), "slot_00", 200679).unwrap();
            let geometry = car.prepare_body_geometry(root, &table).unwrap();
            let mut settled = [0.; 16];
            for tick in 1..=3000 {
                car.tick_with_body_geometry(Controls::default(), &geometry).unwrap();
                if tick == 1200 {
                    settled = car.pose();
                }
            }
            let moved: [f32; 3] = std::array::from_fn(|k| car.pose()[12 + k] - settled[12 + k]);
            assert!(moved.iter().all(|m| m.abs() < 1e-4), "{id} {moved:?}");
            // Cars that stand still in recordings of the original keep a speed
            // of -0.0051 m/s: gravity over half a suspension substep, 1/960 s
            // there. The pose the suspension commits holds them up; a world step
            // that moved them with that speed would bring it to zero.
            let substeps = (DELTA * 1000.).trunc();
            let wanted = -9.81 * DELTA / substeps / 2.;
            let speed = car.velocity()[1];
            assert!((speed / wanted - 1.).abs() < 0.03, "{id} {speed} {wanted}");
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
    fn source_driving_cqtc_boundary() {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        let mut enabled = Runtime::lacetti(root, "slot_00", 200679).unwrap();
        let geometry = enabled.prepare_body_geometry(root, &table).unwrap();
        assert!(enabled.track.has_boundary());
        assert_eq!(enabled.track.shape_count(), 247);
        assert_eq!(enabled.state.shapes.len(), 248);
        assert_eq!(enabled.track.shape_name(246), Some("boundarylines.cqtc"));
        assert_eq!(enabled.track.shape_name(247), Some("objects.ens"));
        assert!(enabled.track.has_props());
        assert!(enabled.prepare_body_geometry(root, &table).is_err());
        enabled.reset();
        assert_eq!(enabled.state.shapes.len(), 248);
        assert_eq!(enabled.state.world.groups.contacts.len(), 64);
        let mut legacy = Runtime::lacetti(root, "slot_00", 200679).unwrap();
        // The wheel model comes with the body geometry; both cars stand on it.
        legacy.wheel_nodes.clone_from(&enabled.wheel_nodes);
        for _ in 0..240 {
            let controls = Controls {
                throttle: 1.,
                ..Default::default()
            };
            legacy.tick(controls).unwrap();
            enabled
                .tick_with_body_geometry(controls, &geometry)
                .unwrap();
            assert_eq!(
                enabled.state.car.owner.physical,
                legacy.state.car.owner.physical
            );
            assert_eq!(enabled.last_body_contacts, 0);
        }
        enabled.reset();
        legacy.reset();
        legacy.reserve_geometry_pool(20).unwrap();
        let bytes = read(
            root,
            "tracks/europe/donington/route_0/boundarylines.cqtc",
            2 * 1024 * 1024,
        )
        .unwrap();
        let boundary = grid_formats::cqtc::read(&bytes).unwrap();
        let points = boundary.triangles[0]
            .indices
            .map(|i| boundary.positions[i as usize]);
        let center: [f32; 3] =
            std::array::from_fn(|j| ((points[0][j] + points[1][j]) + points[2][j]) / 3.);
        for runtime in [&mut enabled, &mut legacy] {
            let mut pose = runtime.pose();
            for j in 0..3 {
                pose[12 + j] += center[j] - f32::from_bits(runtime.state.car.owner.physical[0x1c0 / 4 + j]);
            }
            runtime.set_pose_at_rest(pose);
        }
        let hits = geometry
            .contacts(
                &enabled.track,
                &enabled.surfaces,
                &[enabled.state.car.owner.physical],
                20,
            )
            .unwrap();
        assert!(!hits.is_empty());
        assert!(hits.iter().any(|c| c[0x2c / 4] == 247));
        let one = geometry
            .contacts(
                &enabled.track,
                &enabled.surfaces,
                &[enabled.state.car.owner.physical],
                1,
            )
            .unwrap();
        assert_eq!(one, hits[..1]);
        let mut generated = 0;
        let mut responses = 0;
        for tick in 0..20 {
            legacy
                .tick_with_geometry(Controls::default(), |_, _| Ok(Vec::new()))
                .unwrap();
            enabled
                .tick_with_body_geometry(Controls::default(), &geometry)
                .unwrap_or_else(|e| panic!("source boundary tick {tick}: {e:?}"));
            generated += enabled.last_body_contacts;
            responses +=
                usize::from(enabled.state.car.owner.physical != legacy.state.car.owner.physical);
            assert!(enabled.velocity().iter().all(|v| v.is_finite()));
        }
        assert!(generated > 0 && responses > 0);
        eprintln!(
            "source_boundary ticks=20 contacts={generated} responses={responses} velocity={:?}",
            enabled.velocity()
        );
        enabled.reset();
        legacy.reset();
        let mut first_difference = None;
        let mut body_hits = 0;
        for tick in 0..600 {
            let controls = Controls {
                throttle: 1.,
                steering: 0.25,
                ..Default::default()
            };
            legacy.tick_with_body_geometry(controls, &geometry).unwrap();
            enabled
                .tick_with_body_geometry(controls, &geometry)
                .unwrap();
            body_hits += enabled.last_body_contacts;
            if first_difference.is_none()
                && enabled.state.car.owner.physical != legacy.state.car.owner.physical
            {
                assert!(enabled.last_body_contacts > 0);
                // Boundary sheet (247) or a visible route barrier/prop (248).
                assert!(
                    enabled
                        .state
                        .world
                        .groups
                        .contacts
                        .iter()
                        .any(|c| matches!(c[0x2c / 4], 247 | 248))
                );
                first_difference = Some(tick + 1);
            }
        }
        assert!(first_difference.is_some() && body_hits > 0);
        assert!(enabled.pose()[13] > -30. && legacy.pose()[13] < -100.);
        assert!(enabled.velocity().iter().all(|v| v.is_finite()));
        eprintln!(
            "source_boundary_turn ticks=600 first_difference={first_difference:?} body_contacts={body_hits} boundary_y={} packed_only_y={}",
            enabled.pose()[13],
            legacy.pose()[13]
        );
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
    fn dynamic_props_leave_an_untouched_drive_identical() {
        let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
        let root = Path::new(&root);
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        let mut plain = Runtime::lacetti(root, "slot_00", 200679).unwrap();
        let plain_geometry = plain.prepare_body_geometry(root, &table).unwrap();
        let mut armed = Runtime::lacetti(root, "slot_00", 200679).unwrap();
        let armed_geometry = armed.prepare_body_geometry(root, &table).unwrap();
        armed.enable_dynamic_props(root).unwrap();
        assert!(armed.enable_dynamic_props(root).is_err());
        let controls = Controls {
            throttle: 1.,
            ..Default::default()
        };
        for _ in 0..240 {
            plain
                .tick_with_body_geometry(controls, &plain_geometry)
                .unwrap();
            armed
                .tick_with_body_geometry(controls, &armed_geometry)
                .unwrap();
        }
        assert_eq!(
            armed.state.world.groups.bodies,
            plain.state.world.groups.bodies
        );
        assert_eq!(armed.state.car.owner.vehicle, plain.state.car.owner.vehicle);
        let props = armed.dynamic_props().unwrap();
        assert!(props.events.is_empty() && props.pieces.is_empty());
        armed.reset();
        assert_eq!(armed.state.world.groups.bodies.len(), 1);
    }

    /// The wedged car of soak seed 7300 (row 657), at the pose where the road
    /// contact turned downward and pushed it 1.4 m under: at that pose, moved
    /// by millimetres, no road contact pushes the car down or lies deep.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and GRID_CONTACT_DIRECTIONS"]
    fn a_shallow_road_contact_at_le_mans_pushes_up() {
        let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
        let root = Path::new(&root);
        let route = Route::new("tracks/europe/le_mans/route_0").unwrap();
        let runtime = Runtime::load(root, &route, &Car::new("stk").unwrap(), "slot_00", 200679).unwrap();
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        let ned = read(root, "cars/stk/stk.ned", 16 * 1024 * 1024).unwrap();
        let offset = std::array::from_fn(|j| f32::from_bits(runtime.state.car.owner.vehicle[0x1630 / 4 + j]));
        let geometry = crate::body_geometry::BodyGeometry::read(&ned, offset, &table).unwrap();
        let pose = [
            [0.9586434, -0.0036319606, 0.2845376, 0.],
            [0.016476566, 0.9989435, -0.042765155, 0.],
            [-0.28410387, 0.04568503, 0.95769423, 0.],
            [-371.2325, 29.676273, -2048.6357, 1.],
        ];
        let (mut touches, mut wrong) = (0, Vec::new());
        for up in 0..240 {
            for along in 0..20 {
                let mut m = pose;
                m[3][1] += up as f32 * 5e-4;
                m[3][2] += along as f32 * 5e-3;
                let hits = (runtime.track)
                    .body_contacts(geometry.mesh(), m, geometry.query(), 16, 256, |code| runtime.surfaces.sheet(code))
                    .unwrap();
                for c in hits.iter().filter(|h| h.prop.is_none()).map(|h| &h.contact) {
                    touches += 1;
                    if c.normal[1] < 0.95 || c.penetration > 0.2 {
                        wrong.push((up, along, c.penetration, c.normal));
                    }
                }
            }
        }
        assert!(touches > 500, "{touches} contacts");
        assert!(wrong.is_empty(), "{} of {touches} contacts, first {:?}", wrong.len(), wrong[0]);
    }

    /// Row 83: the car body takes the continuous stage (B15B70 sweeps every
    /// body with +0x416): a step that would carry the hull 1.5 m through the
    /// road is moved back to the time of impact, a slow step is not swept.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
    fn car_body_is_swept_against_the_road() {
        let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
        let root = Path::new(&root);
        let runtime = Runtime::lacetti(root, "slot_00", 200679).unwrap();
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        let ned = read(root, "cars/lac/lac.ned", 16 * 1024 * 1024).unwrap();
        let offset = std::array::from_fn(|j| {
            f32::from_bits(runtime.state.car.owner.vehicle[0x1630 / 4 + j])
        });
        let geometry = crate::body_geometry::BodyGeometry::read(&ned, offset, &table).unwrap();
        let body = runtime.state.car.owner.physical;
        let y = |b: &grid_world::contact_groups::Body| f32::from_bits(b[0x1c4 / 4]);
        // A slow step is not swept.
        let mut slow = body;
        slow.copy_within(0x1c0 / 4..0x1d0 / 4, 0x2a0 / 4);
        let sweep = |b: &grid_world::contact_groups::Body| {
            geometry.continuous_sweep(&runtime.track, &runtime.surfaces, b, 1000).unwrap()
        };
        assert!(sweep(&slow).is_none());
        // The step started where the car stands and ends 1.5 m lower.
        let mut fast = slow;
        fast[0x1c4 / 4] = (y(&body) - 1.5).to_bits();
        let swept = sweep(&fast).expect("a 1.5 m step is fast for the hull");
        assert!(!swept.hits.is_empty());
        assert!(crate::body_geometry::BodyGeometry::continuous_apply(&swept, &mut fast).unwrap());
        assert!(y(&fast) > y(&body) - 1.5 + 1.0, "{} from {}", y(&fast), y(&body));
        assert!(y(&fast) <= y(&body) + 1e-3);
        // Shared stage: the same through `continuous_cars`.
        let mut bodies = vec![slow];
        bodies[0][0x1c4 / 4] = (y(&body) - 1.5).to_bits();
        let mut responses = grid_world::continuous::Responses::default();
        let taken = crate::body_geometry::continuous_cars(
            &runtime.track,
            &runtime.surfaces,
            &[(0, &geometry, &[])],
            &bodies,
            true,
            &mut responses,
        )
        .unwrap();
        assert_eq!(taken, swept.hits.len());
        assert_eq!(responses.apply(&mut bodies).unwrap(), 1);
        assert_eq!(bodies[0], fast);
    }

    /// The player's car with its nine slabs and the same car with one hull,
    /// a body at rest and the shared surfaces.
    fn swept_shapes() -> (Runtime, [crate::body_geometry::BodyGeometry; 2]) {
        let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
        let root = Path::new(&root);
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        let mut runtime = Runtime::lacetti(root, "slot_00", 200679).unwrap();
        let slabs = runtime.prepare_body_geometry(root, &table).unwrap();
        let mut hull = slabs.clone();
        hull.set_round(false);
        assert_eq!([slabs.parts().len(), hull.parts().len()], [9, 1]);
        (runtime, [slabs, hull])
    }

    /// The body after one step of `motion` from where it stands.
    fn stepped(
        body: &grid_world::contact_groups::Body,
        motion: [f32; 3],
    ) -> grid_world::contact_groups::Body {
        let mut b = *body;
        b.copy_within(0x1c0 / 4..0x1d0 / 4, 0x2a0 / 4);
        for (j, m) in motion.iter().enumerate() {
            b[0x1c0 / 4 + j] = (f32::from_bits(b[0x1c0 / 4 + j]) + m).to_bits();
        }
        b
    }

    /// The case of row 83 (Yokohama Docks, the end plate of a trailer): one
    /// step at 27 m/s would carry the nose through a plate 0.18 m thick. The
    /// sweep stops the car inside the plate, and the plate then pushes it back
    /// and not down. The one hull is thicker and swept from a longer step on.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
    fn a_thin_plate_stops_a_fast_car_with_either_shape() {
        let (runtime, shapes) = swept_shapes();
        let body = runtime.state.car.owner.physical;
        let axis = |r: usize| -> [f32; 3] {
            std::array::from_fn(|j| f32::from_bits(body[(0x190 + r * 16) / 4 + j]))
        };
        let ahead = axis(2);
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let nose = |b: &grid_world::contact_groups::Body| {
            let points = shapes[1].hull_world_points(b).unwrap();
            points.into_iter().map(|p| dot(p, ahead)).fold(f32::MIN, f32::max)
        };
        const HALF: [f32; 3] = [1.36, 0.345, 0.089];
        // The plate's near face stands 0.1 m ahead of the nose, its middle at
        // the height of the body's centre.
        let centre: [f32; 3] = std::array::from_fn(|j| f32::from_bits(body[0x1c0 / 4 + j]));
        let face = nose(&body) + 0.1;
        let far = face + HALF[2] - dot(centre, ahead);
        let row = |v: [f32; 3], w: f32| [v[0], v[1], v[2], w];
        let plate = crate::entity_geometry::PropBox::fixed(
            [
                row(axis(0), 0.),
                row(axis(1), 0.),
                row(ahead, 0.),
                row(std::array::from_fn(|j| centre[j] + ahead[j] * far), 1.),
            ],
            HALF,
        );
        let mut track = crate::track::Track::empty();
        track.attach_props(crate::entity_geometry::Props::new(vec![plate]));
        for (shape, speed) in shapes.iter().zip([27., 34.]) {
            let n = shape.parts().len();
            let mut b = stepped(&body, ahead.map(|x| x * speed * 0.016));
            assert!(nose(&b) > face + 2. * HALF[2] + 0.1, "the step ends behind the plate");
            let swept = shape
                .continuous_sweep(&track, &runtime.surfaces, &b, 1000)
                .unwrap()
                .unwrap_or_else(|| panic!("{n} shapes: {speed} m/s is fast"));
            assert!(crate::body_geometry::BodyGeometry::continuous_apply(&swept, &mut b).unwrap());
            let depth = nose(&b) - face;
            assert!((-0.01..HALF[2] * 2.).contains(&depth), "{n} shapes: {depth} m into the plate");
            let mut touches = 0;
            for part in shape.parts() {
                let pose = part.pose(&b).unwrap();
                let found = track
                    .body_contacts(part.mesh(), pose, part.query(), 20, 1000, |_| Ok(false))
                    .unwrap();
                for hit in found {
                    let normal = hit.contact.normal;
                    let back = dot([normal[0], normal[1], normal[2]], ahead);
                    assert!(back.abs() > 0.9, "{n} shapes: normal {normal:?}");
                    touches += 1;
                }
            }
            eprintln!("{n} shapes: {depth:.3} m into the plate, {touches} contacts");
            assert!(touches > 0, "{n} shapes: the plate holds the car");
        }
    }

    /// A landing: the step ends with the hull 1 cm in the ground. The one
    /// hull is swept back out of it; the slabs, whose cores lie 0.1 m inside
    /// the same surface, do not reach the ground, so the ordinary contacts
    /// take the hit [V: the original's eight lifts in 100 s of driving agree
    /// with the slabs, not with the hull].
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
    fn a_landing_lifts_the_one_hull_but_not_the_slabs() {
        let (runtime, shapes) = swept_shapes();
        let body = stepped(&runtime.state.car.owner.physical, [0., 3., 0.]);
        let after = stepped(&body, [0.8, -0.1, 0.]);
        let low = |b: &grid_world::contact_groups::Body| {
            let points = shapes[1].hull_world_points(b).unwrap();
            points.into_iter().map(|p| p[1]).fold(f32::MAX, f32::min)
        };
        let ground = low(&after) + 0.01;
        let at = |j: usize| f32::from_bits(after[0x1c0 / 4 + j]);
        let floor = crate::entity_geometry::PropBox::fixed(
            [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [at(0), ground - 0.5, at(2), 1.]],
            [20., 0.5, 20.],
        );
        let mut track = crate::track::Track::empty();
        track.attach_props(crate::entity_geometry::Props::new(vec![floor]));
        let moved = shapes.each_ref().map(|shape| {
            let mut b = after;
            let swept = shape
                .continuous_sweep(&track, &runtime.surfaces, &b, 1000)
                .unwrap()
                .expect("50 m/s is fast");
            crate::body_geometry::BodyGeometry::continuous_apply(&swept, &mut b).unwrap();
            low(&b) - low(&after)
        });
        assert_eq!(moved[0], 0.);
        assert!(moved[1] > 0.005, "{} m", moved[1]);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
    fn source_driving_donington_body_geometry() {
        let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
        let root = Path::new(&root);
        let mut enabled = Runtime::lacetti(root, "slot_00", 200679).unwrap();
        let mut legacy = Runtime::lacetti(root, "slot_00", 200679).unwrap();
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        let ned = read(root, "cars/lac/lac.ned", 16 * 1024 * 1024).unwrap();
        let offset = std::array::from_fn(|j| {
            f32::from_bits(enabled.state.car.owner.vehicle[0x1630 / 4 + j])
        });
        let geometry = crate::body_geometry::BodyGeometry::read(&ned, offset, &table).unwrap();
        assert_eq!(enabled.track.shape_count(), 245);
        let body = enabled.state.car.owner.physical;
        let mut lowered = body;
        lowered[0x1c4 / 4] = (f32::from_bits(lowered[0x1c4 / 4]) - 0.5).to_bits();
        let full = geometry
            .contacts(&enabled.track, &enabled.surfaces, &[lowered], 64)
            .unwrap();
        assert!(!full.is_empty());
        assert!(full.len() <= 64);
        assert!(full.iter().all(|c| c[0x2c / 4] >= 2 && c[0x2c / 4] <= 246));
        let one = geometry
            .contacts(&enabled.track, &enabled.surfaces, &[lowered], 1)
            .unwrap();
        // The first contact is the same except its depth: a later clipped
        // point within 0.01 m of it raises its penetration (AE2FA0 merge), so
        // with room for 64 the first contact may come out a few ulps deeper.
        // With the 0.02 shape margins (row 13) this happens here.
        let mut masked = [one[0], full[0]];
        for c in &mut masked {
            c[0x38 / 4] = 0;
        }
        assert_eq!(one.len(), 1);
        assert_eq!(masked[0], masked[1]);
        assert!(f32::from_bits(full[0][0x38 / 4]) >= f32::from_bits(one[0][0x38 / 4]));
        assert!(
            geometry
                .contacts(&enabled.track, &enabled.surfaces, &[lowered], 0)
                .unwrap()
                .is_empty()
        );
        // The share is a world-pool bound now (sixteen per shape pair inside).
        assert!(
            geometry
                .contacts(
                    &enabled.track,
                    &enabled.surfaces,
                    &[lowered],
                    grid_world::MAX_WORLD_CONTACTS + 1
                )
                .is_err()
        );
        assert!(
            geometry
                .contacts(&enabled.track, &enabled.surfaces, &[], 20)
                .is_err()
        );
        eprintln!(
            "donington_lowered_body contacts={} shapes={:?} depths={:?}",
            full.len(),
            full.iter().map(|c| c[0x2c / 4]).collect::<Vec<_>>(),
            full.iter()
                .map(|c| f32::from_bits(c[0x38 / 4]))
                .collect::<Vec<_>>()
        );
        enabled.reserve_geometry_pool(20).unwrap();
        for tick in 0..240 {
            let controls = Controls {
                throttle: 1.,
                ..Default::default()
            };
            legacy.tick(controls).unwrap();
            enabled
                .tick_with_body_geometry(controls, &geometry)
                .unwrap_or_else(|e| panic!("Donington tick {tick}: {e:?}"));
        }
        assert_eq!(enabled.ticks, 240);
        assert!(enabled.velocity().iter().all(|v| v.is_finite()));
        assert!((enabled.pose()[12] - f32::from_bits(body[0x1c0 / 4])).abs() > 1.);
        eprintln!(
            "donington_body_drive ticks={} velocity={:?} unchanged_wheel_path={}",
            enabled.ticks,
            enabled.velocity(),
            enabled.state.car.owner.physical == legacy.state.car.owner.physical
        );
        enabled.reset();
        legacy.reset();
        for r in [&mut enabled, &mut legacy] {
            let mut pose = r.pose();
            pose[13] -= 0.12;
            r.set_pose_at_rest(pose);
        }
        let mut generated = 0;
        let mut responses = 0;
        for tick in 0..20 {
            legacy.tick(Controls::default()).unwrap();
            enabled
                .tick_with_geometry(Controls::default(), |bodies, remaining| {
                    let contacts =
                        geometry.contacts(&legacy.track, &legacy.surfaces, bodies, remaining)?;
                    generated += contacts.len();
                    Ok(contacts)
                })
                .unwrap_or_else(|e| panic!("shallow road tick {tick}: {e:?}"));
            responses +=
                usize::from(enabled.state.car.owner.physical != legacy.state.car.owner.physical);
        }
        assert!(generated > 0);
        assert!(responses > 0);
        eprintln!(
            "donington_shallow_road ticks=20 contacts={generated} responses={responses} velocity={:?}",
            enabled.velocity()
        );
    }

    /// The pool keeps the contacts of a crash for the next tick. More than 64
    /// of them stopped a car that drives alone.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
    fn a_lone_car_drives_on_after_a_crash_with_many_contacts() {
        let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
        let root = Path::new(&root);
        let mut car = Runtime::lacetti(root, "slot_00", 200679).unwrap();
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        let ned = read(root, "cars/lac/lac.ned", 16 * 1024 * 1024).unwrap();
        let offset = std::array::from_fn(|j| f32::from_bits(car.state.car.owner.vehicle[0x1630 / 4 + j]));
        let geometry = crate::body_geometry::BodyGeometry::read(&ned, offset, &table).unwrap();
        let mut lowered = car.state.car.owner.physical;
        lowered[0x1c4 / 4] = (f32::from_bits(lowered[0x1c4 / 4]) - 0.5).to_bits();
        let one = geometry.contacts(&car.track, &car.surfaces, &[lowered], 1).unwrap()[0];
        car.reserve_geometry_pool(20).unwrap();
        for count in [70, 0, 0] {
            car.tick_with_geometry(Controls::default(), |_, _| Ok(vec![one; count]))
                .unwrap_or_else(|e| panic!("{count} contacts: {e:?}"));
        }
        assert!(car.velocity().iter().all(|v| v.is_finite()));
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
    fn source_driving_geometry_provider() {
        use grid_world::{
            collision_mesh, contact_groups, convex_distance, packed_contacts, packed_query,
        };
        let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
        let root = Path::new(&root);
        let mut legacy = Runtime::lacetti(root, "slot_00", 200679).unwrap();
        let mut enabled = Runtime::lacetti(root, "slot_00", 200679).unwrap();
        assert!(enabled.reserve_geometry_pool(65).is_err());
        enabled.reserve_geometry_pool(20).unwrap();
        let controls = Controls {
            throttle: 1.,
            steering: 0.03,
            ..Default::default()
        };
        let mut calls = 0;
        for _ in 0..240 {
            legacy.tick(controls).unwrap();
            enabled
                .tick_with_geometry(controls, |bodies, remaining| {
                    calls += 1;
                    assert_eq!(bodies.len(), 1);
                    // The arena less the four wheel slots at most (row 15).
                    let arena = grid_world::MAX_WORLD_CONTACTS;
                    assert!((arena - 4..=arena).contains(&remaining));
                    Ok(Vec::new())
                })
                .unwrap();
            assert_eq!(
                legacy.state.car.owner.vehicle,
                enabled.state.car.owner.vehicle
            );
            assert_eq!(
                legacy.state.car.owner.physical,
                enabled.state.car.owner.physical
            );
            assert_eq!(
                legacy.state.world.groups.world,
                enabled.state.world.groups.world
            );
            assert_eq!(
                legacy.state.world.manager.workspace,
                enabled.state.world.manager.workspace
            );
        }
        assert_eq!(calls, 240);
        assert_eq!(enabled.state.world.groups.contacts.len(), 20);
        assert!(enabled.reserve_geometry_pool(20).is_err());
        let before = enabled.state.clone();
        let cache = enabled.cache.plane;
        assert!(
            enabled
                .tick_with_geometry(controls, |_, _| Err(Error("geometry failure")))
                .is_err()
        );
        assert_eq!(enabled.ticks, 240);
        assert_eq!(enabled.cache.plane, cache);
        assert_eq!(enabled.state.car.owner.vehicle, before.car.owner.vehicle);
        assert_eq!(enabled.state.car.owner.physical, before.car.owner.physical);
        assert_eq!(
            enabled.state.world.groups.contacts,
            before.world.groups.contacts
        );
        assert_eq!(enabled.state.world.groups.world, before.world.groups.world);
        assert_eq!(enabled.state.world.manager.rows, before.world.manager.rows);
        assert_eq!(
            enabled.state.world.manager.workspace,
            before.world.manager.workspace
        );
        enabled.reset();
        assert_eq!(enabled.ticks, 0);
        assert_eq!(enabled.state.world.groups.contacts.len(), 20);

        let ned_bytes = read(root, "cars/lac/lac.ned", 16 * 1024 * 1024).unwrap();
        let ned = binxml::read(&ned_bytes).unwrap();
        let raw = car_collision::read(&ned).unwrap();
        let points: Vec<_> = raw.points.iter().map(|p| [p[0], p[1], p[2], 1.]).collect();
        let offset: [f32; 4] = std::array::from_fn(|j| {
            f32::from_bits(enabled.state.car.owner.vehicle[0x1630 / 4 + j])
        });
        let mesh = collision_mesh::build_from_source(
            &points,
            &raw.triangles,
            offset,
            [raw.bounds.min[1], raw.bounds.max[1]],
            0,
        )
        .unwrap();
        let span = mesh.bytes().len() as u32;
        let shape = mesh
            .initialize_shape(
                collision_mesh::ShapeSettings {
                    span,
                    scalar220: 0.,
                    layer: 0,
                    flag_c0: false,
                },
                0,
            )
            .unwrap();
        let height = offset[1] + (raw.bounds.max[1] + raw.bounds.min[1]) * 0.5;
        let local = [
            [1., 0., 0., 0.],
            [0., 1., 0., 0.],
            [0., 0., 1., 0.],
            [0., height, 0., 1.],
        ];
        let table = grid_formats::game_fs::read(
            std::env::var_os("GRID_CONTACT_DIRECTIONS").expect("private directions required"),
        )
        .unwrap();
        assert_eq!(table.len(), 712);
        assert_eq!(&table[..8], b"CD01\x2c\0\0\0");
        let directions = std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                f32::from_le_bytes(
                    table[8 + i * 16 + j * 4..12 + i * 16 + j * 4]
                        .try_into()
                        .unwrap(),
                )
            })
        });
        let publish = |body: &contact_groups::Body| {
            let matrix = |o: usize| {
                std::array::from_fn(|i| {
                    std::array::from_fn(|j| f32::from_bits(body[o / 4 + i * 4 + j]))
                })
            };
            grid_world::physical_pose::calculate(&grid_world::physical_pose::Input {
                basis: matrix(0x190),
                offset: std::array::from_fn(|j| f32::from_bits(body[0x230 / 4 + j])),
                local_matrices: [matrix(0x90), matrix(0x150)],
                shapes: vec![Some(local)],
                group_head: false,
                linear: [0.; 4],
                angular: [0.; 4],
            })
        };
        let center = enabled.pose();
        let bounds = shape
            .mesh()
            .world_bounds(
                publish(&enabled.state.car.owner.physical).unwrap().shapes[0],
                0.,
            )
            .unwrap();
        // Bitwise trajectory projection: complete car/physical/frame buffers,
        // contact pools, solver rows/workspace, both RNGs and runtime metadata.
        let trace = |runtime: &Runtime| {
            let mut words = runtime.state.car.owner.vehicle.to_vec();
            words.extend(runtime.state.car.owner.physical);
            words.extend(runtime.state.car.frame.body);
            words.extend(runtime.state.car.frame.view);
            words.extend(runtime.state.car.frame.solver);
            for body in &runtime.state.world.groups.bodies {
                words.extend(body);
            }
            for contact in &runtime.state.world.groups.contacts {
                words.extend(contact);
            }
            words.extend(runtime.state.world.groups.world);
            for row in &runtime.state.world.manager.rows {
                words.extend(row);
            }
            for pair in &runtime.state.world.manager.workspace {
                words.extend(pair.iter().flatten().map(|v| v.to_bits()));
            }
            words.push(u32::from(
                runtime.state.car.owner.damage_random_state.is_some(),
            ));
            words.push(runtime.state.car.owner.damage_random_state.unwrap_or(0));
            words.push(u32::from(runtime.cache.plane));
            words.push(runtime.ticks as u32);
            words.push(runtime.last_body_contacts as u32);
            words
        };
        // Authored walls, not recovered Donington barrier placements. The
        // center-plane case previously reached the collision-damage guard.
        for (label, x) in [("shallow", bounds[1][0] - 0.01), ("deep", center[12])] {
            enabled.reset();
            let damage_rng_before = enabled.state.car.owner.damage_random_state;
            let z = center[14];
            let y = center[13];
            let vertices = [
                [x, y - 10., z - 10.],
                [x, y + 10., z - 10.],
                [x, y, z + 10.],
            ];
            let leaves = std::collections::BTreeMap::from([(0, vec![0])]);
            let track = packed_query::Mesh {
                bounds: [x - 20., y - 20., z - 20., x + 20., y + 20., z + 20.],
                vertices: &vertices,
                triangles: &[[0, 1, 2]],
                nodes: &[0x8000],
                leaves: &leaves,
            };
            let mut baseline = Vec::new();
            let mut damaged = false;
            for pass in 0..if label == "deep" { 3 } else { 1 } {
                enabled.reset();
                let legacy_guard = pass == 2;
                if legacy_guard {
                    enabled.state.car.owner.damage_random_state = None;
                }
                let mut total = 0;
                let mut trajectory = Vec::new();
                let mut rejected = false;
                let mut responses = 0;
                legacy.reset();
                for tick in 0..20 {
                    legacy.tick(Controls::default()).unwrap();
                    let before_tick = trace(&enabled);
                    let result =
                        enabled.tick_with_geometry(Controls::default(), |bodies, remaining| {
                            let published = publish(&bodies[0])?;
                            let generated = packed_contacts::calculate(
                                shape.mesh(),
                                published.shapes[0],
                                &track,
                                &[0],
                                &packed_contacts::Settings {
                                    query: convex_distance::ContactSettings {
                                        margin: 0.,
                                        directions,
                                    },
                                    shape_margin: 0.,
                                    contact_capacity: remaining.min(grid_world::MAX_CONTACTS_PER_COLLISION),
                                    cache_enabled: true,
                                    candidate_capacity: 4096,
                                    sheet_mask: 0,
                                    correction_bounds: [f32::MAX; 4],
                                },
                            )?;
                            eprintln!(
                                "geometry_probe tick={tick} contacts={} depths={:?}",
                                generated.contacts.len(),
                                generated
                                    .contacts
                                    .iter()
                                    .map(|c| c.penetration)
                                    .collect::<Vec<_>>()
                            );
                            total += generated.contacts.len();
                            Ok(generated
                                .contacts
                                .into_iter()
                                .map(|contact| {
                                    let mut c: contact_groups::Contact = [0; 32];
                                    c[1] = 1;
                                    c[0xc / 4] = 0x01000000;
                                    c[0x1c / 4] = u32::MAX;
                                    c[0x20 / 4] = u32::MAX;
                                    c[0x24 / 4] = 1;
                                    c[0x28 / 4] = 1;
                                    c[0x2c / 4] = 2;
                                    c[0x38 / 4] = contact.penetration.to_bits();
                                    c[0x3c / 4] = f32::MAX.to_bits();
                                    c[0x50 / 4..0x60 / 4]
                                        .copy_from_slice(&contact.point.map(f32::to_bits));
                                    c[0x60 / 4..0x70 / 4]
                                        .copy_from_slice(&contact.normal.map(f32::to_bits));
                                    c[0x70 / 4] = (u32::from(contact.flipped) << 8) | (1 << 24);
                                    c
                                })
                                .collect())
                        });
                    if let Err(error) = result {
                        assert!(legacy_guard, "wall tick {tick}: {error:?}");
                        assert_eq!(error.0, "unsupported handling collision damage");
                        assert_eq!(trace(&enabled), before_tick);
                        eprintln!(
                            "heavy_wall_legacy_guard attempted_tick={} unchanged=true",
                            tick + 1
                        );
                        rejected = true;
                        break;
                    }
                    assert!(!legacy_guard || enabled.state.car.owner.damage_random_state.is_none());
                    trajectory.push(trace(&enabled));
                    responses += usize::from(
                        enabled.state.car.owner.physical != legacy.state.car.owner.physical,
                    );
                }
                if legacy_guard {
                    // The guard is reached exactly when the enabled run damages.
                    assert_eq!(
                        rejected, damaged,
                        "paired None control must reach the old damage guard"
                    );
                    continue;
                }
                assert!(!rejected);
                if pass == 0 {
                    baseline = trajectory;
                } else {
                    assert_eq!(trajectory, baseline);
                    eprintln!("heavy_wall_reset_replay ticks=20 bitwise_equal=true");
                }
                assert!(total > 0);
                assert!(responses > 0);
                assert_eq!(enabled.ticks, 20);
                assert!(enabled.velocity().iter().all(|x| x.is_finite()));
                eprintln!(
                    "fresh_source_mesh_wall label={label} ticks=20 contacts={total} response_ticks={responses} damage_rng_changed={} velocity={:?}",
                    enabled.state.car.owner.damage_random_state != damage_rng_before,
                    enabled.velocity()
                );
                damaged |= enabled.state.car.owner.damage_random_state != damage_rng_before;
                // F447: the deep wall used to change the damage RNG within 20
                // ticks; with the original's damper speed threshold (0.14, live
                // dumps) it no longer does. That expectation was authored, not
                // measured against the original, so it is logged above only.
            }
        }
    }

    // Deliberately opt-in: purchased resources never become test fixtures.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to the purchased installation"]
    fn source_driving_reset_controls_and_rollback() {
        let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
        let mut runtime = Runtime::lacetti(Path::new(&root), "slot_00", 200679).unwrap();
        let initial_damage_rng = runtime.state.car.owner.damage_random_state;
        let expected_seed = (0..24).fold(200679_u32, |seed, _| {
            seed.wrapping_mul(0x41c64e6d).wrapping_add(0x40584c0f)
        });
        assert_eq!(initial_damage_rng, Some(expected_seed));
        let initial = runtime.state.car.owner.vehicle.clone();
        let controls = Controls {
            throttle: 1.,
            steering: 0.03,
            ..Default::default()
        };
        for _ in 0..240 {
            runtime.tick(controls).unwrap();
        }
        let car = runtime.state.car.owner.vehicle.clone();
        let physical = runtime.state.car.owner.physical;
        let cache = runtime.cache.plane;
        let damage_random_state = runtime.state.car.owner.damage_random_state;
        assert!(damage_random_state.is_some());
        assert_ne!(car, initial);
        assert!(
            runtime
                .tick(Controls {
                    throttle: f32::NAN,
                    ..controls
                })
                .is_err()
        );
        assert_eq!(runtime.ticks, 240);
        assert_eq!(runtime.cache.plane, cache);
        assert_eq!(runtime.state.car.owner.vehicle, car);
        assert_eq!(runtime.state.car.owner.physical, physical);
        assert_eq!(
            runtime.state.car.owner.damage_random_state,
            damage_random_state
        );
        runtime.reset();
        assert_eq!(runtime.ticks, 0);
        assert_eq!(runtime.state.car.owner.vehicle, initial);
        assert_eq!(
            runtime.state.car.owner.damage_random_state,
            initial_damage_rng
        );
        for _ in 0..240 {
            runtime.tick(controls).unwrap();
        }
        assert_eq!(runtime.state.car.owner.vehicle, car);
        assert_eq!(runtime.state.car.owner.physical, physical);
        assert_eq!(
            runtime.state.car.owner.damage_random_state,
            damage_random_state
        );
        let before = runtime.velocity();
        for _ in 0..120 {
            runtime
                .tick(Controls {
                    brake: 1.,
                    ..Default::default()
                })
                .unwrap();
        }
        assert!(
            runtime.velocity()[..3].iter().map(|v| v * v).sum::<f32>()
                < before[..3].iter().map(|v| v * v).sum::<f32>()
        );
        for _ in 0..120 {
            runtime
                .tick(Controls {
                    handbrake: true,
                    ..Default::default()
                })
                .unwrap();
        }
        assert_eq!(runtime.state.car.owner.vehicle[0xe38 / 4] & 255, 1);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to the purchased installation"]
    fn source_driving_handbrake_and_reverse() {
        let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required");
        let mut runtime = Runtime::lacetti(Path::new(&root), "slot_00", 200679).unwrap();
        // About 10 m/s from the idling grid start (formerly 120 ticks from a
        // zero-RPM crank), so the 60-tick handbrake bound keeps its meaning.
        const POWERED: u64 = 72;
        for _ in 0..POWERED {
            runtime
                .tick(Controls {
                    throttle: 1.,
                    ..Default::default()
                })
                .unwrap();
        }
        let powered = runtime.state.clone();
        let cache = runtime.cache;
        let mut speeds = Vec::new();
        for handbrake in [false, true] {
            runtime.state = powered.clone();
            runtime.cache = cache;
            runtime.ticks = POWERED;
            for i in 0..60 {
                runtime
                    .tick(Controls {
                        handbrake,
                        ..Default::default()
                    })
                    .unwrap();
                if i == 0 || i == 59 {
                    let b = &runtime.state.car.owner.vehicle;
                    let f = |o: usize| f32::from_bits(b[o / 4]);
                    println!(
                        "handbrake_probe hand={handbrake} tick={} velocity={:?} derived={} brake={:?} rear_spin={:?} factors={:?}",
                        runtime.ticks,
                        runtime.velocity(),
                        b[0x1640 / 4] & 255,
                        (0..4)
                            .map(|i| f32::from_bits(runtime.state.car.frame.view[0x28 / 4 + i]))
                            .collect::<Vec<_>>(),
                        [f(0x1a94), f(0x1be4)],
                        [
                            f(0x1260),
                            f(0x125c),
                            f(0x1358),
                            f(0x1ef4),
                            f(0x1a98),
                            f(0x1d38)
                        ]
                    );
                    if handbrake && i == 0 {
                        let brakes = &runtime.state.car.frame.view[0x28 / 4..0x38 / 4];
                        assert!(brakes[..2].iter().all(|w| f32::from_bits(*w) > 1000.));
                        assert!(brakes[2..].iter().all(|w| f32::from_bits(*w) == 0.));
                    }
                }
            }
            speeds.push(
                runtime.velocity()[..3]
                    .iter()
                    .map(|v| v * v)
                    .sum::<f32>()
                    .sqrt(),
            );
        }
        assert!(
            speeds[0] > 5. && speeds[1] < 0.1,
            "coast versus handbrake: {speeds:?}"
        );
        runtime.state = powered;
        runtime.cache = cache;
        runtime.ticks = POWERED;
        runtime
            .tick(Controls {
                brake: 1.,
                ..Default::default()
            })
            .unwrap();
        assert_ne!(
            runtime.state.car.owner.vehicle[0x196c / 4],
            9,
            "braking at forward speed must not immediately select reverse"
        );
        runtime.reset();
        for _ in 0..120 {
            runtime
                .tick(Controls {
                    brake: 1.,
                    ..Default::default()
                })
                .unwrap();
        }
        println!(
            "reverse_probe gear={} velocity={:?}",
            runtime.state.car.owner.vehicle[0x196c / 4],
            runtime.velocity()
        );
        let signed_speed = |r: &Runtime| {
            let p = r.pose();
            let v = r.velocity();
            v[0] * p[8] + v[1] * p[9] + v[2] * p[10]
        };
        assert_eq!(runtime.state.car.owner.vehicle[0x196c / 4], 9);
        assert!(signed_speed(&runtime) < -1.);
        for _ in 0..240 {
            runtime
                .tick(Controls {
                    throttle: 1.,
                    ..Default::default()
                })
                .unwrap();
        }
        assert_ne!(runtime.state.car.owner.vehicle[0x196c / 4], 9);
        assert!(signed_speed(&runtime) > 1.);
    }
}
#[cfg(test)]
mod default_setup_tests {
    /// F414: the default setup's downforce and drag against the live
    /// original (Lacetti braking capture and the LC70 capture, block +0xE00).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn default_setup_limits_prototype_downforce_like_the_original() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
                let words = |stem: &str| {
                    let car = crate::car::Car::new(stem).unwrap();
                    let rt = super::Runtime::load(
                        &root,
                        &crate::route::Route::default(),
                        &car,
                        "slot_00",
                        200679,
                    )
                    .unwrap();
                    let w = |o: usize| rt.state.car.owner.vehicle[o / 4];
                    (w(0x1f04), w(0xe10))
                };
                // Lacetti: inside the setup range, unchanged; e10 as captured.
                assert_eq!(words("lac"), (0.5f32.to_bits(), 0x3f4c_cccd));
                // LC70: 9 limited to 1.5; e10 0x3EEAAAAC as captured live.
                assert_eq!(words("lc7"), (1.5f32.to_bits(), 0x3eea_aaac));
                assert_eq!(words("b06").0, 1.5f32.to_bits());
                assert_eq!(words("sal").0, 1.2f32.to_bits());
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// F447: the default setup's wheel records against read-only dumps of the
    /// original's Lacetti (grid slot 9) and Courage LC70 (slot 0) on the
    /// Donington grid: camber/toe-like +0xE8/+0xEC re-interpolated in f32 and
    /// the damper speed threshold +0x64 at setup value 11 (0.14).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn default_setup_wheel_records_match_the_live_original() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
                let words = |stem: &str, slot: &str, wheel: usize| {
                    let car = crate::car::Car::new(stem).unwrap();
                    let rt = super::Runtime::load(&root, &crate::route::Route::default(), &car, slot, 200679)
                        .unwrap();
                    let w = |o: usize| rt.state.car.owner.vehicle[(0x1990 + wheel * 0x150 + o) / 4];
                    [w(0xe8), w(0xec), w(0x64)]
                };
                assert_eq!(words("lac", "slot_09", 0), [0x3b03_1280, 0xbc03_1260, 0x3e0f_5c29]);
                assert_eq!(words("lac", "slot_09", 2), [0xbac4_9c00, 0xbc8b_4390, 0x3e0f_5c29]);
                assert_eq!(words("lc7", "slot_00", 0), [0x3c23_d6e0, 0, 0x3e0f_5c29]);
                assert_eq!(words("lc7", "slot_00", 2), [0, 0, 0x3e0f_5c29]);
                // +0x4C, capped at the hull bottom plus 0.05 (A0E880).
                let travel = |stem: &str| -> [f32; 4] {
                    let car = crate::car::Car::new(stem).unwrap();
                    let rt =
                        super::Runtime::load(&root, &crate::route::Route::default(), &car, "slot_00", 200679)
                            .unwrap();
                    std::array::from_fn(|i| {
                        f32::from_bits(rt.state.car.owner.vehicle[(0x1990 + i * 0x150 + 0x4c) / 4])
                    })
                };
                assert_eq!(travel("lac").map(f32::to_bits), [0x3e1d_1d8a; 4]);
                assert!(travel("lc7").iter().all(|v| (v - 0.0970).abs() < 1e-4), "{:?}", travel("lc7"));
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
