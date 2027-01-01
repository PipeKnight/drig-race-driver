//! Sparks, dust, grass and splinters where a car or a part it drags touches
//! something: the original's contact effects (0x65BA10;
//! docs/GROUND_EFFECTS_RESEARCH.md §7).
//! `grid_tools::contact_effects` decides which particle system runs where;
//! `effect_systems` runs and draws it. Presentation only.
use bevy::prelude::*;
use grid_formats::kickup;
use grid_tools::{
    contact_effects::{Decision, Materials, Meeting, SCRAPE_SPEED, Scraper, Surface, decide},
    dynamic_props::Ride,
    prop_audio::part_material,
    source_vehicle::DELTA,
};
use std::{collections::HashMap, path::Path};

use crate::{
    effect_systems::{EffectSystems, Frame, Start, User, axes},
    engine_sound::Listening,
    ground_effect_assets as assets,
    replay::{PendingTouches, Replay, SEEK_TICKS, frame::Touch, tick_at},
    wheel_debris::WheelDebris,
    wheel_ground::{Wheel, WheelGround},
};

/// `effects/tunePfx.xml` ignoreDist: no effect starts farther from the camera.
const IGNORE_DISTANCE: f32 = 400.;
/// The original's messages per frame (0x65BA10, manager +0x80).
const CONTACT_LIMIT: usize = 10;
/// 0x65BA10 starts single effects once per frame of the whole race. AUTHORED:
/// the frame is that of 60 Hz, whatever the machine shows.
const PERIOD: f32 = 1. / 60.;

#[derive(Resource)]
pub(crate) struct ContactSparks {
    materials: Materials,
    scraper: Scraper,
    /// The scrape's serial and its system.
    scrape: Option<(u64, Option<u64>)>,
    /// The particle system of a rim on the road, and those that run by car
    /// and wheel.
    rim: Option<String>,
    rims: HashMap<(usize, usize), u64>,
    ticked: Option<(u64, u64)>,
    /// The time an open replay showed last.
    replayed: Option<f64>,
    /// Seconds until the next single effects may start ([`PERIOD`]).
    wait: f32,
    /// Scripted runs with `GRID_CONTACT_SPARKS` print every start.
    trace: bool,
}

impl ContactSparks {
    fn new(materials: Materials) -> Self {
        Self {
            materials,
            scraper: Scraper::default(),
            scrape: None,
            rim: None,
            rims: HashMap::new(),
            ticked: None,
            replayed: None,
            wait: 0.,
            trace: false,
        }
    }

    fn clear(&mut self, effects: &mut EffectSystems) {
        self.scraper = Scraper::default();
        self.scrape = None;
        self.rims.clear();
        effects.clear(User::Contact);
    }

    fn update(&mut self, dt: f32) {
        self.scraper.update(dt);
        self.wait = (self.wait - dt).max(-dt);
    }

    /// The contacts of one tick, with the pose of the car's body at each.
    fn touch(&mut self, contacts: &[Touch], pose: impl Fn(&Touch) -> Option<Mat4>, effects: &mut EffectSystems) {
        for contact in contacts {
            let Touch { tick, car, point, ref meeting, .. } = *contact;
            let [Some(first), Some(second)] = contact.materials.map(|m| self.materials.at(m)) else { continue };
            let decision = decide(first, second, meeting);
            if let Some(effect) = decision.scrape {
                self.scraper.touch(effect, point, meeting.normal, meeting.slide());
            }
            let place = Vec3::from_array(point);
            let normal = Vec3::from_array(meeting.normal);
            let [own, other] = decision.impacts;
            // [I] A contact without effects leaves the frame to the next one.
            if own.or(other).is_none() || self.wait > 0. {
                continue;
            }
            self.wait += PERIOD;
            if self.trace {
                println!("contact_hit tick={tick} car={car} effects={:?} strengths={:?} at={point:?}", decision.impacts, meeting.strengths);
            }
            let start = |effect, side: f32, velocity| Start {
                user: User::Contact,
                effect,
                frame: Frame::World,
                place: place + side * 0.01 * normal,
                turn: axes(Vec3::ZERO, side * normal),
                velocity: Vec3::from_array(velocity),
                strength: 1.,
                rate: None,
                lasts: false,
            };
            let [moves, met] = meeting.velocities;
            // The car's own rides on with it, the other's keeps the other's way.
            if let Some((effect, body)) = own.zip(pose(contact)) {
                let world = start(effect, -1., moves);
                let (_, turn, _) = body.to_scale_rotation_translation();
                effects.start(Start {
                    frame: Frame::Car(car.into()),
                    place: body.inverse().transform_point3(world.place),
                    turn: turn.inverse() * world.turn,
                    ..world
                });
            }
            if let Some(effect) = other {
                effects.start(start(effect, 1., met));
            }
        }
        self.follow(!contacts.is_empty(), effects);
    }

    /// 0x6574F0: a flat wheel on hard ground sparks from its rim. `rate` is that
    /// of its system by car and wheel, 0 for none.
    fn roll(&mut self, cars: &[[Wheel; 4]], rate: impl Fn(usize, &Wheel) -> f32, effects: &mut EffectSystems) {
        let Some(rim) = &self.rim else { return };
        let mut kept = HashMap::new();
        for (car, wheels) in cars.iter().enumerate() {
            for (k, wheel) in wheels.iter().enumerate().filter(|(_, w)| w.rim && w.contact) {
                let strength = if self.materials.sparks(wheel.code) { rate(car, wheel) } else { 0. };
                if strength <= 0. {
                    continue;
                }
                let (up, ahead) = (wheel.normal, wheel.forward);
                let turn = Quat::from_mat3(&Mat3::from_cols(up.cross(ahead), up, ahead));
                let system = self.rims.get(&(car, k)).copied().filter(|&id| effects.get_mut(id).is_some());
                let start = Start {
                    user: User::Contact,
                    effect: rim,
                    frame: Frame::World,
                    place: wheel.point,
                    turn,
                    velocity: wheel.velocity,
                    strength,
                    rate: None,
                    lasts: true,
                };
                let Some(id) = system.or_else(|| effects.start(start)) else { continue };
                if let Some(r) = effects.get_mut(id) {
                    (r.turn, r.velocity, r.strength) = (turn, start.velocity, strength);
                }
                effects.place(id, start.place);
                kept.insert((car, k), id);
            }
        }
        for (wheel, id) in std::mem::replace(&mut self.rims, kept) {
            if self.rims.get(&wheel) != Some(&id) {
                effects.stop(id);
            }
        }
    }

    /// The system of the scrape follows it; a scrape that ended stops its own.
    fn follow(&mut self, touched: bool, effects: &mut EffectSystems) {
        let running = self.scraper.running.as_ref();
        if let Some((serial, system)) = self.scrape
            && running.is_none_or(|s| s.serial != serial)
        {
            system.into_iter().for_each(|id| effects.stop(id));
            self.scrape = None;
        }
        let Some(scrape) = running else { return };
        let place = Vec3::from_array(scrape.point);
        if let Some((_, system)) = self.scrape {
            if let Some(id) = system.filter(|_| touched) {
                effects.place(id, place);
            }
            return;
        }
        let velocity = Vec3::from_array(scrape.velocity);
        let [least, full] = SCRAPE_SPEED;
        let strength = ((velocity.length() - least) / (full - least)).clamp(0., 1.);
        if self.trace {
            println!("contact_scrape effect={} strength={strength:.2} at={:?}", scrape.effect, scrape.point);
        }
        let system = effects.start(Start {
            user: User::Contact,
            effect: &scrape.effect,
            frame: Frame::World,
            place,
            turn: axes(velocity, Vec3::from_array(scrape.normal)),
            velocity,
            strength,
            rate: None,
            lasts: true,
        });
        self.scrape = Some((scrape.serial, system));
    }
}

/// A hanging part on the road or along a wall or a prop (0x65CDE0): its
/// impulse over its mass is its speed, and what it met counts as without a
/// body.
fn riding(ride: &Ride, tick: u64, materials: &Materials) -> Option<Touch> {
    let own = materials.index(Surface::Named(part_material(Some(ride.part), false)?))?;
    let speed = Vec3::from_array(ride.velocity).length();
    Some(Touch {
        tick,
        car: ride.car.try_into().ok()?,
        materials: [own, materials.index(ride.on)?],
        point: ride.point,
        meeting: Meeting {
            normal: ride.normal,
            velocities: [ride.velocity, [0.; 3]],
            strengths: [speed; 2],
        },
    })
}

/// The first contacts near the camera that could show something.
fn first_near(contacts: impl Iterator<Item = Touch>, camera: Option<Vec3>) -> Vec<Touch> {
    let near = |t: &Touch| camera.is_some_and(|c| c.distance(t.point.into()) < IGNORE_DISTANCE);
    contacts.filter(near).take(CONTACT_LIMIT).collect()
}

/// The brightness of the dust of two cars that touch in the enhanced look
/// ([`EffectSystems::lighten_car_dust`]), chosen by the owner; `GRID_CAR_DUST` tries another.
const CAR_DUST: f32 = 0.65;

pub(crate) fn install(app: &mut App, root: &Path, enhanced: bool) -> Result<(), Box<dyn std::error::Error>> {
    let materials = Materials::load(root).map_err(|e| e.to_string())?;
    let text = grid_formats::game_fs::read_to_string(root.join("effects/particleMaterials.xml"))?;
    let rim = (kickup::read_materials(&text)?.into_iter()).find(|k| k.material == "SPRK").map(|k| k.effect);
    let names: Vec<&str> = materials.effects().into_iter().chain(rim.as_deref()).collect();
    crate::effect_systems::add(app, root, &names)?;
    if enhanced {
        let tried = crate::dev::var("GRID_CAR_DUST").ok().and_then(|v| v.parse::<f32>().ok());
        app.world_mut().resource_mut::<EffectSystems>().lighten_car_dust(tried.unwrap_or(CAR_DUST).clamp(0., 1.));
    }
    let trace = crate::dev::var_os("GRID_CONTACT_SPARKS").is_some();
    app.insert_resource(ContactSparks { trace, rim, ..ContactSparks::new(materials) })
        .add_systems(FixedUpdate, (tick, rims).chain().after(crate::wheel_ground::update))
        .add_systems(Update, replayed.after(super::replay::control).before(crate::effect_systems::present));
    Ok(())
}

type Camera<'w, 's> = Query<'w, 's, &'static GlobalTransform, With<super::ViewerCamera>>;

/// Once per vehicle tick: the contacts of every car near the camera and the
/// parts that ride on the road.
pub(crate) fn tick(
    mut sparks: ResMut<ContactSparks>,
    mut effects: ResMut<EffectSystems>,
    driving: Res<super::Driving>,
    listening: Listening,
    camera: Camera,
    pending: Option<ResMut<PendingTouches>>,
) {
    let now = (driving.segment, driving.runtime.ticks);
    if sparks.ticked == Some(now) || listening.replayed().is_some() {
        return;
    }
    let begun = std::time::Instant::now();
    if sparks.ticked.is_none_or(|(segment, _)| segment != driving.segment) {
        sparks.clear(&mut effects);
    }
    sparks.ticked = Some(now);
    sparks.update(DELTA);
    effects.contacts_of(now.1 as f64);
    let camera = camera.single().ok().map(GlobalTransform::translation);
    let contacts = contacts(&driving, &sparks.materials);
    let shown = first_near(contacts.iter().copied(), camera);
    sparks.touch(&shown, |t| driving.pose_of(t.car.into()).map(|p| Mat4::from_cols_array(&p)), &mut effects);
    // For the replay, whose camera may stand anywhere.
    if let Some(mut pending) = pending {
        let room = PendingTouches::LIMIT.saturating_sub(pending.0.len());
        pending.0.extend(contacts.into_iter().filter(|t| shows(&sparks.materials, t)).take(room));
    }
    assets::charge(assets::TICK, begun);
}

/// Once per vehicle tick: the rims of flat wheels.
fn rims(
    mut sparks: ResMut<ContactSparks>,
    mut effects: ResMut<EffectSystems>,
    (ground, debris): (Res<WheelGround>, Option<Res<WheelDebris>>),
    (driving, listening): (Res<super::Driving>, Listening),
    camera: Camera,
) {
    if !ground.is_changed() || listening.replayed().is_some() {
        return;
    }
    effects.contacts_of(driving.runtime.ticks as f64);
    let (Some(debris), Ok(camera)) = (debris, camera.single()) else { return };
    sparks.roll(&ground.cars, |car, wheel| rim_rate(&debris, car, wheel, camera.translation()), &mut effects);
}

/// 0x65C1CC: the frame's first contact of known materials takes the turn of the
/// single effects, whether it starts one or not; the others can only scrape.
/// None for a contact that could show nothing.
fn in_turn(taken: &mut bool, mut meeting: Meeting, met: impl FnOnce() -> Option<u16>) -> Option<(u16, Meeting)> {
    if *taken {
        meeting.strengths = [0.; 2];
        if !meeting.matters() {
            return None;
        }
    }
    let met = met()?;
    *taken = true;
    meeting.matters().then_some((met, meeting))
}

/// The contacts of the tick that could show something.
fn contacts(driving: &super::Driving, materials: &Materials) -> Vec<Touch> {
    let multi = driving.opponents.as_ref().map(|o| &o.multi);
    let touches = match multi {
        Some(multi) => multi.touches(|_| true),
        None => driving.runtime.touches(|_| true),
    };
    let props = match multi {
        Some(multi) => multi.dynamic_props(),
        None => driving.runtime.dynamic_props(),
    };
    let rides = props.map_or(&[][..], |p| &p.rides);
    if touches.is_empty() && rides.is_empty() {
        return Vec::new();
    }
    let tick = driving.runtime.ticks;
    let Some(body) = materials.index(Surface::Code(*b"CAR_")) else { return Vec::new() };
    let mut taken = false;
    let solved = touches.iter().filter_map(|t| {
        let surface = || {
            materials.index(match multi {
                Some(multi) => multi.touched_surface(t),
                None => driving.runtime.touched_surface(t),
            }?)
        };
        let meeting = Meeting { normal: t.normal, velocities: t.velocities, strengths: t.strengths };
        let (met, meeting) = in_turn(&mut taken, meeting, surface)?;
        Some(Touch { tick, car: t.car.try_into().ok()?, materials: [body, met], point: t.point, meeting })
    });
    let hanging = rides.iter().filter_map(|r| riding(r, tick, materials));
    solved.chain(hanging).collect()
}

/// Whether a contact starts or feeds an effect; a replay needs no other.
fn shows(materials: &Materials, touch: &Touch) -> bool {
    let [Some(own), Some(other)] = touch.materials.map(|m| materials.at(m)) else { return false };
    decide(own, other, &touch.meeting) != Decision::default()
}

/// A replay runs the recorded contacts and the wheels of each tick it plays,
/// as [`tick`] and [`rims`] did in the race. The particles are random, so the
/// systems are the same and not their sparks.
fn replayed(
    mut sparks: ResMut<ContactSparks>,
    mut effects: ResMut<EffectSystems>,
    replay: Option<Res<Replay>>,
    driving: Res<super::Driving>,
    debris: Option<Res<WheelDebris>>,
    camera: Camera,
) {
    let session = replay.as_ref().and_then(|r| r.session.as_ref());
    let time = session.map(|s| s.player.time);
    let last = std::mem::replace(&mut sparks.replayed, time);
    let Some((session, time)) = session.zip(time) else {
        // The live race starts afresh.
        if last.is_some() {
            sparks.clear(&mut effects);
        }
        return;
    };
    let far = SEEK_TICKS as f64 * f64::from(DELTA);
    if last.is_none_or(|last| time < last || time - last > far) {
        sparks.clear(&mut effects);
    }
    let Some(shown) = session.shown.as_ref().filter(|_| session.advanced > 0) else { return };
    let camera = camera.single().ok().map(GlobalTransform::translation);
    // The shown car is up to a tick past a contact's own.
    let pose = |t: &Touch| {
        let car = shown.cars.get(usize::from(t.car))?;
        let since = (time - t.tick as f64 * f64::from(DELTA)) as f32;
        Some(Mat4::from_translation(-car.velocity * since) * car.pose.to_mat4())
    };
    let to = tick_at(time);
    for tick in to + 1 - u64::from(session.advanced)..=to {
        sparks.update(DELTA);
        effects.contacts_of(tick as f64);
        let contacts = first_near(session.touched.iter().filter(|t| t.tick == tick).copied(), camera);
        sparks.touch(&contacts, pose, &mut effects);
    }
    let (Some(debris), Some(camera)) = (debris, camera) else { return };
    // The wheels are those of the shown time.
    effects.contacts_of(time / f64::from(DELTA));
    let surfaces = driving.runtime.surfaces();
    let wheels: Vec<_> = (shown.cars.iter())
        .map(|c| crate::wheel_ground::replayed(c, |token| surfaces.code_with_height_offset(token)))
        .collect();
    sparks.roll(&wheels, |car, wheel| rim_rate(&debris, car, wheel, camera), &mut effects);
}

fn rim_rate(debris: &WheelDebris, car: usize, wheel: &Wheel, camera: Vec3) -> f32 {
    let distance = camera.distance(wheel.point);
    if distance < IGNORE_DISTANCE { debris.rim_rate(wheel, car > 0, distance) } else { 0. }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> std::path::PathBuf {
        std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required").into()
    }

    #[test]
    fn the_axes_follow_the_slide_and_the_normal() {
        for (slide, normal) in [(Vec3::X, Vec3::Y), (Vec3::new(3., 1., -2.), Vec3::Y), (Vec3::ZERO, -Vec3::Y)] {
            let q = axes(slide, normal);
            assert!((q * Vec3::Z).distance(normal) < 1e-5);
            assert!(slide == Vec3::ZERO || (q * Vec3::X).dot(slide) > 0.);
        }
    }

    /// A hanging bumper on tarmac: the shipped sparks burn at its place while
    /// it slides and end after the last contact.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn a_sliding_bumper_sparks_until_it_leaves_the_road() {
        let root = game();
        let materials = Materials::load(&root).unwrap();
        let mut effects = EffectSystems::of(&root, &materials.effects());
        let rules = materials.clone();
        let contact = |ride: Ride| riding(&ride, 1, &rules).unwrap();
        let still = |_: &Touch| Some(Mat4::IDENTITY);
        let mut sparks = ContactSparks::new(materials);
        let ride = |tick: usize| Ride {
            car: 0,
            part: "bumper_bm",
            point: [0.3 * tick as f32, 2., 0.],
            normal: [0., 1., 0.],
            velocity: [30., 0., 0.],
            on: Surface::Code(*b"TARM"),
        };
        let mut most = 0;
        for tick in 0..100 {
            sparks.update(0.01);
            sparks.touch(&[contact(ride(tick))], still, &mut effects);
            effects.step(0.01, |_| None);
            most = most.max(effects.particles().count());
        }
        assert_eq!(effects.names(), ["Bumper_Sparks"]);
        assert!(most > 50, "{most}");
        for p in effects.particles() {
            // Every direction: those sent down are hidden by the road.
            assert!(p.position.is_finite() && p.position.distance(Vec3::new(30., 2., 0.)) < 20., "{p:?}");
        }
        for _ in 0..200 {
            sparks.update(0.01);
            sparks.touch(&[], still, &mut effects);
            effects.step(0.01, |_| None);
        }
        assert!(effects.is_empty());
        // A scrape that starts slowly has few sparks, also when it gets faster.
        for tick in 0..100 {
            let speed = if tick == 0 { 5.5 } else { 30. };
            sparks.update(0.01);
            sparks.touch(&[contact(Ride { velocity: [speed, 0., 0.], ..ride(tick) })], still, &mut effects);
            effects.step(0.01, |_| None);
        }
        let few = effects.particles().count();
        assert!((1..most / 5).contains(&few), "{few} of {most}");
        sparks.clear(&mut effects);
        assert!(effects.is_empty());
    }

    /// A car along a concrete wall: its own dust rides with it, one start a
    /// frame, and the wall's scrape stays where the car touches.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn a_car_against_a_wall_starts_both_sides_once_a_frame() {
        let root = game();
        let materials = Materials::load(&root).unwrap();
        let mut effects = EffectSystems::of(&root, &materials.effects());
        let sides = [*b"CAR_", *b"SHTC"].map(|c| materials.index(Surface::Code(c)).unwrap());
        let there = |_: &Touch| Some(Mat4::from_translation(Vec3::new(100., 0., 0.)));
        let mut sparks = ContactSparks::new(materials);
        let contact = |velocity: [f32; 3], strength: f32| Touch {
            tick: 1,
            car: 3,
            materials: sides,
            point: [101., 0.5, 0.],
            meeting: Meeting { normal: [-1., 0., 0.], velocities: [velocity, [0.; 3]], strengths: [strength; 2] },
        };
        // A hit straight on: the car's and the wall's, once until a frame shows.
        let hit = [contact([12., 0., 0.], 11.), contact([12., 0., 0.], 11.)];
        sparks.touch(&hit, there, &mut effects);
        sparks.touch(&hit, there, &mut effects);
        assert_eq!(effects.names(), ["C_Car_Body_L", "C_Car_Floor"]);
        effects.step(0.01, |k| (k == 3).then(|| Mat4::from_translation(Vec3::new(100., 0., 0.))));
        for p in effects.particles() {
            assert!(p.position.distance(Vec3::new(101., 0.5, 0.)) < 3., "{p:?}");
        }
        sparks.clear(&mut effects);
        // Along the wall: the car's small effect and the scrape.
        sparks.wait = 0.;
        sparks.touch(&[contact([1., 0., 40.], 1.)], there, &mut effects);
        assert_eq!(effects.names(), ["C_Car_Body_S", "C_Car_Floor"]);
        // A light touch without sliding does nothing.
        sparks.clear(&mut effects);
        sparks.wait = 0.;
        sparks.touch(&[contact([0.1, 0., 0.], 0.1)], there, &mut effects);
        assert!(effects.is_empty() && sparks.wait <= 0.);
    }

    #[test]
    fn the_first_contact_takes_the_turn_even_without_an_effect() {
        let meeting = |speed: f32, strength: f32| Meeting {
            normal: [1., 0., 0.],
            velocities: [[0., 0., speed], [0.; 3]],
            strengths: [strength; 2],
        };
        let mut taken = false;
        // Of an unknown material: it does not count.
        assert_eq!(in_turn(&mut taken, meeting(0., 9.), || None), None);
        assert!(!taken);
        // A light touch shows nothing and still takes the turn.
        assert_eq!(in_turn(&mut taken, meeting(0., 0.1), || Some(1)), None);
        assert!(taken);
        // The hard hit after it has no dust; a sliding one may scrape.
        assert_eq!(in_turn(&mut taken, meeting(0., 9.), || Some(1)), None);
        assert_eq!(in_turn(&mut taken, meeting(20., 9.), || Some(1)), Some((1, meeting(20., 0.))));
        assert_eq!(in_turn(&mut false, meeting(0., 9.), || Some(1)), Some((1, meeting(0., 9.))));
    }

    /// A flat wheel: its rim sparks on the road at the wheel's place, not on
    /// gravel, and ends when the car stops.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn a_flat_wheel_sparks_on_hard_ground() {
        let root = game();
        let materials = Materials::load(&root).unwrap();
        let mut effects = EffectSystems::of(&root, &["Wheel_Rim"]);
        let mut sparks = ContactSparks { rim: Some("Wheel_Rim".into()), ..ContactSparks::new(materials) };
        let wheel = |x: f32, code: &[u8; 4], rim| Wheel {
            contact: true,
            code: *code,
            rim,
            point: Vec3::new(x, 0., 0.),
            normal: Vec3::Y,
            forward: Vec3::Z,
            velocity: Vec3::Z * 30.,
            ..default()
        };
        let car = |z: f32| {
            let mut wheels = [wheel(1., b"STDR", false), wheel(2., b"STDR", true), wheel(3., b"LGDR", true), default()];
            wheels.iter_mut().for_each(|w| w.point.z = z);
            [wheels]
        };
        for tick in 0..100 {
            sparks.roll(&car(0.3 * tick as f32), |_, _| 1., &mut effects);
            effects.step(0.01, |_| None);
        }
        assert_eq!(effects.names(), ["Wheel_Rim"]);
        assert!(effects.particles().count() > 5);
        for p in effects.particles() {
            assert!((p.position.x - 2.).abs() < 1. && p.position.z > 15., "{p:?}");
        }
        sparks.roll(&car(30.), |_, _| 0., &mut effects);
        assert!(sparks.rims.is_empty());
        (0..200).for_each(|_| effects.step(0.01, |_| None));
        assert!(effects.is_empty());
    }
}
