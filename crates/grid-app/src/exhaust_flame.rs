//! Flames at the exhausts when the engine backfires or its limiter cuts in:
//! the original's `V_Exhaust` particle system (634C70, docs/AUDIO_RESEARCH.md
//! §58). `grid_tools::exhaust_flame` decides when; this module draws them at
//! the car's exhaust nodes, live and in replays, whether or not sound plays.
use bevy::prelude::*;
use grid_formats::{binxml, kickup, pssg, scene};
use grid_tools::{
    engine_audio_continuous::Bank,
    exhaust_flame::{Engine, Trigger},
    loose_parts::EXHAUSTS,
    source_vehicle::DELTA,
};
use std::{path::Path, sync::Arc};

use crate::{
    engine_sound::{self, Listening},
    ground_effect_assets as assets,
    mesh_stream::{MeshStream, Quad, QuadMesh},
    particles::{Look, Particle, Store},
    scene_load::{Field, LowLod},
    wheel_debris::Random,
};

const SYSTEM: &str = "V_Exhaust";
/// `effects/tunePfx.xml` ignoreDist: no flame starts farther from the camera.
/// The original shortens it while many particles live; the port does not.
const IGNORE_DISTANCE: f32 = 400.;
/// The original's effect slots (8A98B0).
const FLAME_LIMIT: usize = 80;
/// The longest step of the particles: a slower frame shows them slower.
const LONGEST_STEP: f32 = 0.1;

/// The exhaust emitter nodes of a car's high package: index into
/// [`EXHAUSTS`] and model matrix. Every exhaust has one or two.
pub(crate) fn nodes(tree: &pssg::Tree<'_>) -> Vec<(usize, Mat4)> {
    (0..tree.nodes.len())
        .filter(|&i| tree.name(i) == b"NODE")
        .filter_map(|i| {
            let part = exhaust(tree.string(i, b"id").ok()?)?;
            Some((
                part,
                Mat4::from_cols_array(&scene::node_matrix(tree, i).ok()?),
            ))
        })
        .collect()
}

/// The exhaust an emitter node belongs to: `x0_exhaust_bl_emmitter2` (the
/// original's spelling), some cars without the level prefix.
fn exhaust(name: &[u8]) -> Option<usize> {
    let name = std::str::from_utf8(name).ok()?;
    let name = name.strip_prefix("x0_").unwrap_or(name);
    let part = name
        .strip_suffix("_emmitter")
        .or_else(|| name.strip_suffix("_emmitter2"))?;
    EXHAUSTS.iter().position(|&e| e == part)
}

/// What the triggers need of each field model's engine bank, kept when the
/// race audio loads the banks. A model without a bank shows no flames.
#[derive(Resource)]
pub(crate) struct Engines(Vec<Option<Arc<Engine>>>);
impl Engines {
    pub(crate) fn of(banks: &[Option<Arc<Bank>>]) -> Self {
        Self(
            banks
                .iter()
                .map(|b| b.as_ref().map(|b| Arc::new(Engine::of(b))))
                .collect(),
        )
    }
}

/// One birth of the system with its emitter.
struct Spec {
    look: Look,
    height: [f32; 2],
    /// The quad's height axis follows the particle's direction.
    aligned: bool,
    /// Frames per second, and whether they start over.
    cycle: Option<(f32, bool)>,
    cumulative: Vec<f32>,
    start: f32,
    end: f32,
    burst: u32,
    rate: f32,
    life: f32,
    life_variance: f32,
    speed: f32,
    speed_variation: f32,
    divergence: f32,
    /// The birth in the exhaust node's frame.
    frame: Mat4,
    scale_variance: f32,
    rotation: [f32; 2],
    spin: f32,
}

struct Loaded {
    specs: Vec<Spec>,
    textures: Vec<(String, Vec<u8>)>,
}

fn load(root: &Path) -> Result<Loaded, Box<dyn std::error::Error>> {
    let bytes = super::read(&root.join("effects/particle_systems/V_Exhaust.xml"))?;
    let (emitters, systems) = kickup::read_systems(&binxml::read(&bytes)?)?;
    let system = systems
        .iter()
        .find(|s| s.name == SYSTEM)
        .ok_or("system V_Exhaust absent")?;
    let mut names: Vec<String> = Vec::new();
    let mut specs = Vec::new();
    for birth in &system.births {
        let e = emitters
            .iter()
            .find(|e| e.id == birth.emitter)
            .ok_or_else(|| format!("V_Exhaust emitter {} absent", birth.emitter))?;
        // The original's additive groups (`effects/config.xml`: pfx_additive).
        if !matches!(e.particle_type.as_str(), "sparks" | "basicAdditive") {
            warn!(
                "V_Exhaust emitter {} of type {} is not drawn",
                e.name, e.particle_type
            );
            continue;
        }
        let slot = names
            .iter()
            .position(|n| *n == e.texture)
            .unwrap_or_else(|| {
                names.push(e.texture.clone());
                names.len() - 1
            });
        let mut total = 0.;
        let cumulative = e
            .weights
            .iter()
            .map(|w| {
                total += w;
                total
            })
            .collect();
        let [x, y, z] = birth.orientation.map(f32::to_radians);
        specs.push(Spec {
            look: Look {
                slot,
                frames: e.frames.max(1),
                columns: e.columns.max(1),
                rows: e.rows.max(1),
                width: e.width,
                scale_type: e.scale_type,
                growth: e.growth,
                alpha: e.alpha,
                in_time: e.in_time,
                out_time: e.out_time,
                colour: e.colour,
                // The system has no gravity, and its particles do not collide.
                gravity: 0.,
                drag: 0.003 * 0.01 * e.drag * e.drag_range,
                bounce: None,
            },
            height: e.height,
            aligned: e.billboarding == "OrientationAligned",
            cycle: e.cycle.map(|rate| (rate, e.cycle_loops)),
            cumulative,
            start: birth.start,
            end: birth.end,
            burst: e.burst,
            rate: e.rate,
            life: e.life,
            life_variance: e.life_variance / 100.,
            speed: e.speed,
            speed_variation: e.speed_variation,
            divergence: e.divergence.to_radians(),
            frame: Mat4::from_rotation_translation(
                Quat::from_euler(EulerRot::XYZ, x, y, z),
                Vec3::from_array(birth.position),
            ),
            scale_variance: if e.scale_type == 0 {
                e.scale_variance
            } else {
                0.
            },
            rotation: [e.initial_rotation, e.initial_rotation_variance].map(f32::to_radians),
            spin: e.spin_variance.to_radians(),
        });
    }
    let ids: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut found = assets::package(root, "effects/textures/pfx_textures.pssg", &ids)?;
    let textures = names
        .into_iter()
        .map(|name| {
            let dds = found
                .remove(&name)
                .ok_or_else(|| format!("exhaust texture {name} absent"))?;
            Ok((name, dds))
        })
        .collect::<Result<_, String>>()?;
    Ok(Loaded { specs, textures })
}

/// One emitter of a running flame.
#[derive(Default)]
struct Source {
    /// Whether the first update, with its burst, has run.
    begun: bool,
    /// Fractional particles and texture frames.
    carry: f32,
    frames: f32,
    /// Positions and velocities in the exhaust node's frame: the emitters are
    /// `emitterRelative`, so their particles move with the car.
    particles: Vec<Particle>,
}

/// One start of the system at one exhaust node.
struct Flame {
    car: usize,
    node: usize,
    age: f32,
    sources: Vec<Source>,
}

impl Flame {
    fn new(car: usize, node: usize, specs: &[Spec]) -> Self {
        Self {
            car,
            node,
            age: 0.,
            sources: specs.iter().map(|_| Source::default()).collect(),
        }
    }

    /// One update of `dt` seconds; false once nothing is left to come.
    fn step(&mut self, specs: &[Spec], dt: f32, random: &mut Random) -> bool {
        self.age += dt;
        let mut alive = false;
        for (source, spec) in self.sources.iter_mut().zip(specs) {
            let advance = spec.cycle.map_or(0, |(rate, _)| {
                source.frames += rate * dt;
                let whole = source.frames.floor();
                source.frames -= whole;
                whole as u32
            });
            for p in &mut source.particles {
                p.age += dt;
                if p.velocity.length() > 0.01 {
                    p.velocity -= p.velocity * (p.look.drag * dt).min(1.);
                }
                p.position += p.velocity * dt;
                p.rotation += (1. - 0.25 * (p.age / p.life).min(1.)) * p.spin * dt;
                if let Some((_, loops)) = spec.cycle {
                    let frame = p.frame + advance;
                    p.frame = if loops {
                        frame % p.look.frames
                    } else {
                        frame.min(p.look.frames - 1)
                    };
                }
            }
            source.particles.retain(|p| p.age < p.life);
            if self.age >= spec.start {
                let mut births = 0;
                if !source.begun {
                    source.begun = true;
                    births = spec.burst;
                } else if self.age < spec.end {
                    source.carry += spec.rate * dt;
                    let whole = source.carry.floor();
                    source.carry -= whole;
                    births = whole as u32;
                }
                source
                    .particles
                    .extend((0..births).map(|_| spec.birth(random)));
            }
            alive |= !source.begun || self.age < spec.end || !source.particles.is_empty();
        }
        alive
    }
}

impl Spec {
    /// A particle at its emitter (spawn 890A10), in the exhaust node's frame.
    fn birth(&self, r: &mut Random) -> Particle {
        let direction = Quat::from_rotation_x(self.divergence * r.signed())
            * Quat::from_rotation_y(self.divergence * r.signed())
            * Vec3::Z;
        let speed = self.speed + self.speed_variation * r.signed();
        let frame = if self.cycle.is_some() {
            0
        } else {
            let pick = r.unit();
            self.cumulative.iter().position(|&c| pick < c).unwrap_or(0) as u32
        };
        Particle {
            look: self.look,
            position: self.frame.transform_point3(Vec3::ZERO),
            velocity: self.frame.transform_vector3(direction * speed),
            ground: 0.,
            age: 0.,
            life: (self.life * (1. + self.life_variance * r.signed())).max(0.001),
            scale: 1. + (self.scale_variance * r.signed()).trunc() / 100.,
            rotation: self.rotation[0] + self.rotation[1] * r.signed(),
            spin: self.spin * r.signed(),
            frame: frame.min(self.look.frames - 1),
        }
    }

    /// The particle's quad, its emitter at `world`.
    fn quad(&self, p: &Particle, world: &Mat4, camera: &GlobalTransform) -> Quad {
        let position = world.transform_point3(p.position);
        let (mut across, mut along) = (camera.right().as_vec3(), camera.up().as_vec3());
        if self.aligned {
            let direction = world.transform_vector3(p.velocity).normalize_or_zero();
            let side = direction.cross((camera.translation() - position).normalize_or_zero());
            // Seen exactly along its direction it has no side: camera-facing.
            if side.length_squared() > 1e-8 {
                (across, along) = (side.normalize(), direction);
            }
        }
        let half = Vec2::new(
            p.width(),
            Particle {
                look: Look {
                    width: self.height,
                    ..p.look
                },
                ..*p
            }
            .width(),
        );
        let (s, c) = p.rotation.sin_cos();
        let x = (across * c + along * s) * half.x;
        let y = (along * c - across * s) * half.y;
        let (columns, rows) = (p.look.columns, p.look.rows);
        let (du, dv) = (1. / columns as f32, 1. / rows as f32);
        let (u, v) = (
            (p.frame % columns) as f32 * du,
            (p.frame / columns % rows) as f32 * dv,
        );
        let t = (p.age / p.life).clamp(0., 1.);
        let [a, b] = p.look.colour;
        let colour: [f32; 3] = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t);
        Quad {
            positions: [-x - y, x - y, x + y, -x + y].map(|corner| (position + corner).to_array()),
            normals: [[0., 1., 0.]; 4],
            uvs: [[u, v + dv], [u + du, v + dv], [u + du, v], [u, v]],
            colour: [colour[0], colour[1], colour[2], p.alpha()],
        }
    }
}

/// One texture's mesh.
struct Slot {
    mesh: Handle<Mesh>,
    drawn: bool,
    quads: QuadMesh,
}

#[derive(Resource)]
pub(crate) struct ExhaustFlames {
    specs: Vec<Spec>,
    textures: Vec<(String, Vec<u8>)>,
    slots: Vec<Slot>,
    engines: Vec<Option<Arc<Engine>>>,
    car_model: Vec<usize>,
    /// Each model's exhaust nodes in the frame its cars are drawn in.
    nodes: Vec<Vec<(usize, Mat4)>>,
    /// Each car's trigger, live and of the replay shown.
    live: Vec<Option<Trigger>>,
    replayed: Vec<Option<Trigger>>,
    ticked: Option<(u64, u64)>,
    /// The replay time shown last.
    replay_time: Option<f64>,
    flames: Vec<Flame>,
    random: Random,
    /// Scripted runs with `GRID_EXHAUST_FLAMES` print every start.
    trace: bool,
}

impl ExhaustFlames {
    fn triggers(&self) -> Vec<Option<Trigger>> {
        let engine = |m: &usize| self.engines.get(*m)?.as_ref();
        self.car_model
            .iter()
            .enumerate()
            .map(|(car, m)| Some(Trigger::new(engine(m)?, car == 0)))
            .collect()
    }

    /// 634C70 for one car: the system once at each of its exhausts.
    fn start(
        &mut self,
        car: usize,
        camera: Option<Vec3>,
        pose: Option<Mat4>,
        lost: impl Fn(&str) -> bool,
    ) {
        let Some(pose) = pose else { return };
        if camera.is_none_or(|c| c.distance(pose.w_axis.truncate()) >= IGNORE_DISTANCE) {
            return;
        }
        let Some(nodes) = self.car_model.get(car).and_then(|&m| self.nodes.get(m)) else {
            return;
        };
        for (node, (part, _)) in nodes.iter().enumerate() {
            if self.flames.len() < FLAME_LIMIT && !lost(EXHAUSTS[*part]) {
                self.flames.push(Flame::new(car, node, &self.specs));
            }
        }
    }

    fn step(&mut self, dt: f32) {
        let Self {
            specs,
            flames,
            random,
            ..
        } = self;
        flames.retain_mut(|f| f.step(specs, dt, random));
    }

    fn quads(
        &self,
        slot: usize,
        camera: &GlobalTransform,
        pose: impl Fn(usize) -> Option<Mat4>,
    ) -> Vec<Quad> {
        let mut quads = Vec::new();
        for flame in &self.flames {
            let node = self
                .car_model
                .get(flame.car)
                .and_then(|&m| self.nodes.get(m)?.get(flame.node));
            let (Some((_, node)), Some(pose)) = (node, pose(flame.car)) else {
                continue;
            };
            let world = pose * *node;
            for (source, spec) in flame.sources.iter().zip(&self.specs) {
                if spec.look.slot == slot {
                    quads.extend(
                        source
                            .particles
                            .iter()
                            .map(|p| spec.quad(p, &world, camera)),
                    );
                }
            }
        }
        quads
    }
}

pub(crate) fn install(
    app: &mut App,
    root: &Path,
    field: &Field,
    lods: &[LowLod],
) -> Result<(), Box<dyn std::error::Error>> {
    // Runs without an audio device (captures) load the banks only on request.
    let trace = crate::dev::var_os("GRID_EXHAUST_FLAMES").is_some();
    if !app.world().contains_resource::<Engines>() && trace {
        app.insert_resource(Engines::of(&engine_sound::load_banks(root, &field.models)));
    }
    let Some(Engines(engines)) = app.world_mut().remove_resource::<Engines>() else {
        println!("exhaust_flames enabled=false reason=no-engine-banks");
        return Ok(());
    };
    let nodes: Vec<_> = lods.iter().map(|l| l.exhausts.clone()).collect();
    let loaded = load(root)?;
    println!(
        "exhaust_flames enabled=true models={} nodes={} emitters={} textures={}",
        engines.iter().flatten().count(),
        nodes.iter().map(Vec::len).sum::<usize>(),
        loaded.specs.len(),
        loaded.textures.len()
    );
    crate::display_blend::install_cards(app)?;
    app.insert_resource(ExhaustFlames {
        specs: loaded.specs,
        textures: loaded.textures,
        slots: Vec::new(),
        engines,
        car_model: field.car_model.clone(),
        nodes,
        live: Vec::new(),
        replayed: Vec::new(),
        ticked: None,
        replay_time: None,
        flames: Vec::new(),
        random: Random(0x5eed_f1a3),
        trace,
    })
    .add_systems(Startup, start)
    .add_systems(FixedUpdate, tick.after(super::drive_tick))
    .add_systems(
        Update,
        (replay, present)
            .chain()
            .after(super::replay::control)
            .after(super::drive_present)
            .after(assets::validation_camera),
    );
    Ok(())
}

fn start(
    mut commands: Commands,
    mut flames: ResMut<ExhaustFlames>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<crate::display_blend::CardMaterial>>,
) {
    let empty = Store::new(0);
    for (i, (name, dds)) in std::mem::take(&mut flames.textures).into_iter().enumerate() {
        let image = match assets::image(&dds, false) {
            Ok(image) => images.add(image),
            Err(error) => {
                warn!("exhaust texture {name}: {error}");
                Handle::default()
            }
        };
        let mesh = meshes.add(empty.build(i, Vec3::X, Vec3::Y));
        let material = materials.add(crate::display_blend::card(StandardMaterial {
            base_color_texture: Some(image),
            // SRC_ALPHA, ONE.
            alpha_mode: AlphaMode::Add,
            unlit: true,
            double_sided: true,
            cull_mode: None,
            ..default()
        }));
        commands.spawn((
            Name::new(format!("exhaust flame {name}")),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material),
            Transform::IDENTITY,
            bevy::camera::visibility::NoFrustumCulling,
        ));
        flames.slots.push(Slot {
            mesh,
            drawn: false,
            quads: default(),
        });
    }
}

type Camera<'w, 's> = Query<'w, 's, &'static GlobalTransform, With<super::ViewerCamera>>;

/// Once per vehicle tick: every car's trigger, on the controls its engine
/// sound gets (`engine_sound::publish`).
fn tick(
    flames: Option<ResMut<ExhaustFlames>>,
    driving: Res<super::Driving>,
    listening: Listening,
    parts: Option<Res<super::damage_parts::DamageParts>>,
    camera: Camera,
) {
    let Some(mut flames) = flames else { return };
    let now = (driving.segment, driving.runtime.ticks);
    if flames.ticked == Some(now) || listening.replayed().is_some() {
        return;
    }
    let begun = std::time::Instant::now();
    if flames
        .ticked
        .is_none_or(|(segment, _)| segment != driving.segment)
    {
        flames.live = flames.triggers();
        flames.flames.clear();
    }
    flames.ticked = Some(now);
    let camera = camera.single().ok().map(GlobalTransform::translation);
    let cars = driving
        .opponents
        .as_ref()
        .map_or(&[][..], |o| &o.multi.cars[..]);
    for car in 0..flames.live.len() {
        let runtime = if car == 0 {
            Some(&driving.runtime)
        } else {
            cars.get(car)
        };
        let (Some(runtime), Some(trigger)) = (runtime, flames.live[car].as_mut()) else {
            continue;
        };
        let control = engine_sound::vehicle_control(runtime, true, driving.segment as u32);
        if trigger.tick(control) {
            let lost = |name: &str| parts.as_ref().is_some_and(|p| p.detached(car, name));
            flames.start(car, camera, driving.shown_pose(car), lost);
            if flames.trace {
                println!(
                    "exhaust_flame tick={} car={car} burning={}",
                    now.1,
                    flames.flames.len()
                );
            }
        }
    }
    assets::charge(assets::TICK, begun);
}

/// A replay's flames: the triggers on the recorded controls, once per tick
/// the replay crossed.
fn replay(
    flames: Option<ResMut<ExhaustFlames>>,
    driving: Res<super::Driving>,
    listening: Listening,
    parts: Option<Res<super::damage_parts::DamageParts>>,
    camera: Camera,
) {
    let Some(mut flames) = flames else { return };
    let Some(session) = listening.replay_session() else {
        if flames.replay_time.take().is_some() {
            flames.flames.clear();
            flames.replayed.clear();
        }
        return;
    };
    let time = session.player.time;
    // Entering a replay, and every step back, starts anew.
    if flames.replay_time.is_none_or(|last| time < last) {
        flames.flames.clear();
        flames.replayed = flames.triggers();
    }
    flames.replay_time = Some(time);
    let cars = listening.replayed().map_or(&[][..], |(cars, _)| cars);
    let camera = camera.single().ok().map(GlobalTransform::translation);
    for (car, shown) in cars.iter().enumerate() {
        let Some(Some(trigger)) = flames.replayed.get_mut(car) else {
            continue;
        };
        let control = engine_sound::replayed_control(&shown.effects, true, driving.segment as u32);
        if (0..session.advanced).fold(false, |flame, _| trigger.tick(control) | flame) {
            let lost = |name: &str| parts.as_ref().is_some_and(|p| p.detached(car, name));
            flames.start(car, camera, Some(shown.drawn_pose()), lost);
        }
    }
}

/// Age the flames by the time the frame shows and draw them.
fn present(
    flames: Option<ResMut<ExhaustFlames>>,
    driving: Res<super::Driving>,
    listening: Listening,
    time: Res<Time>,
    camera: Camera,
    mut meshes: ResMut<Assets<Mesh>>,
    stream: Option<Res<MeshStream>>,
) {
    let Some(mut flames) = flames else { return };
    if flames.flames.is_empty() && flames.slots.iter().all(|s| !s.drawn) {
        return;
    }
    let Ok(camera) = camera.single() else { return };
    let begun = std::time::Instant::now();
    let dt = match listening.replay_session() {
        Some(session) => session.advanced as f32 * DELTA,
        // A scripted drive that has ended holds its last tick for the capture.
        None if driving.paused || driving.failure.is_some() || super::script_ended(&driving) => 0.,
        None => time.delta_secs(),
    };
    if dt > 0. {
        flames.step(dt.min(LONGEST_STEP));
    }
    let replayed = listening.replayed().map(|(cars, _)| cars);
    let pose = |car: usize| match replayed {
        Some(cars) => cars.get(car).map(|c| c.drawn_pose()),
        None => driving.shown_pose(car),
    };
    let mut slots = std::mem::take(&mut flames.slots);
    for (i, slot) in slots.iter_mut().enumerate() {
        let quads = flames.quads(i, camera, pose);
        // Once more after the last particle, to empty the mesh.
        if quads.is_empty() && !slot.drawn {
            continue;
        }
        slot.drawn = !quads.is_empty();
        const CORNERS: [u32; 6] = [0, 1, 2, 0, 2, 3];
        if let Some(stream) = stream.as_deref() {
            slot.quads
                .update(&quads, CORNERS, &slot.mesh, &mut meshes, stream);
        } else if let Some(mut target) = meshes.get_mut(&slot.mesh) {
            *target = assets::effect_mesh(
                quads.iter().flat_map(|q| q.positions).collect(),
                quads.iter().flat_map(|q| q.normals).collect(),
                quads.iter().flat_map(|q| q.uvs).collect(),
                quads.iter().flat_map(|q| [q.colour; 4]).collect(),
                (0..quads.len() as u32)
                    .flat_map(|k| CORNERS.map(|c| 4 * k + c))
                    .collect(),
            );
        }
    }
    flames.slots = slots;
    assets::charge(assets::DEBRIS, begun);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> std::path::PathBuf {
        std::env::var_os("GRID_GAME_ROOT")
            .expect("GRID_GAME_ROOT required")
            .into()
    }

    #[test]
    fn names_the_exhaust_of_an_emitter_node() {
        assert_eq!(exhaust(b"x0_exhaust_emmitter"), Some(0));
        assert_eq!(exhaust(b"exhaust_b_emmitter2"), Some(1));
        assert_eq!(exhaust(b"x0_exhaust_bl_emmitter"), Some(2));
        assert_eq!(exhaust(b"x0_exhaust_br_emmitter2"), Some(3));
        // The other levels of detail repeat the nodes.
        assert_eq!(exhaust(b"x1_exhaust_br_emmitter"), None);
        assert_eq!(exhaust(b"x0_exhaust_br"), None);
        assert_eq!(exhaust(b"x0_bonnet_emmitter"), None);
    }

    fn spec() -> Spec {
        Spec {
            look: Look {
                slot: 0,
                frames: 4,
                columns: 2,
                rows: 2,
                width: [0.1, 0.1],
                scale_type: 1,
                growth: 1.,
                alpha: [1., 1., 1.],
                in_time: 0.01,
                out_time: 0.01,
                colour: [[1.; 3]; 2],
                gravity: 0.,
                drag: 0.,
                bounce: None,
            },
            height: [0.4, 0.4],
            aligned: true,
            cycle: Some((40., true)),
            cumulative: vec![1.],
            start: 0.,
            end: 0.15,
            burst: 2,
            rate: 20.,
            life: 0.06,
            life_variance: 0.,
            speed: 4.,
            speed_variation: 0.,
            divergence: 0.,
            frame: Mat4::from_rotation_y(std::f32::consts::PI),
            scale_variance: 0.,
            rotation: [0., 0.],
            spin: 0.,
        }
    }

    #[test]
    fn a_flame_bursts_blows_backwards_and_ends() {
        let specs = [spec()];
        let mut random = Random(1);
        let mut flame = Flame::new(0, 0, &specs);
        assert!(flame.step(&specs, 0.01, &mut random));
        assert_eq!(flame.sources[0].particles.len(), 2);
        assert!(flame.step(&specs, 0.03, &mut random));
        let p = &flame.sources[0].particles[0];
        assert!(
            (p.position - Vec3::new(0., 0., -0.12)).length() < 1e-5,
            "{}",
            p.position
        );
        // 40 frames a second over 0.04 s.
        assert_eq!(p.frame, 1);
        let mut steps = 0;
        while flame.step(&specs, 0.01, &mut random) {
            steps += 1;
            assert!(steps < 100);
        }
        // The last particle can be born just before 0.15 s and lives 0.06 s.
        assert!((10..=18).contains(&steps), "{steps}");
    }

    #[test]
    fn an_aligned_quad_stretches_along_its_flight() {
        let spec = spec();
        let p = spec.birth(&mut Random(1));
        let camera =
            GlobalTransform::from(Transform::from_xyz(5., 0., 0.).looking_at(Vec3::ZERO, Vec3::Y));
        let quad = spec.quad(&p, &Mat4::IDENTITY, &camera);
        let corner = |k: usize| Vec3::from_array(quad.positions[k]);
        // Half extents: 0.4 along the flight (-Z), 0.1 across.
        assert!(((corner(3) - corner(0)) - Vec3::new(0., 0., -0.8)).length() < 1e-5);
        assert!(((corner(1) - corner(0)).length() - 0.2).abs() < 1e-5);
        assert!((corner(1) - corner(0)).x.abs() < 1e-5);
    }

    #[test]
    fn a_lost_exhaust_and_a_far_car_stay_dark() {
        let mut flames = ExhaustFlames {
            specs: vec![spec()],
            textures: Vec::new(),
            slots: Vec::new(),
            engines: vec![None],
            car_model: vec![0],
            nodes: vec![vec![(2, Mat4::IDENTITY), (3, Mat4::IDENTITY)]],
            live: Vec::new(),
            replayed: Vec::new(),
            ticked: None,
            replay_time: None,
            flames: Vec::new(),
            random: Random(1),
            trace: false,
        };
        flames.start(0, Some(Vec3::X * 401.), Some(Mat4::IDENTITY), |_| false);
        assert_eq!(flames.flames.len(), 0);
        flames.start(0, Some(Vec3::X * 10.), Some(Mat4::IDENTITY), |part| {
            part == "exhaust_bl"
        });
        assert_eq!(flames.flames.len(), 1);
        for _ in 0..100 {
            flames.start(0, Some(Vec3::ZERO), Some(Mat4::IDENTITY), |_| false);
        }
        assert_eq!(flames.flames.len(), FLAME_LIMIT);
        flames.step(0.01);
        let camera = GlobalTransform::from(Transform::from_xyz(5., 0., 0.));
        assert_eq!(
            flames.quads(0, &camera, |_| Some(Mat4::IDENTITY)).len(),
            2 * FLAME_LIMIT
        );
        for _ in 0..40 {
            flames.step(0.01);
        }
        assert!(flames.flames.is_empty());
    }

    #[test]
    #[ignore = "needs the local GRID installation"]
    fn the_shipped_system_and_every_cars_nodes_load() {
        let root = game();
        let loaded = load(&root).unwrap();
        assert_eq!(loaded.specs.len(), 5);
        assert_eq!(loaded.textures.len(), 2);
        assert_eq!(loaded.specs.iter().filter(|s| s.aligned).count(), 2);
        assert_eq!(loaded.specs[0].cycle, Some((40., true)));
        let mut without = Vec::new();
        let mut cars = 0;
        let mut stems: Vec<_> = std::fs::read_dir(root.join("cars"))
            .unwrap()
            .filter_map(|e| {
                grid_tools::car::Car::new(&e.unwrap().file_name().to_string_lossy()).ok()
            })
            .collect();
        stems.sort_by(|a, b| a.stem().cmp(b.stem()));
        for car in stems {
            let Ok(bytes) = super::super::read(&root.join(car.file("_highLOD.pssg"))) else {
                continue;
            };
            cars += 1;
            let nodes = nodes(&pssg::read_tree(&bytes).unwrap());
            if nodes.is_empty() {
                without.push(car.stem().to_owned());
            }
            for (part, m) in nodes {
                let p = m.w_axis;
                // Behind the middle of the car or under its side, near the ground.
                assert!(
                    p.x.abs() < 1.5 && (0. ..1.5).contains(&p.y) && p.z.abs() < 4.,
                    "{} {part} {p}",
                    car.stem()
                );
                // The flame blows along -Z, backwards or out of the car's side. The
                // other axes may be mirrored (c5r) or squashed (r10): they only
                // place the particles.
                let blow = -m.z_axis;
                assert!(
                    (blow.length() - 1.).abs() < 0.01 && (blow.z < -0.5 || blow.x * p.x > 0.),
                    "{} {part} {m}",
                    car.stem()
                );
            }
        }
        println!("cars={cars} without={without:?}");
        assert!(cars > 40 && without.len() * 4 < cars);
    }
}
