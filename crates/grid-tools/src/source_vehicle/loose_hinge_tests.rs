//! Loose body parts as hinged bodies (loose_hinge) on a driving car.
use grid_math::SimMath;
use super::*;
use crate::loose_parts::State;

fn run(f: fn()) {
    std::thread::Builder::new().stack_size(64 * 1024 * 1024).spawn(f).unwrap().join().unwrap();
}

fn vec3(b: &[u32], o: usize) -> [f32; 3] {
    std::array::from_fn(|k| f32::from_bits(b[o / 4 + k]))
}

/// The joint's two anchors in the world, and the part's turn against the car:
/// signed about the joint's axis (car axes), and what is left beside it.
fn state(car: &Runtime, part: &str, axis: [f32; 3]) -> (f32, f32, f32) {
    let (gap, angle, beside) = turned(car, part, axis);
    (gap, angle, beside.iter().map(|v| v * v).sum::<f32>().sqrt())
}

/// [`state`] with the turn beside the axis as a vector in car axes.
fn turned(car: &Runtime, part: &str, axis: [f32; 3]) -> (f32, f32, [f32; 3]) {
    let w = car.props.as_ref().unwrap().hanging(0, part).expect("a hanging part");
    let groups = &car.state.world.groups;
    let joint = &groups.joints[w.hinge.unwrap().joint].joint;
    let at = |body: &[u32], o: usize| -> [f32; 3] {
        let v = vec3(&joint.words, o);
        std::array::from_fn(|c| {
            (0..3).map(|k| v[k] * vec3(body, 0x190 + 16 * k)[c]).sum::<f32>() + vec3(body, 0x1c0)[c]
        })
    };
    let (a, b) = (at(&groups.bodies[w.body], 0xa0), at(&groups.bodies[0], 0xf0));
    let gap = (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt();
    let (p, c) = (&groups.bodies[w.body], &groups.bodies[0]);
    // Rows of the part in car axes: the rotation from the car to the part.
    let r: [[f32; 3]; 3] = std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            (0..3).map(|k| vec3(p, 0x1d0 + 16 * i)[k] * vec3(c, 0x1d0 + 16 * j)[k]).sum()
        })
    });
    // The joint's range counts the car's turn against the part.
    let turn = [r[2][1] - r[1][2], r[0][2] - r[2][0], r[1][0] - r[0][1]].map(|v| v * 0.5);
    let about = (0..3).map(|k| turn[k] * axis[k]).sum::<f32>();
    let beside = std::array::from_fn(|k| turn[k] - about * axis[k]);
    (gap, about.clamp(-1., 1.).sim_asin(), beside)
}

#[test]
#[ignore = "requires GRID_GAME_ROOT"]
fn every_car_has_hinges_for_its_swinging_parts() {
    let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
    let root = Path::new(&root);
    let (mut turned, mut tilted, mut cars) = (0, Vec::new(), 0);
    let mut moved = Vec::new();
    let (mut lifted, mut pressed) = (Vec::new(), Vec::new());
    let mut names: Vec<String> = std::fs::read_dir(root.join("cars"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_lowercase())
        .collect();
    names.sort();
    for name in &names {
        let Ok(model) = Car::new(name) else { continue };
        let Ok(nodes) = crate::loose_panel::PanelNodes::read(root, &model) else { continue };
        let config = crate::loose_parts::Config::read(root, &model).unwrap();
        cars += 1;
        if nodes.nodes.contains_key("bonnet") {
            let list = if crate::loose_hinge::faces_wind("bonnet", &nodes) { &mut lifted } else { &mut pressed };
            list.push(format!("{name}{}", if config.bonnet.is_some() { "" } else { " (never loose)" }));
        }
        for (part, node) in &nodes.nodes {
            let m = node.matrix;
            let identity = (0..3).all(|r| (0..3).all(|c| (m[r * 4 + c] - f32::from(r == c)).abs() < 1e-3));
            turned += usize::from(!identity);
            if name == "lac" || !identity {
                eprintln!("{name} {part} at={:?} local={:?} identity={identity}", &m[12..15], node.local);
            }
            let swings = !matches!(*part, "bumper_fm" | "wing_mirror_l" | "wing_mirror_r" | "wiper_fl" | "wiper_fr");
            let hinge = crate::loose_hinge::hinge(part, &nodes, &config, true);
            assert_eq!(hinge.is_some(), swings, "{name} {part}");
            if let Some(h) = hinge {
                let (lo, hi) = node.local;
                let place = h.pivot.place(node.local);
                if h.pivot == crate::loose_hinge::Pivot::Node && place != [0.; 3] {
                    moved.push(format!("{name} {part}"));
                }
                let arm: f32 = (0..3).map(|k| ((lo[k] + hi[k]) * 0.5 - place[k]).powi(2)).sum::<f32>().sqrt();
                let size: f32 = (0..3).map(|k| ((hi[k] - lo[k]) * 0.5).powi(2)).sum::<f32>().sqrt();
                assert!(arm <= 3.001 * size, "{name} {part} hangs {arm} m from its joint, size {size}");
            }
        }
        if nodes.door_axes != [[0., 1., 0.]; 2] {
            tilted.push((name.clone(), nodes.door_axes));
        }
    }
    eprintln!("cars={cars} turned_nodes={turned} tilted_doors={tilted:?}");
    assert!(cars >= 40);
    eprintln!("bonnets the wind lifts: {lifted:?}, presses shut: {pressed:?}");
    // No car's bonnet is hinged at its front today.
    assert!(lifted.len() >= 25 && lifted.iter().any(|n| n == "lac") && pressed.is_empty());
    // The parts whose node is the model's origin; every other one keeps the
    // original's place.
    eprintln!("moved={moved:?}");
    assert!(["je4 wing_fl", "sal wing_fr", "bos door_bl", "r10 wing_bl"].iter().all(|p| moved.iter().any(|m| m == p)));
    assert!(moved.iter().all(|m| !m.starts_with("lac ")));
}

/// A weave at rising speed with a hanging exhaust: in the bends it turns
/// sideways, comes back and stays on its joint. No recording of the original
/// shows a loose exhaust; this follows from the original's body pose and joint
/// code.
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
fn a_hanging_exhaust_swings_in_bends_and_comes_back() {
    run(|| {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        let route = Route::new(crate::route::DONINGTON).unwrap();
        let mut car = Runtime::load(root, &route, &Car::new("lac").unwrap(), "slot_00", 200679).unwrap();
        let geometry = car.prepare_body_geometry(root, &table).unwrap();
        let throttle = Controls { throttle: 1., ..Controls::default() };
        for _ in 0..30 {
            car.tick_with_body_geometry(throttle, &geometry).unwrap();
        }
        const PART: &str = "exhaust_bl";
        let nodes = car.panel_nodes.clone().unwrap();
        let h = crate::loose_hinge::hinge(PART, &nodes, &car.loose_parts, false).unwrap();
        *car.parts.states.get_mut(PART).unwrap() = State::Loose;
        car.parts.pending_loose.push(PART);
        let turn = grid_world::pose::rotation([h.axis[0], h.axis[1], h.axis[2], 0.], h.turn).unwrap();
        let axis = [turn[0][0], turn[0][1], turn[0][2]];
        car.add_loose_wheels([false; 4]).unwrap();
        let trace = std::env::var_os("HINGE_TRACE").is_some();
        let mut sideways = Vec::new();
        for tick in 0..600 {
            let steering = match tick {
                0..130 => 0.,
                _ if (tick / 40) % 2 == 0 => 0.1,
                _ => -0.1,
            };
            car.tick_with_body_geometry(Controls { steering, ..throttle }, &geometry).unwrap();
            assert_eq!(car.parts().state(PART), Some(State::Loose), "tick {tick}");
            let (gap, angle, beside) = turned(&car, PART, axis);
            assert!(gap < 0.035, "tick {tick}: {gap}");
            if trace {
                eprintln!("X {tick} {gap:.5} {angle:.5} {:.5} {:.5} {:.5}", beside[0], beside[1], beside[2]);
            }
            sideways.push(beside.iter().map(|v| v * v).sum::<f32>().sqrt());
        }
        let (widest, most) = sideways.iter().copied().enumerate().skip(40).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        let after = sideways[widest..].iter().copied().fold(f32::MAX, f32::min);
        let step = sideways[40..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0., f32::max);
        eprintln!("hanging_exhaust widest={most:.4} at {widest}, least after it {after:.4}, largest step {step:.4}");
        assert!(most < 0.1, "{most}");
        assert!(after < 0.02, "{after}");
        // A swing, no tremble.
        assert!(step < 0.02, "{step}");
    });
}

/// Hang each swinging part of the Lacetti on its own while the car
/// accelerates and turns: the joint holds and the part turns only about its
/// hinge, inside its range. Then a part comes off where it hangs.
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
fn loose_parts_swing_on_their_joints_and_come_off_in_place() {
    run(|| {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        let model = Car::new("lac").unwrap();
        let route = Route::new(crate::route::DONINGTON).unwrap();
        let mut start = Runtime::load(root, &route, &model, "slot_00", 200679).unwrap();
        let geometry = start.prepare_body_geometry(root, &table).unwrap();
        let nodes = start.panel_nodes.clone().unwrap();
        let throttle = Controls { throttle: 1., ..Controls::default() };
        for _ in 0..30 {
            start.tick_with_body_geometry(throttle, &geometry).unwrap();
        }
        let trace = std::env::var_os("HINGE_TRACE").is_some();
        let mut failures = Vec::new();
        for part in nodes.nodes.keys() {
            let Some(h) = crate::loose_hinge::hinge(part, &nodes, &start.loose_parts, false) else {
                continue;
            };
            let mut car = start.clone();
            *car.parts.states.get_mut(part).unwrap() = State::Loose;
            car.parts.pending_loose.push(part);
            // The x axis turned about `axis`, in car axes (the nodes are not
            // rotated).
            let turned = grid_world::pose::rotation([h.axis[0], h.axis[1], h.axis[2], 0.], h.turn).unwrap();
            let axis = [turned[0][0], turned[0][1], turned[0][2]];
            let before = car.state.world.groups.bodies.len();
            car.add_loose_wheels([false; 4]).unwrap();
            assert_eq!(car.state.world.groups.bodies.len(), before + 1);
            assert_eq!(car.state.world.groups.joints.len(), 1);
            let mut w = (0f32, f32::MAX, f32::MIN, 0f32);
            let mut held = 160;
            // The widest turn of the part in one tick.
            let (mut last, mut swing) = (0f32, 0f32);
            // Later the turn ends at the wall.
            for tick in 0..160 {
                let steering = if tick < 130 { 0. } else { 0.4 };
                car.tick_with_body_geometry(Controls { steering, ..throttle }, &geometry).unwrap();
                if car.parts().state(part) != Some(State::Loose) {
                    held = tick;
                    break;
                }
                let (gap, angle, beside) = state(&car, part, axis);
                if trace && (tick < 6 || tick % 10 == 0) {
                    eprintln!("T {part} {tick} gap={gap:.4} angle={angle:.3} beside={beside:.3} speed={:.1} contacts={}",
                        car.velocity().iter().map(|v| v * v).sum::<f32>().sqrt(), car.impacts().len());
                }
                // The first steps bring a part inside its range.
                let turn = (angle - last).abs();
                last = angle;
                if tick >= 40 {
                    swing = swing.max(turn);
                    w = (w.0.max(gap), w.1.min(angle), w.2.max(angle), w.3.max(beside));
                }
            }
            let mass = car.props.as_ref().unwrap().hanging(0, part).map_or(0., |l| l.spec.mass);
            eprintln!("P {part} light={} mass={mass:.3} range=[{:.3},{:.3}] angle=[{:.3},{:.3}] gap={:.4} beside={:.4} swing={swing:.4} held={held} state={:?}",
                h.light, h.low, h.high, w.1, w.2, w.0, w.3, car.parts().state(part));
            // The rear bumper's joints are 0.75 m from the middle of the part
            // (the corners' node is on the car's centre line, the middle hangs
            // from one end): with that lever the solver's passes leave it 5 cm
            // low.
            // The exhaust: see `a_hanging_exhaust_swings_in_bends_and_comes_back`.
            let slack: f32 = if part.starts_with("bumper_b") || part.starts_with("exhaust") { 0.1 } else { 0.03 };
            // The headwind presses the bonnet against its stop.
            // A stop holds a part only once it is past it (AEED10), so a door
            // that slams shut ends up to one tick of its swing beyond.
            let stop = if *part == "bonnet" { 0.1 } else { slack.max(swing) };
            if held < 160 || w.0 > 0.035 || w.3 > slack || w.1 < h.low - stop || w.2 > h.high + stop {
                failures.push(*part);
            }
        }
        assert!(failures.is_empty(), "{failures:?}");
        // The joint breaks: the part comes off where it hangs, as the same
        // world body with its debris mass.
        let mut car = start;
        *car.parts.states.get_mut("door_fl").unwrap() = State::Loose;
        car.parts.pending_loose.push("door_fl");
        car.add_loose_wheels([false; 4]).unwrap();
        for _ in 0..60 {
            car.tick_with_body_geometry(throttle, &geometry).unwrap();
        }
        let link = car.props.as_ref().unwrap().hanging(0, "door_fl").unwrap().clone();
        let at = vec3(&car.state.world.groups.bodies[link.body], 0x1c0);
        car.state.world.groups.joints[link.hinge.unwrap().joint].joint.words[0x48 / 4] |= 1;
        let bodies = car.state.world.groups.bodies.len();
        car.tick_with_body_geometry(Controls::default(), &geometry).unwrap();
        assert_eq!(car.parts().state("door_fl"), Some(State::Detached));
        // The door takes its mirror along, which gets a body of its own.
        assert_eq!(car.parts().state("wing_mirror_l"), Some(State::Detached));
        assert_eq!(car.state.world.groups.bodies.len(), bodies + 1);
        let props = car.props.as_ref().unwrap();
        assert!(props.hanging(0, "door_fl").is_none());
        let door = props.wheels.iter().find(|w| w.panel == Some("door_fl")).unwrap();
        assert_eq!(door.body, link.body);
        assert!(door.spec.mass > link.spec.mass * 0.99);
        let now = vec3(&car.state.world.groups.bodies[door.body], 0x1c0);
        let speed = car.velocity();
        let moved = (0..3).map(|k| (now[k] - at[k]).powi(2)).sum::<f32>().sqrt();
        let step = (0..3).map(|k| speed[k] * speed[k]).sum::<f32>().sqrt() * DELTA;
        assert!(moved < step + 0.1, "it left from its place: {moved} m, a step is {step} m");
        for _ in 0..200 {
            car.tick_with_body_geometry(Controls::default(), &geometry).unwrap();
        }
    });
}

/// A loose door that hangs closed is attached again after 3 s (9FF4F0): its
/// body leaves the race, and the next hit gives it a new one.
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
fn a_closed_loose_door_latches_after_three_seconds() {
    run(|| {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        let model = Car::new("lac").unwrap();
        let route = Route::new(crate::route::DONINGTON).unwrap();
        let mut car = Runtime::load(root, &route, &model, "slot_00", 200679).unwrap();
        let geometry = car.prepare_body_geometry(root, &table).unwrap();
        let hold = Controls { handbrake: true, ..Controls::default() };
        for _ in 0..60 {
            car.tick_with_body_geometry(hold, &geometry).unwrap();
        }
        for round in 1..=2 {
            for part in ["door_fl", "bonnet"] {
                if car.parts().state(part) == Some(State::Attached) {
                    *car.parts.states.get_mut(part).unwrap() = State::Loose;
                    car.parts.pending_loose.push(part);
                }
            }
            car.add_loose_wheels([false; 4]).unwrap();
            let mut ticks = 0;
            while car.parts().state("door_fl") == Some(State::Loose) && ticks < 1000 {
                car.tick_with_body_geometry(hold, &geometry).unwrap();
                ticks += 1;
            }
            eprintln!("round {round}: latched after {ticks} ticks");
            assert_eq!(car.parts().state("door_fl"), Some(State::Attached));
            assert!((ticks as f32 + 1.) * DELTA >= crate::loose_parts::LATCH_SECONDS);
            assert_eq!(car.parts().state("bonnet"), Some(State::Loose), "only doors latch");
            let props = car.props.as_ref().unwrap();
            assert!(props.hanging(0, "door_fl").is_none() && props.hanging(0, "bonnet").is_some());
            assert_eq!(props.panel_frames(&car.state.world.groups.bodies).len(), 1, "no door is drawn");
            assert_eq!(props.pinned().count(), round);
            assert_eq!(car.state.world.groups.bodies.len(), 2 + round);
            // The latched door's body stays where it is; it used to fall below
            // the world for the rest of the race.
            let held = |car: &Runtime| -> Vec<_> {
                let bodies = &car.state.world.groups.bodies;
                let pinned = car.props.as_ref().unwrap().pinned();
                pinned.map(|b| bodies[b][crate::dynamic_props::KINEMATICS].to_vec()).collect()
            };
            // The first step holds it: from then on it is at rest.
            car.tick_with_body_geometry(hold, &geometry).unwrap();
            let before = held(&car);
            for _ in 0..60 {
                car.tick_with_body_geometry(hold, &geometry).unwrap();
            }
            assert_eq!(held(&car), before, "round {round}");
        }
    });
}

/// Row 656: a bonnet hinged at its front edge is pressed shut by the wind.
#[test]
fn only_a_bonnet_hinged_behind_faces_the_wind() {
    let mut matrix = [0.; 16];
    (0..4).for_each(|k| matrix[k * 5] = 1.);
    for (z, lifts) in [([0., 1.2], true), ([-1.2, 0.], false)] {
        let node = crate::loose_panel::PartNode { matrix, local: ([-0.6, 0., z[0]], [0.6, 0.1, z[1]]) };
        let nodes = ["bonnet", "boot"].map(|p| (p, node)).into();
        let nodes = crate::loose_panel::PanelNodes { bounds: Default::default(), nodes, door_axes: [[0., 1., 0.]; 2], windscreen: None };
        assert_eq!(crate::loose_hinge::faces_wind("bonnet", &nodes), lifts);
        assert!(!crate::loose_hinge::faces_wind("boot", &nodes));
    }
}

/// Row 656: the headwind lifts a loose bonnet to its stop and holds it there
/// without a swing; on the standing car it lies shut.
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
fn the_headwind_lifts_a_loose_bonnet() {
    run(|| {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        let model = Car::new("lac").unwrap();
        let route = Route::new(crate::route::DONINGTON).unwrap();
        let mut car = Runtime::load(root, &route, &model, "slot_00", 200679).unwrap();
        let geometry = car.prepare_body_geometry(root, &table).unwrap();
        *car.parts.states.get_mut("bonnet").unwrap() = State::Loose;
        car.parts.pending_loose.push("bonnet");
        car.add_loose_wheels([false; 4]).unwrap();
        let turn = |car: &Runtime| state(car, "bonnet", [1., 0., 0.]).1.abs();
        for _ in 0..60 {
            car.tick_with_body_geometry(Controls { handbrake: true, ..Controls::default() }, &geometry).unwrap();
        }
        assert!(turn(&car) < 0.05, "standing: {}", turn(&car));
        let (mut open, mut fast) = (Vec::new(), 0f32);
        for _ in 0..500 {
            car.tick_with_body_geometry(Controls { throttle: 1., ..Controls::default() }, &geometry).unwrap();
            let speed = car.velocity().iter().map(|v| v * v).sum::<f32>().sqrt();
            // Stop at the first corner's wall.
            if speed < fast - 1. {
                break;
            }
            fast = fast.max(speed);
            if speed > 22. {
                open.push(turn(&car));
            }
        }
        let settled = open.get(60..).unwrap_or_default();
        eprintln!("fastest {fast} m/s, {} ticks above 22 m/s, turn {:?}", open.len(), settled.iter().step_by(20).collect::<Vec<_>>());
        assert!(settled.len() > 30);
        assert!(settled.iter().all(|t| (0.4..0.65).contains(t)));
        assert!(settled.windows(2).all(|w| (w[1] - w[0]).abs() < 0.02), "it trembles");
    });
}

/// Row 894: every car's boot is counterweighted (9D9F80), so it balances close
/// to its hinge. The wind holds it at its open stop without trembling, and it
/// comes off in place. With its mass in its middle it turned back at the stop
/// by more than 0.23 degrees 6 (lac) to 17 times (911, b05) a second.
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
fn a_loose_boot_lid_rests_at_its_stop() {
    run(|| {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        // A long, smooth start straight: elsewhere the b05 soon meets a kerb.
        let route = Route::new(crate::route::MILAN).unwrap();
        for name in ["lac", "911", "b05"] {
            let mut car = Runtime::load(root, &route, &Car::new(name).unwrap(), "slot_00", 200679).unwrap();
            let geometry = car.prepare_body_geometry(root, &table).unwrap();
            assert!(car.loose_parts.boot_counterweighted, "{name}");
            *car.parts.states.get_mut("boot").unwrap() = State::Loose;
            car.parts.pending_loose.push("boot");
            car.add_loose_wheels([false; 4]).unwrap();
            let link = car.props.as_ref().unwrap().hanging(0, "boot").unwrap().clone();
            // The mass centre against the middle of the box, from the hinge.
            let (lo, hi) = car.panel_nodes.as_ref().unwrap().nodes["boot"].local;
            let arm = (0..3).map(|k| ((lo[k] + hi[k]) * 0.5).powi(2)).sum::<f32>().sqrt();
            let joint = &car.state.world.groups.joints[link.hinge.unwrap().joint].joint;
            let lever = vec3(&joint.words, 0xa0).iter().map(|v| v * v).sum::<f32>().sqrt();
            assert!((lever - 0.05 * arm).abs() < 1e-3, "{name}: {lever} of {arm}");
            let (mut turns, mut fast) = (Vec::new(), 0f32);
            for _ in 0..500 {
                car.tick_with_body_geometry(Controls { throttle: 1., ..Controls::default() }, &geometry).unwrap();
                let speed = car.velocity().iter().map(|v| v * v).sum::<f32>().sqrt();
                // Stop at the first corner's wall.
                if speed < fast - 1. {
                    break;
                }
                fast = fast.max(speed);
                if speed > 30. {
                    turns.push(state(&car, "boot", [1., 0., 0.]).1);
                }
            }
            let settled = turns.get(40..).unwrap_or_default();
            assert!(settled.len() > 60, "{name}: {}", settled.len());
            // Turns back of more than 0.23 degrees.
            let (mut back, mut end, mut way) = (0, settled[0], 0f32);
            for &t in settled {
                if (t - end) * way >= 0. {
                    (end, way) = (t, if way == 0. { t - end } else { way });
                } else if (t - end).abs() > 0.004 {
                    (back, end, way) = (back + 1, t, -way);
                }
            }
            let rate = back as f32 / (settled.len() as f32 * DELTA);
            let steps = settled.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>();
            let rms = (steps / settled.len() as f32).sqrt();
            let mean = settled.iter().sum::<f32>() / settled.len() as f32;
            eprintln!("boot {name}: {} ticks, to {fast:.1} m/s, turn {mean:.4}, {rate:.1} turns back a second, step {rms:.5}", settled.len());
            assert!(rate < 2. && rms < 0.002, "{name} trembles: {rate} a second, {rms}");
            // It comes off where it hangs.
            let middle = |car: &Runtime| -> [f32; 3] {
                let props = car.props.as_ref().unwrap();
                let w = props.wheels.iter().find(|w| w.panel == Some("boot")).unwrap();
                let frame = w.frame(&car.state.world.groups.bodies).unwrap();
                let (lo, hi) = car.panel_nodes.as_ref().unwrap().bounds["boot"];
                std::array::from_fn(|c| {
                    (0..3).map(|k| (lo[k] + hi[k]) * 0.5 * frame[k][c]).sum::<f32>() + frame[3][c]
                })
            };
            let at = middle(&car);
            car.state.world.groups.joints[link.hinge.unwrap().joint].joint.words[0x48 / 4] |= 1;
            car.tick_with_body_geometry(Controls::default(), &geometry).unwrap();
            assert_eq!(car.parts().state("boot"), Some(State::Detached), "{name}");
            let now = middle(&car);
            let moved = (0..3).map(|k| (now[k] - at[k]).powi(2)).sum::<f32>().sqrt();
            assert!(moved < fast * DELTA + 0.1, "{name}: it jumped {moved} m");
        }
    });
}

/// A rear bumper that hangs from one end is kept off the road by its lower
/// line (9D7FE0), as in the recorded original: it stays on its hinge, short of
/// its stop, and turns by small steps.
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
fn a_hanging_bumper_rides_on_the_road_calmly() {
    run(|| {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        let model = Car::new("lac").unwrap();
        let route = Route::new(crate::route::DONINGTON).unwrap();
        let mut car = Runtime::load(root, &route, &model, "slot_00", 200679).unwrap();
        let geometry = car.prepare_body_geometry(root, &table).unwrap();
        *car.parts.states.get_mut("bumper_bm").unwrap() = State::Loose;
        car.parts.pending_loose.push("bumper_bm");
        car.add_loose_wheels([false; 4]).unwrap();
        let part = car.props.as_ref().unwrap().hanging(0, "bumper_bm").unwrap();
        let (body, ground) = (part.body, part.hinge.unwrap().ground.unwrap());
        assert!(!car.props.as_ref().unwrap().colliding().contains(&body), "a hanging part collides");
        let axis = if car.parts.bumper_left { [0., -0.707, 0.707] } else { [0., 0.707, -0.707] };
        let (mut turns, mut fast, mut beside, mut deep) = (Vec::new(), 0f32, 0f32, 0f32);
        let mut rides = 0;
        for _ in 0..500 {
            car.tick_with_body_geometry(Controls { throttle: 1., ..Controls::default() }, &geometry).unwrap();
            let speed = car.velocity().iter().map(|v| v * v).sum::<f32>().sqrt();
            // Stop at the first corner's wall.
            if speed < fast - 1. {
                break;
            }
            fast = fast.max(speed);
            // Row 681: where it is kept above the road it reports its slide
            // to the effects; its body stays without an impulse, so the
            // sounds play no impact (docs/AUDIO_RESEARCH.md §59).
            let props = car.props.as_ref().unwrap();
            let words = &car.state.world.groups.bodies[body];
            assert_eq!(words[0x40c / 4] & 0xff, 0);
            if let [ride] = props.rides[..] {
                rides += 1;
                let size = |v: [f32; 3]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
                let slide = size(ride.velocity);
                assert_eq!((ride.car, ride.part), (0, "bumper_bm"));
                assert!(ride.normal[1] > 0.9 && ride.on != crate::contact_effects::Surface::Code([0; 4]), "{ride:?}");
                assert!((slide - speed).abs() < 3. + 0.2 * speed, "{slide} at {speed}");
            }
            if speed > 22. {
                let (_, angle, off) = state(&car, "bumper_bm", axis);
                turns.push(angle);
                beside = beside.max(off);
                let pose = crate::dynamic_props::body_pose(&car.state.world.groups.bodies[body]);
                let end = ground.lines()[0][1];
                let p: [f32; 3] =
                    std::array::from_fn(|c| (0..3).map(|k| end[k] * pose[k][c]).sum::<f32>() + pose[3][c]);
                deep = deep.max(car.ground_below(p).map_or(0., |road| road - p[1]));
            }
        }
        let steps: Vec<f32> = turns.windows(2).map(|w| w[1] - w[0]).collect();
        // Reversals of steps above 0.23 degrees; the original has 0.3 to 0.8.
        let back = steps.windows(2).filter(|s| s[0] * s[1] < 0. && s[0].abs().min(s[1].abs()) > 0.004).count();
        let rate = back as f32 / (steps.len() as f32 * 0.016);
        let rms = (steps.iter().map(|s| s * s).sum::<f32>() / steps.len() as f32).sqrt();
        let mean = turns.iter().sum::<f32>() / turns.len() as f32;
        eprintln!("bumper: {} ticks, {rate:.1} reversals a second, step {rms:.4}, turn {mean:.3}, beside {beside:.3}, deep {deep:.3}", steps.len());
        assert!(steps.len() > 200);
        assert!(rides > 100, "it reports {rides} slides");
        assert!(rate < 1.5 && rms < 0.006, "it trembles");
        assert!(beside < 0.06, "it leaves its hinge");
        assert!((0.05..0.35).contains(&mean.abs()), "it does not rest on the road");
        assert!(deep < 0.03, "it is under the road");
    });
}

/// A hanging bumper swung out is turned back by the wall sheet, a prop of the
/// route and a lost wheel in its way, and by nothing else (row 680).
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
fn a_hanging_part_does_not_pass_through_walls_props_and_debris() {
    use crate::contact_effects::Surface;
    use crate::dynamic_props::body_centre;
    run(|| {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        let model = Car::new("lac").unwrap();
        let route = Route::new(crate::route::DONINGTON).unwrap();
        let mut car = Runtime::load(root, &route, &model, "slot_00", 200679).unwrap();
        let geometry = car.prepare_body_geometry(root, &table).unwrap();
        *car.parts.states.get_mut("bumper_bm").unwrap() = State::Loose;
        car.parts.pending_loose.push("bumper_bm");
        car.add_loose_wheels([true, false, false, false]).unwrap();
        // The bodies get their poses in the first steps.
        for _ in 0..60 {
            car.tick_with_body_geometry(Controls::default(), &geometry).unwrap();
        }
        let props = car.props.as_mut().unwrap();
        let part = props.hanging(0, "bumper_bm").unwrap();
        let (part, ground) = (part.body, part.hinge.unwrap().ground.unwrap());
        let wheel = props.wheels.iter().find(|w| w.hinge.is_none()).unwrap().body;
        let track = &car.track;
        let groups = &mut car.state.world.groups;
        let [from, to] = ground.lines()[0];
        let at = |m: &[[f32; 4]; 4], p: [f32; 3]| -> [f32; 4] {
            std::array::from_fn(|c| if c == 3 { 1. } else { (0..3).map(|k| p[k] * m[k][c]).sum::<f32>() + m[3][c] })
        };
        let line = |body: &_| (at(&body_centre(body), from), at(&body_centre(body), to));
        let gap = |a: [f32; 4], b: [f32; 4]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt();
        // Swing it 0.9 rad about its hinge end, to the back.
        let rest = body_centre(&groups.bodies[part]);
        let home = at(&rest, to);
        let (end, swung) = [0.9f32, -0.9]
            .map(|angle| {
                let turn = grid_world::pose::rotation([0., 1., 0., 0.], angle).unwrap();
                let hinge = at(&rest, from);
                let mut pose: [[f32; 4]; 4] = std::array::from_fn(|r| {
                    std::array::from_fn(|c| (0..3).map(|k| rest[r][k] * turn[k][c]).sum())
                });
                pose[3] = [0., 0., 0., 1.];
                let arm = at(&pose, from);
                pose[3] = std::array::from_fn(|k| if k == 3 { 1. } else { hinge[k] - arm[k] });
                let back: f32 = (0..3).map(|k| (at(&pose, to)[k] - home[k]) * body_centre(&groups.bodies[0])[2][k]).sum();
                (back, pose)
            })
            .into_iter()
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap();
        assert!(end < -0.5, "it does not reach behind the car: {end}");
        let away = gap(body_centre(&groups.bodies[0])[3], swung[3]);
        assert!(away < 4., "the swung bumper lies {away} m from the car");
        grid_world::phantom_post::place(&mut groups.bodies[part], swung).unwrap();
        let start = (groups.bodies[0], groups.bodies[part]);
        let (a, b) = line(&start.1);
        let middle: [f32; 4] = std::array::from_fn(|k| (a[k] + b[k]) * 0.5);
        let boundary = crate::cqtc_geometry::Geometry::read(
            &read(root, &route.file("boundarylines.cqtc"), 1 << 26).unwrap(),
        )
        .unwrap();
        // The middle of the line goes to a place of each kind, high above the
        // road for the wheel and for nothing at all.
        let walls: Vec<[f32; 3]> = (boundary.triangles.iter())
            .map(|t| std::array::from_fn(|k| t.iter().map(|&v| boundary.positions[v as usize][k]).sum::<f32>() / 3.))
            .collect();
        let shapes = track.props().unwrap();
        let boxes: Vec<[f32; 3]> = (shapes.boxes.iter().zip(shapes.enabled.iter()))
            .filter(|(_, on)| **on)
            .map(|(b, _)| std::array::from_fn(|k| (b.bounds[k] + b.bounds[k + 3]) * 0.5))
            .collect();
        let above: [f32; 3] = std::array::from_fn(|k| middle[k] + if k == 1 { 50. } else { 0. });
        for (what, places) in [("nothing", vec![above]), ("wheel", vec![above]), ("wall", walls), ("prop", boxes)] {
            let mut found = 0;
            for place in places {
                let mut hung = body_centre(&start.1);
                for k in 0..3 {
                    hung[3][k] += place[k] - middle[k];
                }
                // Only places where the road is out of reach.
                if track.cut(at(&hung, from), at(&hung, to)).unwrap().is_some() {
                    continue;
                }
                grid_world::phantom_post::place(&mut groups.bodies[part], hung).unwrap();
                // The car's two poses, its centre's and its own.
                for o in [0x1c0, 0x200] {
                    for k in 0..3 {
                        let at = f32::from_bits(start.0[o / 4 + k]) + place[k] - middle[k];
                        groups.bodies[0][o / 4 + k] = at.to_bits();
                    }
                }
                let mut away = body_centre(&groups.bodies[wheel]);
                away[3] = [place[0], place[1] + if what == "wheel" { 0. } else { 500. }, place[2], 1.];
                grid_world::phantom_post::place(&mut groups.bodies[wheel], away).unwrap();
                // Only an awake part that moves reports what it met.
                groups.bodies[part][0x400 / 4] = 0;
                groups.bodies[part][0x220 / 4] = 1f32.to_bits();
                let (_, out) = line(&groups.bodies[part]);
                props.rest_on_road(&mut groups.bodies, &mut groups.joints, 0, track).unwrap();
                let (_, now) = line(&groups.bodies[part]);
                if what == "nothing" {
                    assert!(props.rides.is_empty() && gap(out, now) < 1e-5, "it met {:?}", props.rides);
                    found += 1;
                    continue;
                }
                let [ride] = props.rides[..] else {
                    // A sheet triangle along the line is passed by.
                    assert_eq!(what, "wall");
                    continue;
                };
                found += 1;
                let on = ride.on;
                match what {
                    "wheel" => assert_eq!(on, Surface::Named("CAR_TYRE")),
                    _ => assert!(matches!(on, Surface::Code(c) if c != [0; 4]), "{what}: {on:?}"),
                }
                let home: [f32; 4] = std::array::from_fn(|k| home[k] + if k == 3 { 0. } else { place[k] - middle[k] });
                assert!(gap(now, home) < gap(out, home) - 0.1, "{what}: it stays at {} m", gap(now, home));
                // At most to its place on the car, from which it hung a little
                // the other way.
                assert!(gap(now, out) <= gap(out, home) + 0.4, "{what}: it jumps {} m", gap(now, out));
            }
            println!("{what}: {found}");
            assert!(found >= if matches!(what, "nothing" | "wheel") { 1 } else { 20 }, "{what}: {found}");
        }
    });
}

/// A car put back on the road takes its loose parts along.
#[test]
#[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
fn a_replaced_car_keeps_its_loose_parts() {
    run(|| {
        let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
        let root = Path::new(&root);
        let table = grid_formats::game_fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
        let model = Car::new("lac").unwrap();
        let route = Route::new(crate::route::DONINGTON).unwrap();
        let mut car = Runtime::load(root, &route, &model, "slot_00", 200679).unwrap();
        let geometry = car.prepare_body_geometry(root, &table).unwrap();
        for part in ["bonnet", "boot"] {
            *car.parts.states.get_mut(part).unwrap() = State::Loose;
            car.parts.pending_loose.push(part);
        }
        car.add_loose_wheels([false; 4]).unwrap();
        for _ in 0..120 {
            car.tick_with_body_geometry(Controls { throttle: 1., ..Controls::default() }, &geometry).unwrap();
        }
        let p = car.pose();
        car.place_at_rest([p[12] + p[8] * 5., p[13], p[14] + p[10] * 5.], [-p[8], 0., -p[10]]).unwrap();
        for part in ["bonnet", "boot"] {
            let (gap, ..) = state(&car, part, [1., 0., 0.]);
            assert!(gap < 0.05, "{part}: {gap}");
        }
        for _ in 0..60 {
            car.tick_with_body_geometry(Controls::default(), &geometry).unwrap();
        }
        assert!(state(&car, "bonnet", [1., 0., 0.]).0 < 0.05);
    });
}
