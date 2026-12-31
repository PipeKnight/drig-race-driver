//! The car on the garage's first slot follows the car pages: a card that
//! rests for three seconds, or View Car at once (0x53F250), brings its car
//! (docs/GARAGE_WORLD.md "The car on show"). The new car goes through the
//! steps of the start (`main.rs`) in a thread; then the scene's own setup
//! draws it, and the old one leaves.
use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
};

use crate::{
    Car, CarModel, Field, body_occlusion, car_baked_shading, car_load, car_reflection_overlay, car_reflections,
    garage_cars, garage_look, garage_repaint, garage_world::GarageCamera, graphics, ground_ao, lamp_materials, livery_borders, mapped_ornament, scene_setup,
    shadow_layout,
};
use grid_tools::route::Route;

/// What every car of this garage needs to be made ready.
pub(crate) struct Kit {
    pub root: PathBuf,
    pub route: Route,
    pub lod: String,
    pub graphics: graphics::Settings,
    pub planar: bool,
    pub layer_drawn: bool,
    pub light: car_baked_shading::Light,
    /// What stands round the car, for View Car's free look.
    pub ground: Option<Arc<garage_look::Ground>>,
}

/// A car as the scene's setup takes it.
struct Fresh {
    wear: garage_repaint::Wear,
    car: Car,
    field: Field,
    occlusion: body_occlusion::Prepared,
    #[cfg(feature = "paint-specular")]
    specular: crate::body_specular::Prepared,
    masks: car_reflection_overlay::Masks,
    tint: Option<car_baked_shading::SunTint>,
    coat: garage_repaint::Coat,
    fit: shadow_layout::VehicleFit,
    contact: Option<ground_ao::Contact>,
    limits: Option<Arc<garage_look::Limits>>,
}

impl Kit {
    fn prepare(&self, model: CarModel, wear: garage_repaint::Wear) -> Result<Fresh, Box<dyn std::error::Error>> {
        let (root, graphics) = (&self.root, &self.graphics);
        let place = garage_cars::parked(root, &self.route, &model, "slot_00")?;
        let mut car = Car { track: true, ..Car::default() };
        let exterior = car_load::append_car(root, &self.lod, &mut car, place, &model, 0, None)?;
        let limits = self.ground.as_ref().and_then(|ground| ground.limits(&car, place));
        garage_cars::paint(root, &model, &mut car, 0, &wear)?;
        let field = Field { models: vec![model.clone()], car_model: vec![0] };
        #[cfg(feature = "paint-specular")]
        let specular = match graphics.source_body_specular {
            true => crate::body_specular::prepare(&car, &field, graphics.white_body_specular)?,
            false => Default::default(),
        };
        let occlusion = if graphics.source_body_occlusion { body_occlusion::prepare(&car, &field)? } else { Default::default() };
        lamp_materials::prepare_frames(&mut car, graphics.lamp_reflectors, graphics.lamp_lenses)?;
        lamp_materials::validate(&car, graphics.lamp_reflectors, graphics.lamp_lenses)?;
        let mut masks = match self.layer_drawn || self.planar {
            true => car_reflection_overlay::Masks::prepare(root, &car, &field, &[None], self.planar),
            false => Default::default(),
        };
        livery_borders::apply(&mut car, masks.low_liveries_mut());
        let mut tint = car_baked_shading::apply(&mut car, &field, |model| masks.normal(model), self.light, self.layer_drawn, true);
        let mut bodies = tint.as_mut().map(car_baked_shading::SunTint::take_bodies).unwrap_or_default();
        let coat = garage_repaint::Coat::new(&model, garage_cars::body_key(&model, 0), &car, &mut bodies);
        Ok(Fresh {
            wear,
            car,
            field,
            occlusion,
            #[cfg(feature = "paint-specular")]
            specular,
            masks,
            tint,
            coat,
            limits,
            fit: shadow_layout::VehicleFit { exterior: exterior.union, anchor: place },
            contact: ground_ao::Contact::read(root, &model)
                .inspect_err(|error| warn!("Vehicle AO unavailable for {}: {error}", model.stem()))
                .ok(),
        })
    }
}

/// While this is there the scene's setup draws one more car, and nothing else.
#[derive(Resource)]
pub(crate) struct Arriving;

type Ready = Mutex<mpsc::Receiver<Option<Box<Fresh>>>>;

/// The first slot: the car on it and the one on its way.
#[derive(Resource)]
pub(crate) struct Floor {
    kit: Arc<Kit>,
    /// The stem of the car that stands there.
    shown: String,
    wanted: Option<(String, garage_repaint::Wear)>,
    job: Option<(String, Ready)>,
    fresh: Option<Box<Fresh>>,
}

impl Floor {
    /// Asks for the car `stem`; the newest wish counts.
    pub(crate) fn want(&mut self, stem: &str, wear: garage_repaint::Wear) {
        self.wanted = Some((stem.to_owned(), wear));
    }

    /// The car that was asked for is not there yet.
    pub(crate) fn busy(&self) -> bool {
        self.wanted.is_some() || self.job.is_some() || self.fresh.is_some()
    }
}

pub(crate) fn install(app: &mut App, kit: Kit, shown: &str) {
    app.insert_resource(Floor { kit: Arc::new(kit), shown: shown.to_owned(), wanted: None, job: None, fresh: None })
        .add_systems(Update, (work, arrive.run_if(|floor: Res<Floor>| floor.fresh.is_some())).chain());
}

/// Starts on the newest wish and takes in the car that is ready. One that
/// could not be made ready leaves the old one standing.
fn work(mut floor: ResMut<Floor>) {
    if !floor.busy() {
        return;
    }
    let floor = &mut *floor;
    if let Some((stem, job)) = &floor.job {
        let fresh = match job.lock().map(|job| job.try_recv()) {
            Ok(Err(mpsc::TryRecvError::Empty)) => return,
            Ok(Ok(fresh)) => fresh,
            _ => None,
        };
        let passed = floor.wanted.as_ref().is_some_and(|(wanted, _)| wanted != stem);
        if !passed && fresh.is_some() {
            floor.shown.clone_from(stem);
            floor.fresh = fresh;
        }
        floor.job = None;
    }
    if let Some((stem, wear)) = floor.wanted.take().filter(|(stem, _)| *stem != floor.shown) {
        let (send, job) = mpsc::channel();
        let (kit, name) = (floor.kit.clone(), stem.clone());
        let started = std::thread::Builder::new().name("garage-car".into()).spawn(move || {
            let start = std::time::Instant::now();
            let fresh = CarModel::new(&name).and_then(|model| kit.prepare(model, wear));
            match &fresh {
                Ok(_) => log_line!("garage_floor car={name} ready_ms={}", start.elapsed().as_millis()),
                Err(error) => warn!("The garage keeps its car, {name} is unavailable: {error}"),
            }
            let _ = send.send(fresh.ok().map(Box::new));
        });
        match started {
            Ok(_) => floor.job = Some((stem, Mutex::new(job))),
            Err(error) => warn!("garage car: {error}"),
        }
    }
}

fn arrive(world: &mut World) {
    let Some(fresh) = world.resource_mut::<Floor>().fresh.take() else { return };
    let start = std::time::Instant::now();
    let Fresh { wear, car, field, occlusion, masks, tint, coat, fit, contact, limits, .. } = *fresh;
    #[cfg(feature = "paint-specular")]
    world.insert_resource(fresh.specular);
    let old: Vec<Entity> = world.query_filtered::<Entity, With<car_reflections::StationaryVehicle>>().iter(world).collect();
    for &part in &old {
        world.despawn(part);
    }
    let used: HashSet<_> = world.query::<&MeshMaterial3d<StandardMaterial>>().iter(world).map(|m| m.0.id()).collect();
    car_reflection_overlay::forget(world, &used);
    if let Some(mut camera) = world.get_resource_mut::<GarageCamera>() {
        camera.limits = limits;
    }
    world.insert_resource(occlusion);
    world.insert_resource(masks);
    match tint {
        Some(tint) => world.insert_resource(tint),
        None => drop(world.remove_resource::<car_baked_shading::SunTint>()),
    }
    if let Some(contact) = contact.and_then(|contact| contact.volume(world, fit.anchor)) {
        mapped_ornament::garage::set_contact(world, contact);
    }
    if world.contains_resource::<shadow_layout::VehicleFit>() {
        world.insert_resource(fit);
    }
    if let Some(mut repaint) = world.get_resource_mut::<garage_repaint::Repaint>() {
        repaint.replace(coat, &wear);
    }
    // The scene's own car and field come back after the setup has run.
    let (scene, models) = (world.remove_resource::<Car>(), world.remove_resource::<Field>());
    world.insert_resource(car);
    world.insert_resource(field);
    world.insert_resource(Arriving);
    if let Err(error) = world.run_system_once(scene_setup::setup) {
        warn!("The garage's car could not be drawn: {error}");
    }
    let lamps = world.resource::<graphics::Settings>();
    if [lamps.lamp_reflectors, lamps.lamp_lenses].iter().any(|mode| *mode != lamp_materials::Mode::Off)
        && let Err(error) = world.run_system_once(lamp_materials::attach)
    {
        warn!("The garage car's lamps: {error}");
    }
    world.remove_resource::<Arriving>();
    if let Some(scene) = scene {
        world.insert_resource(scene);
    }
    if let Some(models) = models {
        world.insert_resource(models);
    }
    let parts = world.query_filtered::<Entity, With<car_reflections::StationaryVehicle>>().iter(world).count();
    log_line!("garage_floor event=arrived car={} old_parts={} parts={parts} ms={}", world.resource::<Floor>().shown, old.len(), start.elapsed().as_millis());
}
