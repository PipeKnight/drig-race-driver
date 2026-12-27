//! How far a drawn wheel comes out through the body panels of its car, over a
//! race of AI cars without a window. Per car and wheel it compares the
//! outermost surface of the tyre with the outermost surface of the body, seen
//! from the side and from above, for the physical pose of the wheel and for the
//! drawn one of 0x9FA6E0 (travel limit, inward shift, camber and the
//! body's sway taken out of the travel). Usage:
//! `grid-wheel-arch ROOT ROUTE TICKS CAR[,CAR...]`, private inputs as grid-soak
//! (GRID_CONTACT_DIRECTIONS, GRID_AI_CHARACTERISTICS). Slot 0 stands on the
//! brake at the back of the grid; the other slots are driven and measured.
//! With GRID_BODY_EVENT_PARAMETERS and GRID_DEFORMATION_PARAMETERS set and the
//! word `dents` as fifth argument the bodies dent, slot 0 rams the others, and
//! the panels follow the dents. Panels that hang loose or are gone still count
//! as if they were in place.
//! GRID_WHEEL_ARCH_LOD=1 measures that detail level of the high-detail file
//! instead of 0.
use grid_formats::{game_fs, mesh, pssg, scene};
use grid_tools::{
    body_deformation::Field,
    car::Car,
    soak::{Chaos, Mode, Private, Profile, Scenario, Session, Step},
    source_vehicle::{Controls, Runtime},
};
use std::{collections::BTreeMap, path::Path};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type V3 = [f32; 3];
/// Small, because a cell keeps its outermost point: on a sloping wing a larger
/// one hides a tyre that comes out by less than the slope across it.
const CELL: f32 = 0.004;
const Z: usize = 276;
const Y: usize = 176;
const X: usize = 150;
/// Where the maps begin below and inside the wheel's anchor (m).
const BELOW: f32 = 0.15;
const INSIDE: f32 = 0.4;
/// Cells in a square centimetre.
const SQUARE_CM: f32 = 1e-4 / (CELL * CELL);
const NONE: f32 = -9.;

/// Outermost surfaces around one wheel, in cells: sideways per (y, z) and
/// upwards per (x, z), all relative to the wheel's anchor, x outwards.
struct Maps {
    side: Vec<f32>,
    top: Vec<f32>,
}

impl Maps {
    fn new() -> Self {
        Self { side: vec![NONE; Y * Z], top: vec![NONE; X * Z] }
    }

    fn put(&mut self, out: f32, y: f32, z: f32) {
        let k = z / CELL + Z as f32 / 2.;
        if !(0. ..Z as f32).contains(&k) {
            return;
        }
        let j = (y + BELOW) / CELL;
        if (0. ..Y as f32).contains(&j) {
            let c = &mut self.side[j as usize * Z + k as usize];
            *c = c.max(out);
        }
        let i = (out + INSIDE) / CELL;
        if y > 0. && (0. ..X as f32).contains(&i) {
            let c = &mut self.top[i as usize * Z + k as usize];
            *c = c.max(y);
        }
    }
}

struct Wheel {
    side: f32,
    body: Maps,
    rest: Maps,
    /// The tyre's outline: (radius, outward x), the outer face and the tread.
    outline: Vec<(f32, f32)>,
    radius: f32,
    anchor: V3,
    /// The suspension's axis: a wheel also moves sideways as it rises.
    axis: V3,
}

/// The body's triangles in the car's frame.
type Body = Vec<[V3; 3]>;

fn word(car: &Runtime, o: usize) -> f32 {
    f32::from_bits(car.state.car.owner.vehicle[o / 4])
}

#[derive(Clone, Copy, Debug, Default)]
struct Pose {
    travel: f32,
    inward: f32,
    camber: f32,
    yaw: f32,
    /// The dented hub: its way (car's frame) and its turn, column by column.
    moved: V3,
    turn: Option<[V3; 3]>,
}

impl Wheel {
    /// The tyre's outermost surfaces at a pose.
    fn tyre(&self, pose: Pose) -> Maps {
        let mut maps = Maps::new();
        // Along positive x the angle turns the top inwards; the outward x of
        // both sides makes the two cases one.
        let (sc, cc) = pose.camber.sin_cos();
        let (sy, cy) = (pose.yaw * self.side).sin_cos();
        for &(r, out) in &self.outline {
            for a in -40..=400 {
                let (s, c) = (a as f32 * 0.5).to_radians().sin_cos();
                let (y, z) = (r * s, r * c);
                let (x1, y1) = (out * cc - y * sc, out * sc + y * cc);
                let (x2, z2) = (x1 * cy + z * sy, z * cy - x1 * sy);
                let v = [x2 * self.side, y1, z2];
                let v = pose.turn.map_or(v, |m| {
                    std::array::from_fn(|k| (0..3).map(|c| m[c][k] * v[c]).sum())
                });
                let v: V3 = std::array::from_fn(|k| v[k] + pose.moved[k]);
                let [x, y, z]: V3 = std::array::from_fn(|k| v[k] + self.axis[k] * pose.travel);
                maps.put(x * self.side - pose.inward, y, z);
            }
        }
        maps
    }

    /// How far (m) the tyre comes out through panels that cover it at rest:
    /// sideways, upwards; two square centimetres of the deepest cells do not
    /// count. And the area (cm²) by more than 5 mm sideways.
    fn poke(&self, pose: Pose) -> (f32, f32, usize) {
        let tyre = self.tyre(pose);
        let face = self.outline.iter().map(|o| o.1).fold(NONE, f32::max);
        let over = |tyre: &[f32], body: &[f32], counts: &dyn Fn(usize) -> bool| -> Vec<f32> {
            let mut v: Vec<f32> = (0..tyre.len())
                .filter(|&i| tyre[i] > NONE && body[i] > NONE && counts(i))
                .map(|i| tyre[i] - body[i])
                .collect();
            v.sort_by(|a, b| b.total_cmp(a));
            v
        };
        let side = over(&tyre.side, &self.body.side, &|i| self.body.side[i] > face - 0.06);
        let top = over(&tyre.top, &self.body.top, &|i| {
            self.rest.top[i] > NONE && self.body.top[i] > self.rest.top[i]
        });
        // Two square centimetres of edge cells do not count.
        let deep = |v: &[f32]| v.get((2. * SQUARE_CM) as usize).copied().unwrap_or(-1.).max(-1.);
        (deep(&side), deep(&top), side.iter().take_while(|d| **d > 0.005).count() / SQUARE_CM as usize)
    }
}

fn wheels(root: &Path, car: &Car, runtime: &Runtime) -> Result<(Vec<Wheel>, Body)> {
    let bytes = game_fs::read(root.join(car.file("_highLOD.pssg")))?;
    let tree = pssg::read_tree(&bytes)?;
    let sources = mesh::read_meshes(&tree)?;
    let level = std::env::var("GRID_WHEEL_ARCH_LOD").unwrap_or("0".into());
    let draws = scene::read_draws(&tree, &sources, format!("LOD{level}_").as_bytes())?;
    let offset = [word(runtime, 0x1630), word(runtime, 0x1634) - word(runtime, 0x1564), word(runtime, 0x1638)];
    let poses = runtime.wheels();
    let mut out = Vec::new();
    let mut panels = Body::new();
    for (i, suffix) in ["bl", "br", "fl", "fr"].iter().enumerate() {
        let anchor = poses[i].anchor;
        let side = anchor[0].signum();
        let local = |t: &[f32; 16], p: V3| -> V3 {
            let q = scene::transform_point(t, p);
            [
                (q[0] + offset[0] - anchor[0]) * side,
                q[1] + offset[1] - anchor[1],
                q[2] + offset[2] - anchor[2],
            ]
        };
        let mut face: BTreeMap<i32, (f32, f32)> = BTreeMap::new();
        let mut tread: BTreeMap<i32, (f32, f32)> = BTreeMap::new();
        for draw in &draws {
            let joint = String::from_utf8_lossy(draw.joint);
            let name = joint.split_once('_').map_or("", |j| j.1);
            let points: Vec<V3> = sources[draw.source].positions[draw.vertices.clone()]
                .iter()
                .map(|p| local(&draw.transform, *p))
                .collect();
            if name == format!("tyre_{suffix}") {
                for p in points {
                    let r = p[1].hypot(p[2]);
                    let f = face.entry((r / 0.01) as i32).or_insert((r, NONE));
                    if p[0] > f.1 {
                        *f = (r, p[0]);
                    }
                    let t = tread.entry((p[0] / 0.01).floor() as i32).or_insert((0., 0.));
                    if r > t.0 {
                        *t = (r, p[0]);
                    }
                }
                continue;
            }
            if i > 0 || ["wheel", "tyre", "disc", "hub", "brake"].iter().any(|k| name.starts_with(k)) {
                continue;
            }
            for t in draw.indices.as_chunks::<3>().0 {
                let corner = |k: usize| {
                    let p = points.get(usize::from(t[k]))?;
                    Some([p[0] * side + anchor[0], p[1] + anchor[1], p[2] + anchor[2]])
                };
                if let (Some(a), Some(b), Some(c)) = (corner(0), corner(1), corner(2)) {
                    panels.push([a, b, c]);
                }
            }
        }
        let radius = tread.values().map(|t| t.0).fold(0., f32::max);
        // The outline from the rim's edge over the shoulder to the inner side,
        // filled in between the mesh's own rings.
        let mut rings: Vec<(f32, f32)> = face.values().copied().collect();
        rings.extend(tread.values().rev());
        let mut outline = Vec::new();
        for pair in rings.windows(2) {
            let ((r0, x0), (r1, x1)) = (pair[0], pair[1]);
            let n = ((r1 - r0).hypot(x1 - x0) / (CELL * 0.5)).ceil().max(1.) as usize;
            outline.extend((0..n).map(|k| {
                let t = k as f32 / n as f32;
                (r0 + (r1 - r0) * t, x0 + (x1 - x0) * t)
            }));
        }
        outline.extend(rings.last());
        let mut wheel = Wheel { side, body: Maps::new(), rest: Maps::new(), outline, radius, anchor, axis: poses[i].axis };
        wheel.rest = wheel.tyre(Pose::default());
        wheel.body = arch(&panels, &wheel);
        out.push(wheel);
    }
    Ok((out, panels))
}

/// The body's outermost surfaces around `wheel`.
fn arch(panels: &Body, wheel: &Wheel) -> Maps {
    let mut body = Maps::new();
    for t in panels {
        let [a, b, c] = t.map(|p| {
            [(p[0] - wheel.anchor[0]) * wheel.side, p[1] - wheel.anchor[1], p[2] - wheel.anchor[2]]
        });
        if [a, b, c].iter().all(|p| p[1].abs().max(p[2].abs()) > 1.2) {
            continue;
        }
        let len = |p: V3, q: V3| (0..3).map(|k| (p[k] - q[k]).powi(2)).sum::<f32>().sqrt();
        let n = (len(a, b).max(len(b, c)).max(len(c, a)) / (CELL * 0.5)).ceil().clamp(1., 300.) as usize;
        for u in 0..=n {
            for v in 0..=n - u {
                let (u, v) = (u as f32 / n as f32, v as f32 / n as f32);
                let p: V3 = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * u + (c[k] - a[k]) * v);
                body.put(p[0], p[1], p[2]);
            }
        }
    }
    body
}

/// The triangles as the car's dents move them.
fn dented(panels: &Body, field: &Field) -> Option<Body> {
    let points: Vec<[f32; 4]> = panels.iter().flatten().map(|p| [p[0], p[1], p[2], 1.]).collect();
    let ways = field.displacements(&points).ok()?;
    let at = |k: usize| std::array::from_fn(|c| points[k][c] + ways[k][c]);
    Some((0..panels.len()).map(|t| [at(t * 3), at(t * 3 + 1), at(t * 3 + 2)]).collect())
}

/// The physical pose of wheel `i` and the drawn one (`Runtime::drawn_wheels`).
fn poses(car: &Runtime, i: usize) -> (Pose, Pose) {
    let now = car.wheels()[i];
    let yaw = now.steering[1].atan2(now.steering[0]);
    let turn = now.deformation_orientation;
    let port = Pose {
        travel: now.displacement,
        inward: 0.,
        camber: 0.,
        yaw,
        moved: now.deformation_translation,
        turn: Some([0, 1, 2].map(|c| [turn[c][0], turn[c][1], turn[c][2]])),
    };
    let drawn = car.drawn_wheels()[i];
    let side = drawn.anchor[0].signum();
    let original = Pose {
        travel: drawn.displacement,
        inward: -drawn.shift * side,
        camber: drawn.camber * side,
        ..port
    };
    (port, original)
}

#[derive(Default)]
struct Sum {
    n: usize,
    travel: Vec<f32>,
    yaw: f32,
    side: [Vec<f32>; 2],
    top: [Vec<f32>; 2],
    cells: [usize; 2],
    /// How deep the tyre stands in its road (negative: above it), and the
    /// drawn travel's change in one tick.
    road: [Vec<f32>; 2],
    change: Vec<f32>,
}

fn private(variable: &str) -> Option<Vec<u8>> {
    std::env::var_os(variable).and_then(|p| game_fs::read(p).ok())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let ([root, route, ticks, cars], dents) = (match &args[..] {
        [a @ .., last] if last == "dents" => (a, true),
        a => (a, false),
    }) else {
        return Err("usage: grid-wheel-arch ROOT ROUTE TICKS CAR[,CAR...] [dents]".into());
    };
    let root = Path::new(root);
    let ticks: u64 = ticks.parse()?;
    let field = Car::list(cars)?;
    let mut inputs = Private { table: private("GRID_CONTACT_DIRECTIONS"), ..Private::default() };
    if let Some(b) = private("GRID_AI_CHARACTERISTICS") {
        inputs.characteristics = grid_tools::ai_driver::read_characteristics(&String::from_utf8(b)?)?;
    }
    if dents {
        let read = |name: &str| private(name).ok_or(format!("dents need {name}"));
        inputs.events = Some(grid_tools::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS")?)?);
        inputs.deformation =
            Some(grid_tools::deformation_parameters::read(&read("GRID_DEFORMATION_PARAMETERS")?)?);
    }
    let scenario = Scenario {
        seed: 1,
        profile: Profile::Quick,
        route: route.clone(),
        cars: field.len() + 1,
        grid_position: field.len() + 1,
        assists: Default::default(),
        body_contacts: true,
        props: true,
        body_events: dents,
        deformation: dents,
        characteristics: !inputs.characteristics.is_empty(),
        laps: Some(3),
        ticks,
        reset_rate: 0.,
        place_rate: 0.,
        chaos: dents.then_some(Mode::Ram),
        car: Car::new("lac")?,
        opponent_cars: field.clone(),
        freestyle: false,
    };
    let mut session = Session::new(root, &scenario, &inputs)?;
    let mut all: Vec<(Vec<Wheel>, Body)> =
        field.iter().enumerate().map(|(i, c)| wheels(root, c, session.car(i + 1))).collect::<Result<_>>()?;
    let mut sums: Vec<Vec<Sum>> = field.iter().map(|_| (0..4).map(|_| Sum::default()).collect()).collect();
    let hold = Controls { throttle: 0., brake: 1., steering: 0., handbrake: true };
    let mut chaos = if dents { Some(Chaos::new(scenario.seed, &session)?) } else { None };
    let mut last: Vec<[f32; 4]> = Vec::new();
    let mut keys: Vec<Option<Vec<u32>>> = vec![None; field.len()];
    for tick in 0..ticks {
        let (controls, shift) = match chaos.as_mut().map(|c| c.decide(&session).step) {
            Some(Step::Tick(controls, shift)) => (controls, shift),
            _ => (hold, None),
        };
        if let Err(e) = session.step(controls, shift) {
            println!("stopped tick={tick} {e}");
            break;
        }
        if tick < 600 || tick % 7 > 1 {
            continue;
        }
        // The first of two ticks is only there for the change in between.
        if tick % 7 == 0 {
            last = (0..field.len()).map(|c| session.car(c + 1).drawn_wheels().map(|w| w.displacement)).collect();
            continue;
        }
        for (c, (wheels, panels)) in all.iter_mut().enumerate() {
            let car = session.car(c + 1);
            let owner = &car.state.car.owner.vehicle;
            // A dent costs a new body map: at most one in 210 ticks.
            if dents
                && tick % 210 == 1
                && !keys[c].as_ref().is_some_and(|k| Field::unchanged(owner, k))
                && let Ok(dent) = Field::read(owner)
                && let Some(body) = dented(panels, &dent)
            {
                keys[c] = Some(dent.key());
                for wheel in wheels.iter_mut() {
                    wheel.body = arch(&body, wheel);
                }
            }
            let gone = car.detached_wheels();
            // The drawn body, and with it the wheels, stands this much higher
            // than the physical one (car +0x40).
            let pose = car.pose();
            let lift: f32 = (0..3).map(|k| word(car, 0x40 + k * 4) * pose[4 + k]).sum();
            let road = car.road_travel().map(|t| t - lift);
            for (i, wheel) in wheels.iter().enumerate() {
                if gone[i] {
                    continue;
                }
                let (port, original) = poses(car, i);
                let s = &mut sums[c][i];
                s.n += 1;
                s.travel.push(port.travel);
                // Only a wheel with a road under it: +0xC0 is its contact.
                if word(car, 0x1990 + i * 0x150 + 0xc0).to_bits() != 0 {
                    s.road[0].push(road[i] - port.travel);
                    s.road[1].push(road[i] - original.travel);
                }
                if let Some(before) = last.get(c) {
                    s.change.push((original.travel - before[i]).abs());
                }
                s.yaw = s.yaw.max(port.yaw.abs());
                for (k, pose) in [port, original].into_iter().enumerate() {
                    let (side, top, cells) = wheel.poke(pose);
                    s.side[k].push(side);
                    s.top[k].push(top);
                    s.cells[k] = s.cells[k].max(cells);
                }
            }
        }
    }
    println!("car wheel radius limit cap travel_p50 p99 max yaw_deg rest_side rest_top full_side full_top | physical side_max side_p99 share5mm share15mm top_max cells | drawn side_max side_p99 share5mm share15mm top_max cells | depth in the road, physical and drawn: min max share10mm share30mm; change of the drawn travel in a tick: p99 max (cm, %)");
    for (c, car) in field.iter().enumerate() {
        let runtime = session.car(c + 1);
        for i in 0..4 {
            let (wheel, s) = (&all[c].0[i], &mut sums[c][i]);
            let w = 0x1990 + i * 0x150;
            let at = |v: &mut Vec<f32>, q: f32| {
                v.sort_by(f32::total_cmp);
                v.get(((v.len().max(1) - 1) as f32 * q) as usize).copied().unwrap_or(-1.) * 100.
            };
            let share = |v: &[f32], t: f32| v.iter().filter(|d| **d > t).count() as f32 * 100. / v.len().max(1) as f32;
            let rest = wheel.poke(Pose::default());
            let full = wheel.poke(Pose { travel: word(runtime, w + 0x4c), ..Pose::default() });
            let limit = word(runtime, if i > 1 { 0x1f84 } else { 0x1f88 });
            print!(
                "{} {} {:.1} {:.1} {:.1} {:.1} {:.1} {:.1} {:.0} {:.1} {:.1} {:.1} {:.1}",
                car.stem(),
                ["RL", "RR", "FL", "FR"][i],
                wheel.radius * 100.,
                limit * 100.,
                word(runtime, w + 0x4c) * 100.,
                at(&mut s.travel, 0.5),
                at(&mut s.travel, 0.99),
                at(&mut s.travel, 1.),
                s.yaw.to_degrees(),
                rest.0 * 100.,
                rest.1 * 100.,
                full.0 * 100.,
                full.1 * 100.,
            );
            for k in 0..2 {
                print!(
                    " | {:.1} {:.1} {:.1} {:.1} {:.1} {}",
                    at(&mut s.side[k], 1.),
                    at(&mut s.side[k], 0.99),
                    share(&s.side[k], 0.005),
                    share(&s.side[k], 0.015),
                    at(&mut s.top[k], 1.),
                    s.cells[k]
                );
            }
            print!(" | road");
            for k in 0..2 {
                print!(
                    " {:.1} {:.1} {:.1} {:.1}",
                    at(&mut s.road[k], 0.),
                    at(&mut s.road[k], 1.),
                    share(&s.road[k], 0.01),
                    share(&s.road[k], 0.03)
                );
            }
            println!(" change {:.2} {:.2}", at(&mut s.change, 0.99), at(&mut s.change, 1.));
        }
    }
    Ok(())
}
