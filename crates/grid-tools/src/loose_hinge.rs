//! A loose (swinging) body part: its own light body on a world joint to the
//! car (9DB0E0 -> 9D9F80 and 9AA960; docs/VISUAL_DAMAGE_PARTS_RESEARCH.md
//! "Loose parts as hinged bodies").
//!
//! The joint is the original's own type (`grid_world::joint`): no linear
//! travel, a plane rotation limit of half the part's range about its middle
//! and a twist limit of 0.001. The part turns about the x axis of the joint
//! frame, which is the part node's x axis turned by `turn` about `axis`.
use crate::{
    loose_panel::{self, PanelNodes},
    loose_parts::{Config, EXHAUSTS},
    loose_wheel::{CarMotion, Spawn},
};
use grid_world::{Error, joint, pose::rotation};
use std::f32::consts::FRAC_PI_2;

type V3 = [f32; 3];
type Matrix = [[f32; 4]; 4];

/// Density of a loose part (9DB0E0). None of them collides while it hangs
/// (9A87B0 clears byte +0x15 of its shape); see [`Ground`].
const LIGHT: f32 = 0.6;
const HEAVY: f32 = 60.;
/// Twist limit of the joint (request +0x14C, 0x3A83126F).
const TWIST: f32 = 0.001;
/// Swing of a door with an upright hinge (9DB0E0: 1.0, 0.05 with car +EE74).
const DOOR: f32 = 1.;
/// A door axis with less than this much of it upright is a tilted one: the
/// door is light, swings 0.4 and never breaks off its joint.
const UPRIGHT: f32 = 0.8;
/// AUTHORED: a node further from its part's middle than this many of the
/// part's own sizes (half diagonals) is no hinge of that part but the model's
/// origin (front wings of je4 and sal, rear doors of bos, rear wings of r10,
/// some exhausts). The solver's few passes cannot hold a part on such an arm:
/// at speed it stood metres beside the car or whirled around it.
const REACH: f32 = 3.;

/// AUTHORED (owner's decision of 24 December 2026, row 656): the lift of the
/// headwind on a closed loose lid, as an acceleration per squared speed: it
/// equals gravity at 17 m/s. The original has the body's own drag only, which
/// grows with the squared speed too, acts at its middle and presses a closed
/// lid down; a lift with an upper bound lost against it above 60 m/s.
const LID_LIFT: f32 = 9.81 / (17. * 17.);
/// Once the sine of its turn passes this (its stop is at 0.5 rad), the lid is
/// open and pressed against its stop by [`LID_HELD`] at most. A lift that
/// fades with the turn acts as a spring: the lid swung five times a second.
const LID_OPEN: f32 = 0.25;
const LID_HELD: f32 = 4. * 9.81;

/// Where the mass centre of a counterweighted boot lies between its node (the
/// hinge) and the middle of its bounds (9D9F80, CAF88C and CAFE60).
const COUNTERWEIGHT: f32 = 0.05;
/// AUTHORED (owner's rule: loose parts must not tremble): the friction in the
/// hinge of a counterweighted lid takes this share of its turning against the
/// car every tick. Nothing presses on a balanced lid that lies near its closed
/// stop: without friction it kept its own turning while the car shook below
/// it, and jumped at the stop from tick to tick. The wind still opens it.
/// Whether the original's lid does the same was never recorded.
pub const LID_FRICTION: f32 = 0.5;

/// Whether the free edge of the lid `part` faces the wind: its middle lies
/// ahead of its hinge (+Z is the car's front). A bonnet hinged at the front
/// is pressed shut instead.
pub fn faces_wind(part: &str, nodes: &PanelNodes) -> bool {
    part == "bonnet"
        && nodes.nodes.get(part).is_some_and(|node| {
            let (lo, hi) = node.local;
            let at = |p: V3| grid_formats::scene::transform_point(&node.matrix, p)[2];
            at(std::array::from_fn(|k| (lo[k] + hi[k]) * 0.5)) > at(Pivot::Node.place(node.local))
        })
}

/// The lid's upward acceleration at the car's forward speed; `open`: the sine
/// of its turn.
pub fn lid_lift(forward: f32, open: f32) -> f32 {
    let v = forward.max(0.);
    let lift = LID_LIFT * v * v;
    if open < LID_OPEN { lift } else { lift.min(LID_HELD) }
}

/// Where the joint sits, in the part node's space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pivot {
    /// The node's origin (9AA960 case 0); see [`Pivot::place`].
    Node,
    /// The left or right end of its bounds, 5 cm in, at mid height and the
    /// largest z (cases 3 and 4; +X is the car's left).
    Left,
    Right,
}

impl Pivot {
    /// The joint's place in the space of a node whose part fills `lo..hi`.
    pub fn place(self, (lo, hi): (V3, V3)) -> V3 {
        match self {
            Pivot::Node => {
                let length = |v: V3| v.iter().map(|x| x * x).sum::<f32>().sqrt();
                let reach = length(std::array::from_fn(|k| (lo[k] + hi[k]) * 0.5));
                let size = length(std::array::from_fn(|k| (hi[k] - lo[k]) * 0.5));
                if reach > REACH * size {
                    // The part's own point nearest the node.
                    std::array::from_fn(|k| 0f32.clamp(lo[k], hi[k]))
                } else {
                    [0.; 3]
                }
            }
            Pivot::Left => [hi[0] - 0.05, (lo[1] + hi[1]) * 0.5, hi[2]],
            Pivot::Right => [lo[0] + 0.05, (lo[1] + hi[1]) * 0.5, hi[2]],
        }
    }
}

/// How the joint follows the car's dents every tick (9A8490, the part table
/// D147A8/D147F8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Follow {
    Rest,
    Dents,
    /// The front doors: the dent's x and z, the height stays.
    Level,
}

/// 9DB0E0's joint for one part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hinge {
    pub axis: V3,
    pub turn: f32,
    pub low: f32,
    pub high: f32,
    pub pivot: Pivot,
    pub follow: Follow,
    pub light: bool,
    /// The joint breaks above this much of the car's mass (9AA960: 0.1 for a
    /// front door with an upright hinge, else never).
    pub breaks: Option<f32>,
    /// The part balances close to its hinge ([`COUNTERWEIGHT`]).
    pub counterweight: bool,
}

const X: V3 = [1., 0., 0.];
const Z: V3 = [0., 0., 1.];

/// The joint of `part`; `None` for a part that never swings. `left`: the
/// middle rear bumper hangs from its left end.
pub fn hinge(part: &str, nodes: &PanelNodes, config: &Config, left: bool) -> Option<Hinge> {
    let light = |axis, turn, low, high, follow| Hinge {
        axis,
        turn,
        low,
        high,
        pivot: Pivot::Node,
        follow,
        light: true,
        breaks: None,
        counterweight: false,
    };
    let heavy = |axis, turn, low, high, follow| Hinge {
        light: false,
        ..light(axis, turn, low, high, follow)
    };
    Some(match part {
        "bonnet" => {
            let (lo, hi) = nodes.nodes.get(part)?.local;
            // The bonnet opens away from its node: its own z says which way.
            let (low, high) = if (lo[2] + hi[2]) * 0.5 <= 0. { (-0.5, 0.) } else { (0., 0.5) };
            light(Z, 0., low, high, Follow::Rest)
        }
        "boot" => Hinge {
            counterweight: config.boot_counterweighted,
            ..heavy(Z, 0., -config.boot_max_angle.to_radians(), 0., Follow::Dents)
        },
        "door_fl" | "door_fr" => {
            let side = usize::from(part == "door_fr");
            let d = nodes.door_axes[side];
            // The rotation that takes x onto the door's axis.
            let cross = [0., -d[2], d[1]];
            let length = (cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
            if length < 1e-6 {
                return None;
            }
            let upright = d[1].abs() >= UPRIGHT;
            let swing = if upright { DOOR } else { 0.4 };
            let (low, high) = if side == 0 { (0., swing) } else { (-swing, 0.) };
            Hinge {
                light: !upright,
                breaks: upright.then_some(0.1),
                ..light(
                    cross.map(|v| v / length),
                    d[0].clamp(-1., 1.).acos(),
                    low,
                    high,
                    Follow::Level,
                )
            }
        }
        // 0x60 and 0x61, then 0x62 to 0x64; 9DB0E0's table of parts that
        // follow the dents has none of them.
        "canopy_fl" | "canopy_fr" => light(Z, 0., 0., 0.05, Follow::Rest),
        "canopy_bl" | "canopy_br" | "canopy_b" => light(Z, 0., -0.05, 0., Follow::Rest),
        "door_bl" => heavy(Z, FRAC_PI_2, 0., DOOR, Follow::Rest),
        "door_br" => heavy(Z, FRAC_PI_2, -DOOR, 0., Follow::Rest),
        "bumper_br" | "bumper_fl" => light(Z, FRAC_PI_2, 0.12, 0.14, Follow::Dents),
        "bumper_bl" | "bumper_fr" => light(Z, FRAC_PI_2, -0.14, -0.12, Follow::Dents),
        "bumper_bm" => {
            let s = std::f32::consts::FRAC_1_SQRT_2;
            let (low, high, pivot) =
                if left { (0., 0.4, Pivot::Left) } else { (-0.4, 0., Pivot::Right) };
            Hinge { pivot, ..heavy([0., s, s], FRAC_PI_2, low, high, Follow::Dents) }
        }
        "wing_fl" => light(Z, FRAC_PI_2, -0.05, 0., Follow::Dents),
        "wing_fr" => light(Z, FRAC_PI_2, 0., 0.05, Follow::Dents),
        "wing_bl" => light(Z, FRAC_PI_2, -0.05, 0., Follow::Rest),
        "wing_br" => light(Z, FRAC_PI_2, 0., 0.05, Follow::Rest),
        p if EXHAUSTS.contains(&p) => {
            // The table lacks part 31, the plain "exhaust".
            let follow = if p == "exhaust" { Follow::Rest } else { Follow::Dents };
            heavy(X, FRAC_PI_2, 0., config.exhaust_swing_multiple * 0.66, follow)
        }
        _ => return None,
    })
}

/// The lines that keep a hanging part above the road (part +0x270, their
/// count +0x2D4; 9A9960, 9A9B00, 9A9DD0, 9A9780), from the hinge to the free
/// edge. The part's box itself touches nothing; 9D7FE0 turns the part back
/// towards its rest where a line meets the road
/// ([`crate::dynamic_props::PropWorld::rest_on_road`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    lines: [[V3; 2]; 3],
    count: usize,
    /// The part comes off when the road drives it back faster than this
    /// (+0x2D0): 1 m/s for the doors, never (10000) for the others.
    pub tears: f32,
    /// The bonnet's lines count only while it lies upside down.
    pub upside_down: bool,
    /// The part node's axes and origin in the body's space.
    pub node: Matrix,
    /// Added to a line's end before its place at rest is taken (car +0x1630,
    /// a quirk of 9D7FE0; it only bears on `tears`).
    pub extra: V3,
}

impl Ground {
    pub fn lines(&self) -> &[[V3; 2]] {
        &self.lines[..self.count]
    }
}

/// The lines of `part`, whose bounds are `lo..hi`, in its node's space, and
/// the speed that tears it off. `None`: nothing keeps it off the road.
fn ground_lines(part: &str, (lo, hi): (V3, V3), left: bool) -> Option<(Vec<[V3; 2]>, f32)> {
    let middle: V3 = std::array::from_fn(|k| (lo[k] + hi[k]) * 0.5);
    let never = 10000.;
    Some(match part {
        "bumper_bm" => {
            let end = |x| [x, lo[1], middle[2]];
            let (from, to) = if left { (hi[0], lo[0]) } else { (lo[0], hi[0]) };
            (vec![[end(from), end(to)]], never)
        }
        "bonnet" => {
            let along = |x| [[x, middle[1], lo[2]], [x, middle[1], hi[2]]];
            (vec![along(lo[0]), along(hi[0])], never)
        }
        "door_fl" | "door_fr" | "door_bl" | "door_br" => {
            let along = |y| [[middle[0], y, hi[2]], [middle[0], y, lo[2]]];
            (vec![along(hi[1]), along(middle[1]), along(lo[1])], 1.)
        }
        p if EXHAUSTS.contains(&p) => (vec![[[middle[0], hi[1], hi[2]], [middle[0], lo[1], lo[2]]]], never),
        _ => return None,
    })
}

/// A loose part ready to join the world.
pub struct Hung {
    pub spawn: Spawn,
    /// The joint constructor's descriptor (A = the part, B = the car).
    pub descriptor: [u32; joint::DESCRIPTOR / 4],
    pub hinge: Hinge,
    /// The joint's place at rest, in the dents' coordinates.
    pub rest: V3,
    /// How far the dents had moved it (car axes).
    pub shift: V3,
    /// The headwind lifts it ([`faces_wind`]).
    pub wind: bool,
    pub ground: Option<Ground>,
}

fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..4).map(|k| a[r][k] * b[k][c]).sum()))
}

/// The body and joint of `part` coming loose on `car`; `dents` moves a point
/// of the car as its dents do.
pub fn hang(
    nodes: &PanelNodes,
    part: &str,
    hinge: Hinge,
    car: &CarMotion,
    dents: impl FnOnce(V3) -> V3,
) -> Result<Hung, Error> {
    let node = nodes.nodes.get(part).ok_or(Error("loose part without a node"))?;
    let (lo, hi) = node.local;
    let place = hinge.pivot.place(node.local);
    let model = grid_formats::scene::transform_point(&node.matrix, place);
    let rest = [model[0], model[1] - car.lift, model[2]];
    let shift = follow(hinge.follow, rest, dents(rest));
    let density = if hinge.light { LIGHT } else { HEAVY };
    let mut spawn = loose_panel::spawn_as(nodes, part, car, density, shift, None)?;
    if part == "bumper_bm" {
        // 9D9F80: a loose middle bumper is 0.8 of the way to a sphere of its
        // half width.
        let r = (hi[0] - lo[0]) * 0.5;
        let sphere = r * r * spawn.spec.mass * 0.4;
        spawn.spec.inertia = spawn.spec.inertia.map(|i| (sphere - i) * 0.8 + i);
    }
    if hinge.counterweight {
        let middle = std::array::from_fn(|k| (lo[k] + hi[k]) * 0.5 * COUNTERWEIGHT);
        let balance = grid_formats::scene::transform_point(&node.matrix, middle);
        loose_panel::balance(&mut spawn, car, std::array::from_fn(|k| balance[k] + car.offset[k]))?;
    }
    // W: the part node in the world.
    let mut at_car = loose_panel::rows(&node.matrix);
    for ((v, o), s) in at_car[3].iter_mut().zip(car.offset).zip(shift) {
        *v += o + s;
    }
    let world = multiply(&at_car, &loose_panel::rows(&car.pose));
    let axis: [f32; 4] =
        std::array::from_fn(|c| (0..3).map(|k| hinge.axis[k] * world[k][c]).sum::<f32>());
    let turned = multiply(&world, &rotation(axis, hinge.turn)?);
    let middle = multiply(&turned, &rotation(turned[0], -(hinge.low + hinge.high) * 0.5)?);
    let pivot: [f32; 4] = std::array::from_fn(|c| {
        (0..3).map(|k| place[k] * world[k][c]).sum::<f32>() + world[3][c]
    });
    let mut d = [0u32; joint::DESCRIPTOR / 4];
    d[0xc / 4] = 1 << 8;
    for (k, frame) in [&world, &turned, &middle].into_iter().enumerate() {
        for r in 0..4 {
            let row = if r == 3 { pivot } else { frame[r] };
            for (c, v) in row.into_iter().enumerate() {
                d[(0x10 + 0x40 * k + 0x10 * r) / 4 + c] = v.to_bits();
            }
        }
    }
    let impulse = hinge.breaks.map_or(f32::MAX, |share| car.mass * share);
    d[0x128 / 4] = 1;
    d[0x12c / 4] = ((hinge.high - hinge.low) * 0.5).to_bits();
    d[0x140 / 4] = 1;
    d[0x144 / 4] = TWIST.to_bits();
    d[0x154 / 4] = impulse.to_bits();
    d[0x158 / 4] = impulse.to_bits();
    let bounds = nodes.bounds.get(part).ok_or(Error("loose part without bounds"))?;
    let in_body = |p: V3| -> V3 {
        let q = grid_formats::scene::transform_point(&node.matrix, p);
        std::array::from_fn(|k| q[k] - (bounds.0[k] + bounds.1[k]) * 0.5)
    };
    let ground = ground_lines(part, node.local, hinge.pivot == Pivot::Left).map(|(lines, tears)| {
        let mut frame = loose_panel::rows(&node.matrix);
        let origin = in_body([0.; 3]);
        frame[3] = [origin[0], origin[1], origin[2], 1.];
        let raw = [car.offset[0], car.offset[1] + car.lift, car.offset[2]];
        Ground {
            lines: std::array::from_fn(|k| lines.get(k).map_or([[0.; 3]; 2], |l| l.map(in_body))),
            count: lines.len(),
            tears,
            upside_down: part == "bonnet",
            node: frame,
            extra: std::array::from_fn(|c| (0..3).map(|k| raw[k] * frame[k][c]).sum()),
        }
    });
    Ok(Hung { spawn, descriptor: d, hinge, rest, shift, wind: faces_wind(part, nodes), ground })
}

/// 9A8490: the joint's shift for its place `rest`, which the dents move to
/// `dented`.
pub fn follow(follow: Follow, rest: V3, dented: V3) -> V3 {
    match follow {
        Follow::Rest => [0.; 3],
        Follow::Dents => std::array::from_fn(|k| dented[k] - rest[k]),
        Follow::Level => [dented[0] - rest[0], 0., dented[2] - rest[2]],
    }
}
