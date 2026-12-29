//! The original's particle systems (`effects/particle_systems/*.xml`): starts,
//! runs and draws them for whoever asks (`contact_sparks`, the damage smoke and
//! the smoke of the race intro). One limit on systems and one on particles bounds the cost of all
//! users together. `smokeHalf` particles are drawn with the tyre smoke, whose
//! light, order and soft edge they share; the others have one mesh a texture.
//! docs/GROUND_EFFECTS_RESEARCH.md §7. Presentation only.
use bevy::prelude::*;
use grid_formats::{binxml, kickup};
use grid_tools::tyre_smoke::Sprite;
use std::{collections::HashMap, path::Path};

use crate::{
    ground_effect_assets as assets,
    mesh_stream::{MeshStream, Quad, QuadMesh},
    particles::{Look, Particle, ShownClock, Store},
    tyre_smoke::{SmokeDepth, SmokeMaterial, TyreSmoke, ball_normals},
    wheel_debris::Random,
};

/// The original's effect slots (8A98B0).
const SYSTEM_LIMIT: usize = 80;
/// A phone's worst pile-up has to cost less than a desktop's.
const PARTICLE_LIMIT: usize = if cfg!(target_os = "android") { 3_000 } else { 12_000 };
/// The longest step of the particles: a slower frame shows them slower.
const LONGEST_STEP: f32 = 0.1;
const GRAVITY: f32 = 9.81;
const DRAG: f32 = 0.003 * 0.01;

/// Whether the height of an emitter's quads follows the flight. The original
/// also scales `VelocityAligned` by the speed, but on the axis towards the eye,
/// which a flat quad does not have (0x886BD0).
fn aligned(e: &kickup::Emitter) -> bool {
    matches!(e.billboarding.as_str(), "OrientationAligned" | "VelocityAligned")
}

/// One birth of a system with its emitter.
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
    inherit: f32,
    /// Half width (local X), length (Y) and height (Z) of the birth shape.
    half: Vec3,
    /// Added to the system's place in its frame, without the system's own turn
    /// (898C9A); a car's frame turns it with the car.
    position: Vec3,
    rotation: Quat,
    scale_variance: f32,
    turn: [f32; 2],
    spin: f32,
}

/// How a particle type is drawn (`effects/config.xml`).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Draw {
    /// `pfx_additive`.
    Add,
    /// `pfx_half_smoke`: with the tyre smoke, if that has the texture.
    Smoke,
    /// The lit and the standard stream, blended.
    Lit,
    Plain,
}

type Sheet = (String, Draw);

/// Reads the systems `names` beside those already in `systems`; returns the
/// textures of the sheets it adds.
fn load(
    root: &Path,
    names: &[&str],
    systems: &mut HashMap<String, Vec<Spec>>,
    sheets: &mut Vec<Sheet>,
) -> Result<Vec<Vec<u8>>, Box<dyn std::error::Error>> {
    let known = sheets.len();
    for &name in names {
        if systems.contains_key(name) {
            continue;
        }
        let Ok(bytes) = super::read(&root.join(format!("effects/particle_systems/{name}.xml"))) else {
            // The game names two effects of potholes that it does not ship.
            info!("effect system {name} has no file");
            continue;
        };
        let (emitters, found) = kickup::read_systems(&binxml::read(&bytes)?)?;
        let system = found.first().ok_or_else(|| format!("no particle system in {name}"))?;
        let mut specs = Vec::new();
        for birth in &system.births {
            let e = (emitters.iter())
                .find(|e| e.id == birth.emitter)
                .ok_or_else(|| format!("{name} emitter {} absent", birth.emitter))?;
            if e.texture.is_empty() {
                continue; // a mesh emitter
            }
            let draw = match e.particle_type.as_str() {
                "sparks" | "basicAdditive" | "basicDepthAdditive" => Draw::Add,
                "smokeHalf" if !aligned(e) => Draw::Smoke,
                kind if kind.starts_with("basic") => Draw::Plain,
                _ => Draw::Lit,
            };
            let sheet = (e.texture.clone(), draw);
            let slot = sheets.iter().position(|s| *s == sheet).unwrap_or_else(|| {
                sheets.push(sheet);
                sheets.len() - 1
            });
            specs.push(spec(e, birth, slot));
        }
        systems.insert(name.to_owned(), specs);
    }
    let new = &sheets[known..];
    let mut ids: Vec<&str> = new.iter().map(|(name, _)| name.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let found = assets::package(root, "effects/textures/pfx_textures.pssg", &ids)?;
    new.iter()
        .map(|(name, _)| Ok(found.get(name).cloned().ok_or_else(|| format!("effect texture {name} absent"))?))
        .collect()
}

/// A dust colour `level` of the way to the brightness of the tyre smoke
/// (`K_Tarmac`, Smoke). It keeps its own tint, down to a third of it at 1; a
/// lighter colour stays.
fn lighter(c: [f32; 3], level: f32) -> [f32; 3] {
    const SMOKE: [f32; 3] = [0.502, 0.522, 0.537];
    let sum = |v: [f32; 3]| v.iter().sum::<f32>();
    let (own, smoke) = (sum(c).max(f32::MIN_POSITIVE), sum(SMOKE));
    if own >= smoke {
        return c;
    }
    let bright = own + (smoke - own) * level;
    let tint = 1. - level * 2. / 3.;
    std::array::from_fn(|k| bright * (SMOKE[k] / smoke * (1. - tint) + c[k] / own * tint))
}

fn spec(e: &kickup::Emitter, birth: &kickup::Birth, slot: usize) -> Spec {
    let mut total = 0.;
    let [x, y, z] = birth.orientation.map(f32::to_radians);
    let [length, width, height] = e.extent;
    Spec {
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
            gravity: GRAVITY * 0.01 * e.gravity,
            drag: DRAG * e.drag * e.drag_range,
            bounce: e.collision.then_some(e.bounce),
        },
        height: e.height,
        aligned: aligned(e),
        cycle: e.cycle.map(|rate| (rate, e.cycle_loops)),
        cumulative: (e.weights.iter())
            .map(|w| {
                total += w;
                total
            })
            .collect(),
        start: birth.start,
        end: birth.end,
        burst: e.burst,
        rate: e.rate,
        life: e.life,
        life_variance: e.life_variance / 100.,
        speed: e.speed,
        speed_variation: e.speed_variation,
        divergence: e.divergence.to_radians(),
        inherit: e.inherit,
        half: 0.5 * Vec3::new(width, length, height),
        position: Vec3::from_array(birth.position),
        rotation: Quat::from_euler(EulerRot::XYZ, x, y, z),
        scale_variance: if e.scale_type == 0 { e.scale_variance } else { 0. },
        turn: [e.initial_rotation, e.initial_rotation_variance].map(f32::to_radians),
        spin: e.spin_variance.to_radians(),
    }
}

#[derive(Default)]
struct Source {
    begun: bool,
    carry: f32,
    frames: f32,
    bits: Vec<Particle>,
}

/// Who started a system: its user clears its own only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum User {
    Contact,
    Damage,
    Intro,
}

/// Where a system's `place` and `turn` are given.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Frame {
    World,
    /// The physical body of car k (`Driving::shown_pose`), with which the
    /// system moves. Its particles stay in the world.
    Car(usize),
}

/// How a system starts.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Start<'a> {
    pub user: User,
    pub effect: &'a str,
    pub frame: Frame,
    pub place: Vec3,
    /// The system's axes; particles leave along local Z.
    pub turn: Quat,
    /// World velocity, of which the particles inherit a part.
    pub velocity: Vec3,
    /// Multiplies the particles born (892480: emitter +0x138 rate, +0x13C
    /// number).
    pub strength: f32,
    /// Births per second in place of the file's, for the emitters that have a
    /// rate (0x634DA0 writes emitter +0x138); `strength` still multiplies it.
    pub rate: Option<f32>,
    /// Goes on until [`EffectSystems::stop`]; else it ends by its own times.
    pub lasts: bool,
}

/// A running system. Its particles live in the world.
pub(crate) struct Running {
    pub id: u64,
    pub user: User,
    pub effect: String,
    pub frame: Frame,
    pub place: Vec3,
    pub turn: Quat,
    pub velocity: Vec3,
    pub strength: f32,
    pub rate: Option<f32>,
    lasts: bool,
    stopped: bool,
    age: f32,
    /// The tick in which a system in the world was given its `place`.
    placed: Option<f64>,
    /// World place of the last update.
    last: Option<Vec3>,
    sources: Vec<Source>,
}

/// Local Z along `normal`, X along the part of `slide` across it.
pub(crate) fn axes(slide: Vec3, normal: Vec3) -> Quat {
    let z = normal.normalize_or(Vec3::Y);
    let x = (slide - z * slide.dot(z)).try_normalize().unwrap_or_else(|| z.any_orthonormal_vector());
    Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z))
}

impl Running {
    /// Moves a place given for a tick to the time `now` that the frame shows.
    fn settle(&mut self, now: f64) {
        if let Some(tick) = self.placed.take().filter(|_| self.frame == Frame::World) {
            let since = (now - tick) as f32 * grid_tools::source_vehicle::DELTA;
            self.place += self.velocity * since.clamp(-LONGEST_STEP, LONGEST_STEP);
        }
    }

    /// One update of `dt` seconds with room for `room` more particles; false
    /// once nothing is left to come.
    fn step(&mut self, specs: &[Spec], dt: f32, car: Option<Mat4>, room: &mut usize, random: &mut Random) -> bool {
        self.age += dt;
        // 898DC0: between two contacts a system in the world goes on at its velocity.
        if self.frame == Frame::World {
            self.last.get_or_insert(self.place);
            self.place += self.velocity * dt;
        }
        let (place, parent, turn) = match (self.frame, car) {
            (Frame::Car(_), Some(pose)) => {
                let (_, rotation, _) = pose.to_scale_rotation_translation();
                (pose.transform_point3(self.place), rotation, rotation * self.turn)
            }
            // Its car is gone.
            (Frame::Car(_), None) => {
                self.stopped = true;
                (self.last.unwrap_or_default(), Quat::IDENTITY, self.turn)
            }
            (Frame::World, _) => (self.place, Quat::IDENTITY, self.turn),
        };
        let from = self.last.replace(place).unwrap_or(place);
        let mut alive = false;
        for (source, spec) in self.sources.iter_mut().zip(specs) {
            let advance = spec.cycle.map_or(0, |(rate, _)| {
                source.frames += rate * dt;
                let whole = source.frames.floor();
                source.frames -= whole;
                whole as u32
            });
            for p in &mut source.bits {
                advance_particle(p, dt);
                if let Some((_, loops)) = spec.cycle {
                    let frame = p.frame + advance;
                    p.frame = if loops { frame % p.look.frames } else { frame.min(p.look.frames - 1) };
                }
            }
            source.bits.retain(|p| p.age < p.life);
            let ended = self.stopped || (!self.lasts && self.age >= spec.end);
            if self.age >= spec.start && !(ended && source.begun) {
                let mut births = 0;
                if !source.begun {
                    source.begun = true;
                    births = (spec.burst as f32 * self.strength) as u32;
                }
                if !ended {
                    let rate = self.rate.filter(|_| spec.rate > 0.).unwrap_or(spec.rate);
                    source.carry += rate * self.strength * dt;
                    let whole = source.carry.floor();
                    source.carry -= whole;
                    births += whole as u32;
                }
                let births = (births as usize).min(*room);
                *room -= births;
                for k in 0..births {
                    // Spread over the way since the last update.
                    let share = if births == 1 { 1. } else { k as f32 / (births - 1) as f32 };
                    let at = from.lerp(place, share);
                    source.bits.push(spec.birth(at, parent, turn, self.velocity, random));
                }
            }
            alive |= !ended || !source.begun || !source.bits.is_empty();
        }
        alive
    }
}

/// 8A9CC0, with the road as the plane at the particle's `ground`.
fn advance_particle(p: &mut Particle, dt: f32) {
    p.age += dt;
    p.velocity.y -= p.look.gravity * dt;
    if p.velocity.length() > 0.01 {
        p.velocity -= p.velocity * (p.look.drag * dt).min(1.);
    }
    p.position += p.velocity * dt;
    p.rotation += (1. - 0.25 * (p.age / p.life).min(1.)) * p.spin * dt;
    if let Some(bounce) = p.look.bounce
        && p.position.y < p.ground
    {
        p.position.y = p.ground;
        p.velocity.y = p.velocity.y.abs() * bounce;
    }
}

/// The stored (display-referred) colour at the particle's age.
fn colour(p: &Particle) -> [f32; 3] {
    let t = (p.age / p.life).clamp(0., 1.);
    let [a, b] = p.look.colour;
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

impl Spec {
    /// A particle of a system at `place` (spawn 890A10).
    fn birth(&self, place: Vec3, parent: Quat, turn: Quat, velocity: Vec3, r: &mut Random) -> Particle {
        let turn = turn * self.rotation;
        let direction = Quat::from_rotation_x(self.divergence * r.signed())
            * Quat::from_rotation_y(self.divergence * r.signed())
            * Vec3::Z;
        let speed = self.speed + self.speed_variation * r.signed();
        let within = self.half * Vec3::new(r.signed(), r.signed(), r.signed());
        let pick = r.unit();
        let frame = match self.cycle {
            Some(_) => 0,
            None => self.cumulative.iter().position(|&c| pick < c).unwrap_or(0) as u32,
        };
        Particle {
            look: self.look,
            position: place + parent * self.position + turn * within,
            velocity: turn * (direction * speed) + self.inherit * velocity,
            ground: place.y,
            age: 0.,
            life: (self.life * (1. + self.life_variance * r.signed())).max(0.001),
            scale: 1. + (self.scale_variance * r.signed()).trunc() / 100.,
            rotation: self.turn[0] + self.turn[1] * r.signed(),
            spin: self.spin * r.signed(),
            frame: frame.min(self.look.frames - 1),
        }
    }

    fn quad(&self, p: &Particle, camera: &GlobalTransform) -> Quad {
        let (mut across, mut along) = (camera.right().as_vec3(), camera.up().as_vec3());
        if self.aligned {
            let direction = p.velocity.normalize_or_zero();
            let side = direction.cross((camera.translation() - p.position).normalize_or_zero());
            // Seen exactly along its direction it has no side: camera-facing.
            if side.length_squared() > 1e-8 {
                (across, along) = (side.normalize(), direction);
            }
        }
        let (sin, cos) = p.rotation.sin_cos();
        let [wide, tall] = self.size(p);
        let x = (across * cos + along * sin) * wide;
        let y = (along * cos - across * sin) * tall;
        let (columns, rows) = (p.look.columns, p.look.rows);
        let (du, dv) = (1. / columns as f32, 1. / rows as f32);
        let (u, v) = ((p.frame % columns) as f32 * du, (p.frame / columns % rows) as f32 * dv);
        // The stored colours are display-referred, vertex colours are linear.
        let [red, green, blue] = colour(p);
        let c = Color::srgb(red, green, blue).to_linear();
        let normals = ball_normals(across * cos + along * sin, along * cos - across * sin, across.cross(along));
        Quad {
            positions: [-x - y, x - y, x + y, -x + y].map(|corner| (p.position + corner).to_array()),
            normals,
            uvs: [[u, v + dv], [u + du, v + dv], [u + du, v], [u, v]],
            colour: [c.red, c.green, c.blue, p.alpha()],
        }
    }

    /// Half width and half height.
    fn size(&self, p: &Particle) -> [f32; 2] {
        [p.width(), Particle { look: Look { width: self.height, ..p.look }, ..*p }.width()]
    }

    /// The particle as a guest of the tyre smoke.
    fn sprite(&self, p: &Particle, texture: usize, source: u64) -> Sprite {
        let [red, green, blue] = colour(p);
        Sprite {
            position: p.position.to_array(),
            size: self.size(p),
            rotation: p.rotation,
            colour: [red, green, blue, p.alpha()],
            texture,
            frame: p.frame as u8,
            plane: None,
            source,
        }
    }
}

/// One texture's mesh.
struct Slot {
    entity: Entity,
    mesh: Handle<Mesh>,
    drawn: bool,
    quads: QuadMesh,
    /// The tyre smoke's texture that draws this sheet instead of the mesh.
    guest: Option<usize>,
}

#[derive(Resource, Default)]
pub(crate) struct EffectSystems {
    systems: HashMap<String, Vec<Spec>>,
    sheets: Vec<Sheet>,
    textures: Vec<Vec<u8>>,
    slots: Vec<Slot>,
    running: Vec<Running>,
    started: u64,
    random: Random,
    /// The race's segment and a shown replay's time at the last frame.
    shown: (u64, Option<f64>),
    /// The tick, with its fraction, that the frame shows.
    now: f64,
    /// The tick of the contacts that are being given ([`Self::contacts_of`]).
    contacts: Option<f64>,
}

impl EffectSystems {
    /// Starts a system and returns its number; None for an unknown effect. One
    /// that ends by itself needs a free slot; those that last are few and their
    /// users count them.
    pub fn start(&mut self, start: Start) -> Option<u64> {
        let specs = self.systems.get(start.effect).filter(|_| start.lasts || self.running.len() < SYSTEM_LIMIT)?;
        self.started += 1;
        self.running.push(Running {
            id: self.started,
            user: start.user,
            effect: start.effect.to_owned(),
            frame: start.frame,
            place: start.place,
            turn: start.turn,
            velocity: start.velocity,
            strength: start.strength,
            rate: start.rate,
            lasts: start.lasts,
            stopped: false,
            age: 0.,
            placed: self.contacts,
            last: None,
            sources: specs.iter().map(|_| Source::default()).collect(),
        });
        Some(self.started)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Running> {
        self.running.iter_mut().find(|r| r.id == id)
    }

    /// The tick of the contacts that follow. A frame shows the cars before or
    /// after it, so a system placed there is moved along its way to that time.
    pub fn contacts_of(&mut self, tick: f64) {
        self.contacts = Some(tick);
    }

    /// Moves a system in the world to the place of the latest contact.
    pub fn place(&mut self, id: u64, place: Vec3) {
        let placed = self.contacts;
        if let Some(r) = self.get_mut(id) {
            (r.place, r.placed) = (place, placed);
        }
    }

    /// No more particles; those in the air live on.
    pub fn stop(&mut self, id: u64) {
        if let Some(r) = self.get_mut(id) {
            r.stopped = true;
        }
    }

    /// AUTHORED, for the enhanced look: the dust of two cars that touch, from its
    /// stored dark brown (0), which stands out of the smoke around it, to the
    /// brightness of the tyre smoke (1).
    pub fn lighten_car_dust(&mut self, level: f32) {
        let Self { systems, sheets, .. } = self;
        let dust = |s: &Spec| sheets[s.look.slot].0.starts_with("SM33");
        for (_, specs) in systems.iter_mut().filter(|(name, _)| name.starts_with("C_Car_Body")) {
            for spec in specs.iter_mut().filter(|s| dust(s)) {
                spec.look.colour = spec.look.colour.map(|c| lighter(c, level));
            }
        }
    }

    /// Takes away everything `user` started.
    pub fn clear(&mut self, user: User) {
        self.running.retain(|r| r.user != user);
    }

    pub fn is_empty(&self) -> bool {
        self.running.is_empty()
    }

    /// What a frame shows: the race's segment, or none and a replay's time. A
    /// new race, a replay that opens or ends and a step back in it clear all.
    fn show(&mut self, segment: u64, replay: Option<f64>) {
        let (last, time) = std::mem::replace(&mut self.shown, (segment, replay));
        if last != segment || time.is_some() != replay.is_some() || time.zip(replay).is_some_and(|(a, b)| b < a) {
            self.running.clear();
        }
    }

    /// `car` gives the shown pose of a car.
    pub fn step(&mut self, dt: f32, car: impl Fn(usize) -> Option<Mat4>) {
        self.contacts = None;
        let Self { systems, running, random, now, .. } = self;
        let bits = |r: &Running| r.sources.iter().map(|s| s.bits.len()).sum::<usize>();
        let mut room = PARTICLE_LIMIT.saturating_sub(running.iter().map(bits).sum());
        running.retain_mut(|r| {
            let pose = if let Frame::Car(k) = r.frame { car(k) } else { None };
            systems.get(&r.effect).is_some_and(|specs| {
                r.settle(*now);
                r.step(specs, dt, pose, &mut room, random)
            })
        });
    }

    /// Lets the systems of one user live for `seconds` at once, for a cut that no
    /// picture shows.
    pub(crate) fn age(&mut self, user: User, seconds: f32) {
        let steps = (seconds / grid_tools::source_vehicle::DELTA).round() as usize;
        let Self { systems, running, random, .. } = self;
        running.retain_mut(|r| {
            r.user != user || systems.get(&r.effect).is_some_and(|specs| {
                (0..steps).all(|_| r.step(specs, seconds / steps as f32, None, &mut 0, random))
            })
        });
    }

    /// The particles of one sheet.
    fn bits(&self, slot: usize) -> impl Iterator<Item = (&Spec, &Particle)> {
        self.sourced(slot).map(|(_, spec, p)| (spec, p))
    }

    /// The same with the number of each particle's emitter. The top bit keeps
    /// it apart from the tyres' own.
    fn sourced(&self, slot: usize) -> impl Iterator<Item = (u64, &Spec, &Particle)> {
        self.running
            .iter()
            .filter_map(move |r| Some((r, self.systems.get(&r.effect)?)))
            .flat_map(|(r, specs)| r.sources.iter().zip(specs).enumerate().map(move |(k, s)| (1 << 63 | r.id << 8 | k as u64, s)))
            .filter(move |(_, (_, spec))| spec.look.slot == slot)
            .flat_map(|(number, (source, spec))| source.bits.iter().map(move |p| (number, spec, p)))
    }
}

/// Makes the systems `names` startable. Any user may call it, before the app runs.
pub(crate) fn add(app: &mut App, root: &Path, names: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    let first = !app.world().contains_resource::<EffectSystems>();
    let mut systems = app.world_mut().remove_resource::<EffectSystems>().unwrap_or_default();
    let EffectSystems { systems: known, sheets, textures, .. } = &mut systems;
    textures.extend(load(root, names, known, sheets)?);
    println!("effect_systems systems={} textures={}", known.len(), sheets.len());
    app.insert_resource(systems);
    if first {
        crate::display_blend::install_cards(app)?;
        app.add_systems(Startup, start).add_systems(
            Update,
            present
                .after(super::replay::control)
                .after(super::drive_present)
                .after(crate::ground_effect_assets::validation_camera),
        );
    }
    Ok(())
}

fn start(
    mut commands: Commands,
    mut effects: ResMut<EffectSystems>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<crate::display_blend::CardMaterial>>,
    lit: Option<ResMut<Assets<SmokeMaterial>>>,
    (smoke, depth): (Option<Res<TyreSmoke>>, Option<Res<SmokeDepth>>),
) {
    let mut lit = lit;
    let empty = Store::new(0);
    let textures = std::mem::take(&mut effects.textures);
    let sheets = effects.sheets.clone();
    for (i, (dds, (name, draw))) in textures.into_iter().zip(sheets).enumerate() {
        let guest = (smoke.as_ref()).filter(|_| draw == Draw::Smoke).and_then(|s| s.texture(&name));
        if guest.is_some() {
            effects.slots.push(Slot { entity: Entity::PLACEHOLDER, mesh: default(), drawn: false, quads: default(), guest });
            continue;
        }
        let additive = draw == Draw::Add;
        let image = match assets::image(&dds, false) {
            Ok(image) => images.add(image),
            Err(error) => {
                warn!("effect texture {name}: {error}");
                Handle::default()
            }
        };
        let mesh = meshes.add(empty.build(i, 0., Vec3::X, Vec3::Y));
        let entity = commands.spawn((
            Name::new(format!("effect system {name}")),
            Mesh3d(mesh.clone()),
            Transform::IDENTITY,
            bevy::camera::visibility::NoFrustumCulling,
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        )).id();
        match (&smoke, &depth, &mut lit) {
            (Some(smoke), Some(depth), Some(lit)) if !additive => {
                let material = smoke.material(image, draw != Draw::Plain, depth);
                commands.entity(entity).insert(MeshMaterial3d(lit.add(material)));
            }
            // Without the tyre smoke its light is not loaded.
            _ => {
                let material = StandardMaterial {
                    base_color_texture: Some(image),
                    alpha_mode: if additive { AlphaMode::Add } else { AlphaMode::Blend },
                    unlit: additive,
                    perceptual_roughness: 1.,
                    double_sided: true,
                    cull_mode: None,
                    ..default()
                };
                commands.entity(entity).insert(MeshMaterial3d(materials.add(crate::display_blend::card(material))));
            }
        }
        effects.slots.push(Slot { entity, mesh, drawn: false, quads: default(), guest });
    }
}

/// Age the systems by the time the frame shows and draw them.
#[allow(clippy::too_many_arguments)]
pub(crate) fn present(
    mut effects: ResMut<EffectSystems>,
    driving: Res<super::Driving>,
    replay: Option<Res<crate::replay::Replay>>,
    (time, mut clock): (Res<Time>, Local<ShownClock>),
    camera: Query<&GlobalTransform, With<super::ViewerCamera>>,
    mut meshes: ResMut<Assets<Mesh>>,
    stream: Option<Res<MeshStream>>,
    mut smoke: Option<ResMut<TyreSmoke>>,
) {
    if let Some(smoke) = &mut smoke
        && !smoke.guests().is_empty()
    {
        smoke.guests().clear();
    }
    let session = replay.as_ref().and_then(|r| r.session.as_ref());
    let dt = clock.step(session, &driving, time.delta_secs());
    effects.now = crate::replay::drawn_tick(session, &driving);
    effects.show(driving.segment, session.map(|s| s.player.time));
    if effects.is_empty() && effects.slots.iter().all(|s| !s.drawn) {
        return;
    }
    let Ok(camera) = camera.single() else { return };
    let begun = std::time::Instant::now();
    if dt > 0. {
        let replay = replay.as_deref();
        effects.step(dt.min(LONGEST_STEP), |k| crate::replay::drawn_pose(replay, &driving, k));
    }
    let eye = camera.translation();
    let mut slots = std::mem::take(&mut effects.slots);
    for (i, slot) in slots.iter_mut().enumerate() {
        if let Some(texture) = slot.guest {
            if let Some(smoke) = &mut smoke {
                smoke.guests().extend(effects.sourced(i).map(|(source, spec, p)| spec.sprite(p, texture, source)));
            }
            continue;
        }
        let mut bits: Vec<_> = effects.bits(i).collect();
        // Blended particles from far to near; added ones need no order.
        if effects.sheets[i].1 != Draw::Add {
            let far = |p: &Particle| p.position.distance_squared(eye);
            bits.sort_by(|a, b| far(b.1).total_cmp(&far(a.1)));
        }
        let quads: Vec<Quad> = bits.iter().map(|(spec, p)| spec.quad(p, camera)).collect();
        // Once more after the last particle, to empty the mesh.
        if quads.is_empty() && !slot.drawn {
            continue;
        }
        slot.drawn = !quads.is_empty();
        const CORNERS: [u32; 6] = [0, 1, 2, 0, 2, 3];
        if let Some(stream) = stream.as_deref() {
            slot.quads.update(&quads, CORNERS, &slot.mesh, &mut meshes, stream);
            let corners = quads.iter().flat_map(|q| q.positions.map(Vec3::from_array));
            let bounds = bevy::camera::primitives::Aabb::enclosing(corners);
            stream.sort_centre(slot.entity, bounds.map_or(Vec3::ZERO, |b| b.center.into()));
        } else if let Some(mut target) = meshes.get_mut(&slot.mesh) {
            *target = assets::effect_mesh(
                quads.iter().flat_map(|q| q.positions).collect(),
                quads.iter().flat_map(|q| q.normals).collect(),
                quads.iter().flat_map(|q| q.uvs).collect(),
                quads.iter().flat_map(|q| [q.colour; 4]).collect(),
                (0..quads.len() as u32).flat_map(|k| CORNERS.map(|c| 4 * k + c)).collect(),
            );
        }
    }
    effects.slots = slots;
    assets::charge(assets::DEBRIS, begun);
}


#[cfg(test)]
impl EffectSystems {
    pub fn of(root: &Path, names: &[&str]) -> Self {
        let mut effects = Self { random: Random(1), ..default() };
        let textures = load(root, names, &mut effects.systems, &mut effects.sheets).unwrap();
        assert_eq!(textures.len(), effects.sheets.len());
        effects
    }

    pub fn names(&self) -> Vec<&str> {
        self.running.iter().map(|r| r.effect.as_str()).collect()
    }

    pub fn particles(&self) -> impl Iterator<Item = &Particle> {
        self.running.iter().flat_map(|r| &r.sources).flat_map(|s| &s.bits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(effect: &str) -> Start<'_> {
        Start {
            user: User::Contact,
            effect,
            frame: Frame::World,
            place: Vec3::ZERO,
            turn: Quat::IDENTITY,
            velocity: Vec3::X * 30.,
            strength: 1.,
            rate: None,
            lasts: true,
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn car_dust_goes_from_its_own_colour_to_the_smokes_and_nothing_else_changes() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let names = ["C_Car_Body_S", "C_Car_Body_M", "C_Car_Body_L", "C_Concrete"];
        let colours = |effects: &EffectSystems, name: &str| -> Vec<(String, [[f32; 3]; 2])> {
            effects.systems[name].iter().map(|s| (effects.sheets[s.look.slot].0.clone(), s.look.colour)).collect()
        };
        let before = EffectSystems::of(&root, &names);
        let at = |level| {
            let mut effects = EffectSystems::of(&root, &names);
            effects.lighten_car_dust(level);
            effects
        };
        let (same, middle, after) = (at(0.), at(0.5), at(1.));
        for name in names {
            let flat = |e: &EffectSystems| -> Vec<f32> { colours(e, name).into_iter().flat_map(|(_, c)| c.concat()).collect() };
            for (((own, same), middle), light) in flat(&before).into_iter().zip(flat(&same)).zip(flat(&middle)).zip(flat(&after)) {
                assert!((own - same).abs() < 1e-5 && own <= middle + 1e-5 && middle <= light + 1e-5, "{name}");
            }
        }
        assert_eq!(colours(&before, "C_Concrete"), colours(&after, "C_Concrete"));
        let mut lighter = 0;
        for name in &names[..3] {
            for ((sheet, old), (_, new)) in colours(&before, name).into_iter().zip(colours(&after, name)) {
                if !sheet.starts_with("SM33") {
                    assert_eq!(old, new, "{name} {sheet}");
                    continue;
                }
                for (old, new) in old.into_iter().zip(new) {
                    let mean = new.iter().sum::<f32>() / 3.;
                    assert!(mean > 0.519 && new.iter().zip(old).all(|(n, o)| *n >= o - 1e-5), "{name} {old:?} {new:?}");
                    lighter += usize::from(old != new);
                }
            }
        }
        assert!(lighter >= 8, "{lighter}");
    }

    /// Every shipped camera-facing smoke has a group of the tyre smoke, which
    /// limits its brightness, blends it on display values and fades it at
    /// surfaces. A texture that is not the tyres' is drawn whole.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn all_half_smoke_has_a_group() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let library = grid_tools::tyre_smoke::Library::load(&root).unwrap();
        let own = library.texture_names().len();
        let groups = crate::tyre_smoke::textures(&library);
        assert_eq!(groups.len(), crate::tyre_smoke::SHEETS);
        let names: Vec<String> = std::fs::read_dir(root.join("effects/particle_systems"))
            .unwrap()
            .filter_map(|f| Some(f.unwrap().file_name().to_str()?.strip_suffix(".xml")?.to_owned()))
            .filter(|n| ["V_", "C_"].iter().any(|p| n.starts_with(p)) || ["Bumper_Sparks", "Metal_Sprk_Col", "Wheel_Rim"].contains(&n.as_str()))
            .collect();
        let effects = EffectSystems::of(&root, &names.iter().map(String::as_str).collect::<Vec<_>>());
        let mut guests = 0;
        for (slot, (texture, _)) in effects.sheets.iter().enumerate().filter(|(_, s)| s.1 == Draw::Smoke) {
            let group = groups.iter().position(|g| g == texture).unwrap_or_else(|| panic!("{texture} has no group"));
            if group >= own {
                guests += 1;
                let looks = effects.systems.values().flatten().filter(|s| s.look.slot == slot);
                assert!(looks.into_iter().all(|s| (s.look.columns, s.look.rows) == (1, 1)), "{texture}");
            }
        }
        assert_eq!(guests, 1);
    }

    /// The glow of the bumper's sparks is drawn with the tyre smoke, in the
    /// stored colours.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn half_smoke_goes_to_the_tyre_smoke() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let mut effects = EffectSystems::of(&root, &["Bumper_Sparks"]);
        effects.start(start("Bumper_Sparks")).unwrap();
        (0..100).for_each(|_| effects.step(0.01, |_| None));
        let library = grid_tools::tyre_smoke::Library::load(&root).unwrap();
        for (name, _) in effects.sheets.iter().filter(|(_, draw)| *draw == Draw::Smoke) {
            assert!(library.texture_names().contains(&name.as_str()), "{name}");
        }
        let glow = effects.sheets.iter().position(|s| *s == ("SM38.tga".to_owned(), Draw::Smoke)).unwrap();
        assert!(effects.bits(glow).count() > 5);
        for (spec, p) in effects.bits(glow) {
            let sprite = spec.sprite(p, 3, 0);
            assert_eq!((sprite.texture, sprite.position), (3, p.position.to_array()));
            assert!(sprite.size[0] > 0. && sprite.colour[0] > sprite.colour[2], "{sprite:?}");
        }
    }

    /// A system that rides with a car is born where the car is, and ends with it.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn a_system_rides_with_its_car_until_it_is_stopped() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let mut effects = EffectSystems::of(&root, &["Bumper_Sparks"]);
        assert_eq!(effects.start(start("Absent")), None);
        let ride = Start { frame: Frame::Car(2), place: Vec3::Z, velocity: Vec3::ZERO, ..start("Bumper_Sparks") };
        let id = effects.start(ride).unwrap();
        let car = Mat4::from_rotation_translation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2), Vec3::Y * 50.);
        effects.step(0.05, |k| (k == 2).then_some(car));
        assert!(effects.particles().count() > 0);
        for p in effects.particles() {
            assert!(p.position.distance(Vec3::new(1., 50., 0.)) < 3., "{p:?}");
        }
        // The place of a birth in its system turns with the car.
        let spec = Spec { position: Vec3::Z * 0.4, half: Vec3::ZERO, ..effects.systems.remove("Bumper_Sparks").unwrap().remove(0) };
        let quarter = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let born = |parent| spec.birth(Vec3::Y, parent, quarter, Vec3::ZERO, &mut Random(1)).position;
        assert!(born(quarter).distance(Vec3::new(0.4, 1., 0.)) < 1e-5);
        assert!(born(Quat::IDENTITY).distance(Vec3::new(0., 1., 0.4)) < 1e-5);
        effects.systems.insert("Bumper_Sparks".into(), vec![spec]);
        effects.stop(id);
        (0..600).for_each(|_| effects.step(0.05, |_| Some(car)));
        assert!(effects.is_empty() && effects.get_mut(id).is_none());
        // One limit for all users; each clears its own.
        for _ in 0..200 {
            effects.start(Start { lasts: false, ..start("Bumper_Sparks") });
        }
        assert_eq!(effects.names().len(), SYSTEM_LIMIT);
        (0..100).for_each(|_| effects.step(0.05, |_| None));
        assert!(effects.particles().count() <= PARTICLE_LIMIT);
        effects.clear(User::Contact);
        assert!(effects.is_empty());
    }

    /// A contact belongs to a tick and the cars are drawn before or after it:
    /// its system starts where the drawn car is, and only once.
    #[test]
    fn a_contact_stands_where_its_car_is_drawn() {
        for (now, x) in [(9.25, 10. - 0.75 * 0.48), (10., 10.), (10.5, 10. + 0.5 * 0.48)] {
            let mut effects = EffectSystems { random: Random(1), now, ..default() };
            effects.systems.insert("Any".into(), vec![]);
            effects.contacts_of(10.);
            let id = effects.start(Start { place: Vec3::X * 2., ..start("Any") }).unwrap();
            effects.place(id, Vec3::X * 10.);
            // `Any` has no emitters, so a step ends it: look at the step itself.
            let mut running = effects.running.remove(0);
            running.settle(now);
            running.settle(now);
            assert!((running.place.x - x).abs() < 1e-4, "{now} {}", running.place);
        }
        let mut effects = EffectSystems::default();
        effects.systems.insert("Any".into(), vec![]);
        effects.start(start("Any")).unwrap();
        effects.running[0].settle(500.);
        assert_eq!(effects.running[0].place, Vec3::ZERO);
    }

    /// Sparks are streaks along their flight: the files name two types for it.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn sparks_lie_along_their_flight() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let camera = GlobalTransform::from_translation(Vec3::new(0., 3., 12.));
        for effect in ["Wheel_Rim", "Metal_Sparks"] {
            let mut effects = EffectSystems::of(&root, &[effect]);
            effects.start(start(effect)).unwrap();
            (0..10).for_each(|_| effects.step(0.01, |_| None));
            let sheet = effects.sheets.iter().position(|s| *s == ("sparks18.tga".to_owned(), Draw::Add)).unwrap();
            assert!(effects.bits(sheet).count() > 3, "{effect}");
            for (spec, p) in effects.bits(sheet) {
                let corners = spec.quad(p, &camera).positions.map(Vec3::from_array);
                let along = (corners[3] - corners[0]).normalize();
                assert!(along.dot(p.velocity.normalize()) > 0.999, "{effect} {along} {}", p.velocity);
            }
        }
    }

    /// A new race, a replay that opens or ends and a step back in it clear the
    /// effects; a replay that plays on or stands still keeps them.
    #[test]
    fn a_replay_that_steps_back_clears_the_effects() {
        let mut effects = EffectSystems { random: Random(1), ..default() };
        effects.systems.insert("Any".into(), vec![]);
        effects.show(4, None);
        for (segment, replay, kept) in [
            (4, None, true),
            (5, None, false),
            (5, Some(12.), false),
            (5, Some(12.), true),
            (5, Some(12.5), true),
            (5, Some(12.4), false),
            (5, None, false),
        ] {
            effects.clear(User::Contact);
            effects.start(start("Any")).unwrap();
            effects.show(segment, replay);
            assert_eq!(!effects.is_empty(), kept, "{segment} {replay:?}");
        }
    }

    /// Two hits of every one of 60 frames a second and a scrape, for five
    /// seconds: the particles stay in bounds. Prints their time per frame.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn a_pile_up_stays_in_bounds() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let hits = ["C_Car_Body_L", "C_Concrete", "C_Tyre_Wall", "C_Wood_Barrier"];
        let mut effects = EffectSystems::of(&root, &[&hits[..], &["Metal_Sprk_Col"]].concat());
        effects.start(start("Metal_Sprk_Col")).unwrap();
        let camera = GlobalTransform::from_translation(Vec3::new(0., 2., 8.));
        let (mut most, mut longest, mut total) = (0, 0f32, 0f32);
        for i in 0..300 {
            for effect in [hits[i % 4], hits[(i + 1) % 4]] {
                effects.start(Start { lasts: false, ..start(effect) });
            }
            let begun = std::time::Instant::now();
            effects.step(1. / 60., |_| None);
            let quads: usize = (0..effects.sheets.len())
                .map(|k| effects.bits(k).map(|(spec, p)| spec.quad(p, &camera)).collect::<Vec<_>>().len())
                .sum();
            let spent = begun.elapsed().as_secs_f32() * 1000.;
            assert_eq!(quads, effects.particles().count());
            (most, longest, total) = (most.max(quads), longest.max(spent), total + spent);
        }
        println!("pile-up: {most} particles at most, {:.3} ms a frame, {longest:.3} at most", total / 300.);
        assert!(most > 200 && most <= PARTICLE_LIMIT && effects.names().len() <= SYSTEM_LIMIT + 1);
    }
}
