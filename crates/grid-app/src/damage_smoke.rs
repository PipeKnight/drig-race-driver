//! Smoke and steam of a damaged engine, radiator or turbo (docs/DAMAGE_SMOKE.md):
//! `grid_tools::damage_smoke` says how much each part of each car gives off,
//! live and in replays, and `effect_systems` moves and draws it.
//! Presentation only: it reads the damage and never writes it.
use bevy::prelude::*;
use grid_formats::{pssg, scene};
use grid_tools::damage_smoke::{Config, ENGINE, Levels, PARTS, RADIATOR, TURBO, has_turbo};
use std::path::Path;

use crate::{
    effect_systems::{self, EffectSystems, Frame, Start, User},
    engine_sound::Listening,
    ground_effect_assets as assets,
    replay::frame::Effects,
    scene_load::{Field, LowLod},
};

/// The nodes `vehiclepfxconfig.xml` names, kept from each car's high package.
const NODES: [&str; 2] = ["x0_engine", "x0_exhaust"];

/// The nodes of a car's high package that its damaged parts smoke from: joints
/// of the body's parts, each in the middle of its part.
pub(crate) fn nodes(tree: &pssg::Tree<'_>) -> Vec<(&'static str, Mat4)> {
    (0..tree.nodes.len())
        .filter(|&i| matches!(tree.name(i), b"NODE" | b"MATRIXPALETTEJOINTNODE"))
        .filter_map(|i| {
            let id = tree.string(i, b"id").ok()?;
            let name = NODES.into_iter().find(|n| n.as_bytes() == id)?;
            Some((name, Mat4::from_cols_array(&scene::node_matrix(tree, i).ok()?)))
        })
        .collect()
}

#[derive(Resource)]
pub(crate) struct DamageSmoke {
    config: Config,
    car_model: Vec<usize>,
    /// Each model's nodes in the frame its cars are drawn in.
    nodes: Vec<Vec<(&'static str, Mat4)>>,
    /// `tunePfx.xml` ignoreDist: a car farther away gives off nothing.
    ignore_distance: f32,
    /// By car: the running system of each part, last the engine's without its
    /// bonnet (+690, +694).
    held: Vec<[Option<u64>; PARTS.len() + 1]>,
    /// `GRID_DAMAGE_SMOKE` (developer builds): levels shown instead of the
    /// cars' own, by car.
    forced: Vec<(usize, Levels)>,
}

fn effect_names(config: &Config) -> Vec<&str> {
    config.sources.iter().chain([&config.bonnet_off]).map(|s| s.effect.as_str()).collect()
}

pub(crate) fn install(
    app: &mut App,
    root: &Path,
    field: &Field,
    lods: &[LowLod],
) -> Result<(), Box<dyn std::error::Error>> {
    let config = Config::load(root)?;
    let ignore_distance = grid_tools::tyre_smoke::read_xml(&root.join("effects/tunePfx.xml"))?
        .child("effect_tweak")
        .and_then(|t| t.attr("ignoreDist"))
        .ok_or("tunePfx without ignoreDist")?
        .trim()
        .parse()?;
    effect_systems::add(app, root, &effect_names(&config))?;
    let nodes: Vec<_> = lods.iter().map(|l| l.smoke_nodes.clone()).collect();
    let with = |name| nodes.iter().flatten().filter(|n| n.0 == name).count();
    println!(
        "damage_smoke enabled=true models={} engine_nodes={} exhaust_nodes={}",
        nodes.len(),
        with(NODES[0]),
        with(NODES[1]),
    );
    app.insert_resource(DamageSmoke {
        config,
        car_model: field.car_model.clone(),
        nodes,
        ignore_distance,
        held: Vec::new(),
        forced: crate::dev::var_os("GRID_DAMAGE_SMOKE")
            .map_or_else(Vec::new, |v| forced(&v.to_string_lossy())),
    })
    .add_systems(
        Update,
        update
            .after(super::replay::control)
            .after(super::drive_present)
            .after(assets::validation_camera)
            .before(effect_systems::present),
    );
    Ok(())
}

/// `CAR,ENGINE,RADIATOR,TURBO` entries, separated by semicolons.
fn forced(text: &str) -> Vec<(usize, Levels)> {
    text.split(';')
        .filter_map(|entry| {
            let v: Vec<f32> = entry.split(',').map_while(|x| x.trim().parse().ok()).collect();
            let [car, engine, radiator, turbo] = v[..] else { return None };
            Some((car as usize, Levels { engine, radiator, turbo, speed: 0. }))
        })
        .collect()
}

/// The levels of a replayed car.
fn replayed(e: &Effects, turbo: bool) -> Levels {
    let of63 = |v: u8| f32::from(v) / 63.;
    Levels {
        engine: e.damage.engine,
        radiator: of63(e.radiator_damage),
        turbo: if turbo { of63(e.turbo_damage) } else { 0. },
        speed: e.speed,
    }
}

impl DamageSmoke {
    /// 0x63F080 for one car: start, steer or stop each part's system.
    /// `velocity` is None for a car that is not there or too far away.
    fn car(&mut self, effects: &mut EffectSystems, car: usize, velocity: Option<Vec3>, levels: &Levels, bonnet_off: bool) {
        if self.held.len() <= car {
            self.held.resize(car + 1, default());
        }
        for part in [ENGINE, TURBO, RADIATOR] {
            // The engine without its bonnet is another system.
            let mut slot = part;
            if part == ENGINE {
                let other;
                (slot, other) = if bonnet_off { (PARTS.len(), part) } else { (part, PARTS.len()) };
                if let Some(id) = self.held[car][other].take() {
                    effects.stop(id);
                }
            }
            let shown = velocity.and_then(|velocity| {
                let (source, rate) = self.config.smoking(part, levels, bonnet_off)?;
                let nodes = self.nodes.get(*self.car_model.get(car)?)?;
                let (_, node) = nodes.iter().find(|(n, _)| *n == source.node)?;
                Some((source, rate, node, velocity))
            });
            let held = &mut self.held[car][slot];
            let Some((source, rate, node, velocity)) = shown else {
                if let Some(id) = held.take() {
                    effects.stop(id);
                }
                continue;
            };
            // None too once a new race or a replay has cleared it.
            if let Some(running) = held.and_then(|id| effects.get_mut(id)) {
                (running.rate, running.velocity) = (Some(rate), velocity);
                continue;
            }
            let (_, turn, place) = node.to_scale_rotation_translation();
            *held = effects.start(Start {
                user: User::Damage,
                effect: &source.effect,
                frame: Frame::Car(car),
                place,
                turn,
                velocity,
                strength: 1.,
                rate: Some(rate),
                lasts: true,
            });
        }
    }
}

/// One frame: what every car's parts give off.
fn update(
    mut smoke: ResMut<DamageSmoke>,
    mut effects: ResMut<EffectSystems>,
    driving: Res<super::Driving>,
    listening: Listening,
    parts: Option<Res<super::damage_parts::DamageParts>>,
    camera: Query<&GlobalTransform, With<super::ViewerCamera>>,
) {
    let Ok(camera) = camera.single() else { return };
    let eye = camera.translation();
    let recorded = listening.replayed().map(|(cars, _)| cars);
    for car in 0..smoke.car_model.len() {
        let runtime = match car {
            0 => Some(&driving.runtime),
            k => driving.opponents.as_ref().and_then(|o| o.multi.cars.get(k)),
        };
        let Some(runtime) = runtime else { continue };
        let words = &runtime.state.car.owner.vehicle;
        let shown = match recorded {
            Some(cars) => cars.get(car).map(|c| (replayed(&c.effects, has_turbo(words)), c.drawn_pose(), c.velocity)),
            None => driving.shown_pose(car).map(|pose| (Levels::vehicle(words), pose, Vec4::from(runtime.velocity()).truncate())),
        };
        let mut levels = shown.map_or_else(Levels::default, |s| s.0);
        if let Some((_, l)) = smoke.forced.iter().find(|(c, _)| *c == car) {
            levels = Levels { speed: levels.speed, ..*l };
        }
        let near = |pose: &Mat4| pose.w_axis.truncate().distance(eye) < smoke.ignore_distance;
        let velocity = shown.filter(|(_, pose, _)| near(pose)).map(|s| s.2);
        let bonnet_off = parts.as_ref().is_some_and(|p| p.detached(car, "bonnet"));
        smoke.car(&mut effects, car, velocity, &levels, bonnet_off);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recorded_level_keeps_its_part_and_a_car_without_a_turbo_none() {
        let mut e = Effects { speed: 3., turbo_damage: 63, radiator_damage: 21, ..default() };
        e.damage.engine = 1.;
        let l = replayed(&e, true);
        assert_eq!((l.engine, l.turbo, l.speed), (1., 1., 3.));
        assert!((l.radiator - 1. / 3.).abs() < 1e-6);
        assert_eq!(replayed(&e, false).turbo, 0.);
    }

    #[test]
    fn forced_levels_name_their_car() {
        let f = forced("0,1,0.5,0; 3,0,0.2,1;bad;4,1");
        assert_eq!(f.len(), 2);
        assert_eq!(f[1], (3, Levels { engine: 0., radiator: 0.2, turbo: 1., speed: 0. }));
    }

    #[test]
    #[ignore = "needs the local GRID installation"]
    fn a_damaged_car_smokes_from_its_engine_and_a_far_or_whole_one_does_not() {
        let root: std::path::PathBuf = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required").into();
        let config = Config::load(&root).unwrap();
        let mut effects = EffectSystems::of(&root, &effect_names(&config));
        let node = Mat4::from_translation(Vec3::new(0., 0.6, 1.5));
        let mut smoke = DamageSmoke {
            config,
            car_model: vec![0, 1],
            nodes: vec![vec![(NODES[0], node)], Vec::new()],
            ignore_distance: 400.,
            held: Vec::new(),
            forced: Vec::new(),
        };
        let at = Some(Vec3::ZERO);
        let pose = |_| Some(Mat4::from_translation(Vec3::X * 10.));
        let hurt = Levels { engine: 1., radiator: 0.5, turbo: 1., speed: 0. };
        smoke.car(&mut effects, 0, at, &Levels { engine: 0.99, radiator: 0.2, ..default() }, false);
        smoke.car(&mut effects, 0, None, &hurt, false);
        // The second model has no such node, the first no exhaust node.
        smoke.car(&mut effects, 1, at, &hurt, false);
        assert!(effects.is_empty());
        let mut most = 0;
        for _ in 0..180 {
            smoke.car(&mut effects, 0, at, &hurt, false);
            effects.step(1. / 60., pose);
            most = most.max(effects.particles().count());
        }
        assert_eq!(effects.names(), ["V_Engine", "V_Radiator"]);
        // 10 a second for 1 s and twice 40 a second for 0.4 and 0.14 s, and the burst.
        assert!((25..60).contains(&most), "{most}");
        for p in effects.particles() {
            assert!(p.position.distance(Vec3::new(10., 0.6, 1.5)) < 2.5, "{p:?}");
        }
        // At 7 m/s nothing new comes, but the systems go on.
        for _ in 0..120 {
            smoke.car(&mut effects, 0, at, &Levels { speed: 7., ..hurt }, false);
            effects.step(1. / 60., pose);
        }
        assert_eq!((effects.names().len(), effects.particles().count()), (2, 0));
        // Its bonnet gone, the engine's smoke starts anew, with its burst.
        smoke.car(&mut effects, 0, at, &hurt, true);
        effects.step(1. / 60., pose);
        assert!(effects.particles().count() >= 12);
        // What someone else cleared starts again; then all of it ends.
        effects.clear(User::Damage);
        smoke.car(&mut effects, 0, at, &hurt, true);
        assert_eq!(effects.names().len(), 2);
        smoke.car(&mut effects, 0, at, &Levels::default(), true);
        (0..90).for_each(|_| effects.step(1. / 60., pose));
        assert!(effects.is_empty());
    }

    #[test]
    #[ignore = "needs the local GRID installation"]
    fn the_shipped_cars_have_their_engine_node_inside_the_body() {
        let root: std::path::PathBuf = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required").into();
        let (mut cars, mut without, mut exhausts, mut central) = (0, Vec::new(), Vec::new(), Vec::new());
        for entry in std::fs::read_dir(root.join("cars")).unwrap() {
            let Ok(car) = grid_tools::car::Car::new(&entry.unwrap().file_name().to_string_lossy()) else { continue };
            let Ok(bytes) = super::super::read(&root.join(car.file("_highLOD.pssg"))) else { continue };
            cars += 1;
            let nodes = nodes(&pssg::read_tree(&bytes).unwrap());
            if !nodes.iter().any(|n| n.0 == NODES[0]) {
                without.push(car.stem().to_owned());
            }
            for (name, m) in nodes {
                let p = m.w_axis;
                println!("{} {name} {p} up={}", car.stem(), m.y_axis);
                assert!(p.x.abs() < 1. && (-0.02..1.5).contains(&p.y) && p.z.abs() < 3., "{} {name} {p}", car.stem());
                assert!(m.y_axis.y > 0.9, "{} {name} {m}", car.stem());
                if p.truncate().length() < 0.05 {
                    central.push(car.stem().to_owned());
                }
                if name == NODES[1] {
                    exhausts.push(car.stem().to_owned());
                }
            }
        }
        without.sort();
        exhausts.sort();
        central.sort();
        // Shipped so: these smoke from under the middle of the car.
        assert_eq!(central, ["390", "cre", "gtr", "lc7", "ply"]);
        assert_eq!((&without[..], &exhausts[..]), (&["ccg", "imp", "tra"].map(String::from)[..], &["r10", "sky"].map(String::from)[..]));
        println!("cars={cars} without_engine_node={without:?} exhaust_node={exhausts:?}");
        assert_eq!(cars, 44);
    }
}
