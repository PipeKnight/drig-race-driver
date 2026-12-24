//! The drivers seen from outside the head-cam (docs/COCKPIT.md "Drivers
//! outside the head-cam"): the player's driver through the windows of the
//! exterior views and every opponent's driver. Each hangs under its car root
//! at `D_bip_position` (identity in every `<stem>_anim_dummies.pssg`), seated
//! by its car's "Neutral" clip (0x861C50, 0x862300). Each frame 0x85D310
//! gives every driver a level by its FOV-scaled distance, nearest first,
//! within the per-level caps of `characterlodsettings.xml`, and the level
//! picks the `_xN` meshes. Presentation only.
//!
//! The player's driver keeps the steering poses (animation level 2: no IK,
//! no lean, no reaches). The opponents' drivers hold their Neutral pose: the
//! animator's has_steering/gears/handbrake/pedals flags are cleared for them
//! [D, I: docs/COCKPIT.md], so their poses are baked into static meshes once.
//! They cast no shadow (0x84A810 draws them in the colour pass only).
//!
//! The original switches a driver's meshes within one frame; here an
//! opponent driver's level change fades like the car's (`ornament_lod::Fade`,
//! F708). The player's driver and a camera cut switch at once.
//!
//! The phone's static figures (`crate::mobile::static_drivers`, F943; on
//! under the mobile preset by the owner's decision of 2026-11-27) bake the
//! player's exterior driver too, in its s = 0 pose: no joint entities, no
//! skin, only its root follows the car. The head-cam figure (`crate::driver`)
//! stays skinned and animated.
//!
//! `GRID_EXTERIOR_DRIVERS=0` leaves them out (comparisons).
use crate::driver::Model;
use bevy::{
    camera::visibility::{NoFrustumCulling, VisibilityRange},
    light::NotShadowCaster,
    mesh::{
        VertexAttributeValues,
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    },
    prelude::*,
};
use grid_formats::{binxml, jpk};
use std::{collections::BTreeMap, error::Error, path::Path};

pub(crate) mod body;

/// The `lod_setting` names, in the parser's set order (0x848E50).
const SETS: [&str; 7] = ["default", "low", "medium", "high", "ultra", "replay", "FE"];
/// The finest level a level-of-detail request can take (0x85D310 caps the
/// desired level at 4: `_x6` is never drawn).
const COARSEST: usize = 4;
/// The headless slot the views with DisableDriverHead draw.
const HEADLESS: u32 = 1;

/// A car type's Neutral pose, shared by its cars.
type Neutral = std::sync::Arc<Vec<Mat4>>;
/// One car type's baked meshes: slot, mesh, shader.
type Baked = Vec<(u32, Handle<Mesh>, usize)>;

/// The caps of levels 0..4 of a character LOD set (cap 5 is never read).
pub type Caps = [i32; 5];

/// `raceload.jpk#characterlodsettings.xml`'s set `name`.
pub fn caps(root: &Path, name: &str) -> Result<Caps, Box<dyn Error>> {
    let bytes = grid_formats::game_fs::read(root.join("raceload.jpk"))?;
    let archive = jpk::inspect(&bytes)?;
    let entry = (archive.entries.iter())
        .find(|e| e.name == b"characterlodsettings.xml")
        .ok_or("raceload.jpk lacks characterlodsettings.xml")?;
    if entry.uncompressed_size as usize != entry.stored_data.len() {
        return Err("compressed characterlodsettings.xml unsupported".into());
    }
    let document = binxml::read(&bytes[entry.stored_data.clone()])?;
    let set = (document.elements.iter())
        .find(|e| e.name == "lod_setting" && e.attributes.iter().any(|&(k, v)| k == "name" && v == name))
        .ok_or(format!("characterlodsettings.xml lacks the set {name}"))?;
    let mut caps = [0; 5];
    for (i, cap) in caps.iter_mut().enumerate() {
        if let Some(&(_, v)) = set.attributes.iter().find(|&&(k, _)| k == format!("lod_cap_{i}")) {
            *cap = v.trim().parse()?;
        }
    }
    Ok(caps)
}

/// 0x85D310: each driver's level from its FOV-scaled distance in metres
/// (the focus car's counts as 0). Drivers are served nearest first (a
/// stable sort); each takes its desired level (one per 10 m, at most 4) or
/// the first coarser one with a cap left. `None`: no level left, hidden.
pub fn levels(metres: &[f32], caps: Caps) -> Vec<Option<usize>> {
    let mut order: Vec<usize> = (0..metres.len()).collect();
    order.sort_by(|&a, &b| metres[a].total_cmp(&metres[b]));
    let mut left = caps;
    let mut out = vec![None; metres.len()];
    for i in order {
        let desired = ((metres[i] * 0.1) as i32).clamp(0, 5) as usize;
        out[i] = (desired.min(COARSEST)..=COARSEST).find(|&l| left[l] >= 1);
        if let Some(l) = out[i] {
            left[l] -= 1;
        }
    }
    out
}

/// The mesh slot of a level (0x85D310, 0x84A930): the finest slot at or
/// below the level that has meshes, skipping the headless slot 1; else the
/// first coarser one.
pub fn slot(level: usize, slots: &[u32]) -> Option<u32> {
    let level = level as u32;
    let usable = |s: &u32| *s != HEADLESS && slots.contains(s);
    (0..=level.min(5)).rev().find(usable).or_else(|| (level..6).find(usable))
}

/// The loaded model and each car's placement, until the drivers spawn.
#[derive(Resource)]
pub struct Pending {
    model: Model,
    caps: Caps,
    /// The fixed viewer uses the installed Neutral pose on its focus car.
    viewer: Option<(Mat4, Vec<Mat4>)>,
    /// Opponent cars: index, model-frame placement (the car's model offset),
    /// Neutral pose; `None` when the car has no driver clips.
    opponents: Vec<(usize, Mat4, Option<Neutral>)>,
    /// Each car's suit colours (crate::suit), the player's first.
    suits: Vec<Option<crate::suit::Tints>>,
}

/// Reads the model, the caps and each opponent's Neutral pose. `stems` and
/// `offsets` list the opponents (cars 1..), the player excluded; `suits`
/// every car's suit, the player's first. `quality` is characterQuality, the
/// "vehicleDrivers" option (graphics_options.rs; shipped default 2,
/// "medium"): 0 draws no drivers (0x8F2A60), 1..4 pick the `lod_setting`
/// set low..ultra.
pub fn prepare(
    root: &Path,
    stems: &[&str],
    offsets: &[Mat4],
    suits: Vec<Option<crate::suit::Tints>>,
    quality: usize,
) -> Result<Option<Pending>, Box<dyn Error>> {
    if quality == 0 || crate::dev::var("GRID_EXTERIOR_DRIVERS").is_ok_and(|v| v == "0") {
        return Ok(None);
    }
    let set = SETS[quality.min(4)];
    let model = Model::read(root)?;
    let caps = caps(root, set)?;
    let mut poses: BTreeMap<&str, Option<Neutral>> = BTreeMap::new();
    let mut opponents = Vec::new();
    for (k, (&stem, &offset)) in stems.iter().zip(offsets).enumerate() {
        if !poses.contains_key(stem) {
            poses.insert(stem, model.neutral(root, stem)?.map(std::sync::Arc::new));
        }
        opponents.push((k + 1, offset, poses[stem].clone()));
    }
    println!(
        "exterior_drivers version=1 set={} caps={caps:?} opponents={} posed={}",
        set,
        opponents.len(),
        opponents.iter().filter(|o| o.2.is_some()).count()
    );
    Ok(Some(Pending { model, caps, viewer: None, opponents, suits }))
}

pub fn prepare_viewer(
    root: &Path,
    stem: &str,
    placement: Mat4,
    suit: Option<crate::suit::Tints>,
) -> Result<Option<Pending>, Box<dyn Error>> {
    let Some(mut pending) = prepare(root, &[], &[], vec![suit], crate::graphics_options::Knobs::default().driver_quality)? else {
        return Ok(None);
    };
    let Some(neutral) = pending.model.neutral(root, stem)? else {
        return Ok(None);
    };
    pending.viewer = Some((placement, neutral));
    Ok(Some(pending))
}

/// One driver: its car, its placement in the car's model frame, its root
/// entity and its meshes by slot.
struct Seat {
    car: usize,
    rest: Mat4,
    root: Entity,
    meshes: Vec<(u32, Entity)>,
}

/// A mesh of the player's exterior driver: part of the player's car, so kept
/// out of its reflection cube like the body (`car_reflections`).
#[derive(Component)]
pub struct PlayerDriver;

/// The spawned drivers: the player's (car 0, skinned) first when it has one.
#[derive(Resource)]
pub struct Drivers {
    caps: Caps,
    slots: Vec<u32>,
    seats: Vec<Seat>,
    /// The player's skin joints: entity and pose index.
    joints: Vec<(Entity, usize)>,
}

/// A driver at the origin of each of `cars` cars; its roots. The player's has
/// an empty mesh entity in the headless and the level-2 slot, as children.
#[cfg(test)]
pub(crate) fn seat_bare(world: &mut World, cars: usize) -> Vec<Entity> {
    let root = |world: &mut World| world.spawn((Transform::default(), Visibility::default())).id();
    let roots: Vec<Entity> = (0..cars).map(|_| root(world)).collect();
    let mut seats: Vec<Seat> = (roots.iter().enumerate())
        .map(|(car, &root)| Seat { car, rest: Mat4::IDENTITY, root, meshes: Vec::new() })
        .collect();
    seats[0].meshes = [HEADLESS, 2].map(|slot| (slot, world.spawn((Visibility::default(), ChildOf(roots[0]))).id())).into();
    world.insert_resource(Drivers { caps: [0, 0, 1, 5, 99], slots: vec![2, 3, 4], seats, joints: Vec::new() });
    roots
}

/// The assets [`spawn`] writes to, for a test app without a renderer.
#[cfg(test)]
pub(crate) fn init_assets(app: &mut App) {
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<Assets<Image>>()
        .init_resource::<Assets<SkinnedMeshInverseBindposes>>()
        .init_resource::<Assets<body::Material>>();
}

pub fn install(app: &mut App) {
    app.add_systems(
        Update,
        (spawn, present)
            .chain()
            .after(crate::drive_present)
            .after(crate::replay::control)
            .after(crate::replay::frame_camera),
    );
}

/// The pose of a skinned mesh baked into its vertices: each vertex by the
/// weighted skin matrices (the original skins on the GPU; static poses give
/// the same vertices).
fn bake(mesh: &Mesh, skin: &[Mat4]) -> Option<Mesh> {
    let (
        Some(VertexAttributeValues::Float32x3(positions)),
        Some(VertexAttributeValues::Float32x3(normals)),
        Some(VertexAttributeValues::Uint16x4(joints)),
        Some(VertexAttributeValues::Float32x4(weights)),
    ) = (
        mesh.attribute(Mesh::ATTRIBUTE_POSITION),
        mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX),
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT),
    )
    else {
        return None;
    };
    let mut out = mesh.clone();
    let mut p = Vec::with_capacity(positions.len());
    let mut n = Vec::with_capacity(normals.len());
    for (((position, normal), joint), weight) in positions.iter().zip(normals).zip(joints).zip(weights) {
        let mut m = Mat4::ZERO;
        for (&j, &w) in joint.iter().zip(weight) {
            m += *skin.get(usize::from(j))? * w;
        }
        p.push(m.transform_point3(Vec3::from_array(*position)).to_array());
        n.push(m.transform_vector3(Vec3::from_array(*normal)).normalize_or_zero().to_array());
    }
    out.insert_attribute(Mesh::ATTRIBUTE_POSITION, p);
    out.insert_attribute(Mesh::ATTRIBUTE_NORMAL, n);
    out.remove_attribute(Mesh::ATTRIBUTE_JOINT_INDEX);
    out.remove_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT);
    Some(out)
}

/// Spawns the drivers once the race and the cockpit exist.
#[allow(clippy::too_many_arguments)] // Explicit Bevy resource ownership.
fn spawn(
    mut commands: Commands,
    pending: Option<Res<Pending>>,
    driving: Option<Res<crate::Driving>>,
    cockpit: Option<Res<crate::cockpit::Cockpit>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut bindposes: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    scene: Option<Res<body::Scene>>,
    mut body_materials: ResMut<Assets<body::Material>>,
) {
    let Some(pending) = pending else {
        return;
    };
    commands.remove_resource::<Pending>();
    let model = &pending.model;
    // The car material path's rule for interior parts (as the head-cam's
    // driver): the diffuse map, roughness 0.7, opaque, back faces culled;
    // one material per shader and suit (0x861C50, 0x862300).
    let mut by_shader = BTreeMap::new();
    let mut body_images = BTreeMap::new();
    let mut material = |instance: &crate::driver::Instance, suit: Option<crate::suit::Tints>| {
        by_shader
            .entry((instance.shader.clone(), suit))
            .or_insert_with(|| {
                if let (Some(_), Some(maps)) = (scene.as_ref().filter(|scene| scene.exterior), &instance.body_textures)
                    && let Some(material) = body::prepare(
                        &model.textures, maps, suit, &mut images, &mut body_images, &mut body_materials,
                    )
                {
                    println!("exterior_driver_body material=authored shader={}", instance.shader);
                    return body::Draw::Authored(material);
                }
                let tinted = suit.and_then(|t| model.tinted(instance, &t));
                let texture = (tinted.as_ref())
                    .or_else(|| instance.texture.as_ref().and_then(|t| model.textures.get(t)))
                    .and_then(|dds| crate::ground_effect_assets::image(dds, true).ok())
                    .map(|image| images.add(image));
                body::Draw::Stock(materials.add(StandardMaterial {
                    base_color_texture: texture,
                    perceptual_roughness: 0.7,
                    ..default()
                }))
            })
            .clone()
    };
    let suit = |car: usize| pending.suits.get(car).copied().flatten();
    let mut slots: Vec<u32> = model.instances.iter().map(|i| i.slot).collect();
    slots.sort_unstable();
    slots.dedup();
    if let Some((placement, neutral)) = &pending.viewer {
        let Some(chosen) = levels(&[0.], pending.caps)[0].and_then(|level| slot(level, &slots)) else {
            return;
        };
        let skin: Vec<_> = model.skin().iter().zip(model.inverse_bind())
            .map(|(&joint, inverse)| neutral[joint] * *inverse)
            .collect();
        let root = commands.spawn((
            Name::new("driver/exterior"),
            Transform::from_matrix(*placement),
            Visibility::Visible,
        )).id();
        let mut count = 0;
        for instance in model.instances.iter().filter(|instance| instance.slot == chosen) {
            let Some(mesh) = bake(&instance.mesh, &skin) else { continue };
            let mut entity = commands.spawn((
                Name::new(format!("driver/exterior/{}", instance.id)),
                Mesh3d(meshes.add(mesh)),
                Transform::default(),
                ChildOf(root),
                PlayerDriver,
            ));
            material(instance, suit(0)).insert(&mut entity);
            count += 1;
        }
        if count != 0 {
            println!("exterior_drivers event=viewer level={chosen} meshes={count}");
        }
        return;
    }
    let Some(driving) = driving else { return };
    let mut seats = Vec::new();
    let mut joints = Vec::new();
    // The player's driver: the cockpit's skeleton, skinned, posed each frame.
    if let Some(driver) = cockpit.as_ref().and_then(|c| c.driver.as_ref()) {
        let pose = Mat4::from_cols_array(&driving.runtime.pose());
        let root = commands.spawn((Name::new("driver/exterior"), Transform::from_matrix(pose * driver.root()), Visibility::Hidden)).id();
        let world = driver.exterior_pose(0.);
        let mut parts = Vec::new();
        if crate::mobile::static_drivers() {
            // The phone's static figure (F943): the s = 0 pose baked like an
            // opponent's, no joint entities.
            let skin: Vec<Mat4> = (driver.skin().iter().zip(driver.inverse_bind())).map(|(&j, inverse)| world[j] * *inverse).collect();
            for instance in model.instances.iter().filter(|i| i.slot <= COARSEST as u32) {
                let Some(mesh) = bake(&instance.mesh, &skin) else { continue };
                let mut entity = commands.spawn((
                    Name::new(format!("driver/exterior/{}", instance.id)),
                    Mesh3d(meshes.add(mesh)),
                    Transform::default(),
                    Visibility::Hidden,
                    ChildOf(root),
                    PlayerDriver,
                ));
                material(instance, suit(0)).insert(&mut entity);
                parts.push((instance.slot, entity.id()));
            }
        } else {
            let skin: Vec<Entity> = (driver.skin().iter())
                .map(|&j| {
                    let e = commands.spawn((Transform::from_matrix(world[j]), ChildOf(root))).id();
                    joints.push((e, j));
                    e
                })
                .collect();
            let inverse = bindposes.add(SkinnedMeshInverseBindposes::from(driver.inverse_bind().to_vec()));
            for instance in model.instances.iter().filter(|i| i.slot <= COARSEST as u32) {
                let mut entity = commands.spawn((
                    Name::new(format!("driver/exterior/{}", instance.id)),
                    Mesh3d(meshes.add(instance.mesh.clone())),
                    SkinnedMesh { inverse_bindposes: inverse.clone(), joints: skin.clone() },
                    // The bind-pose bounds do not follow the seated pose.
                    NoFrustumCulling,
                    Transform::default(),
                    Visibility::Hidden,
                    ChildOf(root),
                    PlayerDriver,
                ));
                material(instance, suit(0)).insert(&mut entity);
                parts.push((instance.slot, entity.id()));
            }
        }
        seats.push(Seat { car: 0, rest: driver.root(), root, meshes: parts });
    }
    // The opponents' drivers: Neutral baked once per car model.
    let skin_of = |world: &[Mat4]| -> Vec<Mat4> {
        (model.skin().iter().zip(model.inverse_bind())).map(|(&j, inverse)| world[j] * *inverse).collect()
    };
    let mut baked: BTreeMap<*const Vec<Mat4>, Baked> = BTreeMap::new();
    let cars = driving.opponents.as_ref().map(|o| &o.multi.cars);
    for (car, rest, neutral) in &pending.opponents {
        let Some(neutral) = neutral else { continue };
        let Some(runtime) = cars.and_then(|c| c.get(*car)) else { continue };
        let set = baked.entry(std::sync::Arc::as_ptr(neutral)).or_insert_with(|| {
            let skin = skin_of(neutral);
            (model.instances.iter().enumerate())
                .filter(|(_, i)| i.slot <= COARSEST as u32)
                .filter_map(|(n, i)| Some((i.slot, meshes.add(bake(&i.mesh, &skin)?), n)))
                .collect()
        });
        let pose = Mat4::from_cols_array(&runtime.pose());
        let root = commands.spawn((Name::new(format!("driver/car{car}")), Transform::from_matrix(pose * *rest), Visibility::Visible)).id();
        let parts = (set.iter())
            .map(|(slot, mesh, n)| {
                let mut entity = commands.spawn((
                    Mesh3d(mesh.clone()),
                    NotShadowCaster,
                    Transform::default(),
                    Visibility::Hidden,
                    ChildOf(root),
                ));
                material(&model.instances[*n], suit(*car)).insert(&mut entity);
                (*slot, entity.id())
            })
            .collect();
        seats.push(Seat { car: *car, rest: *rest, root, meshes: parts });
    }
    // Every level fades in and out.
    for &(_, entity) in seats.iter().flat_map(|s| &s.meshes) {
        commands.entity(entity).insert(crate::pipeline_warmup::Fades);
    }
    println!(
        "exterior_drivers event=spawn seats={} player={} slots={slots:?}",
        seats.len(),
        seats.first().is_some_and(|s| s.car == 0)
    );
    commands.insert_resource(Drivers { caps: pending.caps, slots, seats, joints });
}

/// Places every driver on its car as drawn (a replay's cars stand at the
/// replayed time), picks the levels and poses the player's.
#[allow(clippy::too_many_arguments)] // Explicit Bevy resource ownership.
fn present(
    driving: Option<Res<crate::Driving>>,
    drivers: Option<Res<Drivers>>,
    cockpit: Option<Res<crate::cockpit::Cockpit>>,
    wheel: Option<Res<crate::cockpit::Wheel>>,
    (cameras, replay): (Option<Res<crate::camera::Cameras>>, Option<Res<crate::replay::Replay>>),
    camera: Query<(&Transform, &Projection), With<crate::ViewerCamera>>,
    mut transforms: Query<&mut Transform, Without<crate::ViewerCamera>>,
    mut visibility: Query<&mut Visibility>,
    (mut commands, ranged, time): (Commands, Query<Has<VisibilityRange>>, Option<Res<Time>>),
    (mut fades, mut last_eye): (Local<Vec<crate::ornament_lod::Fade>>, Local<Option<Vec3>>),
) {
    let (Some(driving), Some(drivers)) = (driving, drivers) else {
        return;
    };
    let pose = |car: usize| crate::replay::drawn_pose(replay.as_deref(), &driving, car);
    let Ok((eye, Projection::Perspective(lens))) = camera.single() else {
        return;
    };
    // The focus car (the player) is served first, at distance 0.
    let mut metres = Vec::with_capacity(drivers.seats.len());
    for seat in &drivers.seats {
        let world = pose(seat.car).unwrap_or(Mat4::IDENTITY) * seat.rest;
        if let Ok(mut t) = transforms.get_mut(seat.root) {
            *t = Transform::from_matrix(world);
        }
        metres.push(match seat.car {
            0 => 0.,
            _ => crate::car_lod::scaled(world.w_axis.truncate().distance(eye.translation), lens.fov),
        });
    }
    let levels = levels(&metres, drivers.caps);
    // A replay has its own cameras: it shows the player's driver whole
    // whatever view the race is driven in.
    let own = crate::camera::own_car(cameras.as_deref(), replay.as_deref(), cockpit.is_some());
    let shown_car = replay.as_ref().and_then(|r| r.session.as_ref()?.shown.as_ref()?.cars.first());
    let headless = replay.as_ref().is_none_or(|r| r.session.is_none())
        && cameras.as_ref().is_some_and(|c| c.driver_head_hidden());
    let cut = !crate::ornament_lod::fade_enabled()
        || last_eye.is_none_or(|last| last.distance(eye.translation) > crate::ornament_lod::CUT_METRES);
    *last_eye = Some(eye.translation);
    let step = time.map_or(0., |t| t.delta_secs()) / crate::ornament_lod::FADE_SECONDS;
    fades.resize(drivers.seats.len(), crate::ornament_lod::Fade::NONE);
    for ((seat, level), fade) in drivers.seats.iter().zip(levels).zip(fades.iter_mut()) {
        let shown = seat.car != 0 || own == crate::camera::OwnCar::Whole;
        let chosen = match level {
            Some(_) if seat.car == 0 && headless => Some(HEADLESS),
            Some(l) => slot(l, &drivers.slots),
            None => None,
        };
        let target = chosen.filter(|_| shown).map_or(crate::ornament_lod::NONE, |s| s as u8);
        fade.advance(target, step, cut || seat.car == 0);
        let drawn: Vec<_> = seat.meshes.iter().map(|&(s, _)| fade.draw(s as u8)).collect();
        if let Ok(mut v) = visibility.get_mut(seat.root) {
            v.set_if_neq(if drawn.iter().any(Option::is_some) { Visibility::Inherited } else { Visibility::Hidden });
        }
        for (&(_, e), drawn) in seat.meshes.iter().zip(drawn) {
            if let Ok(mut v) = visibility.get_mut(e) {
                v.set_if_neq(if drawn.is_some() { Visibility::Inherited } else { Visibility::Hidden });
            }
            match drawn {
                Some((appearing, step)) if appearing || step > 0 => {
                    commands.entity(e).try_insert(crate::ornament_lod::fade_range(appearing, step));
                }
                _ if ranged.get(e).unwrap_or(false) => {
                    commands.entity(e).try_remove::<VisibilityRange>();
                }
                _ => {}
            }
        }
    }
    // The player's steering poses, while its driver shows.
    let Some(driver) = cockpit.as_ref().and_then(|c| c.driver.as_ref()) else {
        return;
    };
    if own != crate::camera::OwnCar::Whole || drivers.joints.is_empty() {
        return;
    }
    let s = match shown_car {
        Some(car) => crate::cockpit::steering_with(&driving.runtime.state.car.owner.vehicle, |wheel| car.wheels[wheel].steering),
        None => wheel.map_or(0., |w| w.s),
    };
    let world = driver.exterior_pose(s);
    for &(e, j) in &drivers.joints {
        if let Ok(mut t) = transforms.get_mut(e) {
            *t = Transform::from_matrix(world[j]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Medium caps (0, 0, 1, 5, 99): the focus car takes the one level-2
    /// slot, the five nearest opponents level 3, the rest level 4.
    #[test]
    fn drivers_are_served_nearest_first_within_the_caps() {
        let caps = [0, 0, 1, 5, 99];
        let mut metres = vec![0., 12., 25., 8., 33., 14., 19., 90.];
        let levels = levels(&metres, caps);
        assert_eq!(levels[0], Some(2));
        assert_eq!(levels[7], Some(4));
        assert_eq!(levels.iter().filter(|l| **l == Some(3)).count(), 5);
        // Ultra (1, 0, 2, 8, 99): the focus car level 0, the next two 2.
        metres.truncate(4);
        assert_eq!(super::levels(&metres, [1, 0, 2, 8, 99]), vec![Some(0), Some(2), Some(3), Some(2)]);
        // A far opponent goes straight to level 4 although level 3 has room.
        assert_eq!(super::levels(&[0., 90.], caps), vec![Some(2), Some(4)]);
        // The front-end set hides everyone.
        assert_eq!(super::levels(&[0., 5.], [0; 5]), vec![None, None]);
    }

    #[test]
    fn levels_draw_the_finest_slot_but_never_the_headless_one() {
        let slots = [0, 1, 2, 3, 4, 5];
        assert_eq!([0, 1, 2, 3, 4].map(|l| slot(l, &slots)), [Some(0), Some(0), Some(2), Some(3), Some(4)]);
        assert_eq!(slot(1, &[1, 3]), Some(3));
    }

    /// The shipped medium set (GRID_GAME_ROOT).
    #[test]
    #[ignore = "needs GRID_GAME_ROOT"]
    fn shipped_character_lod_caps() {
        let root = std::path::PathBuf::from(std::env::var("GRID_GAME_ROOT").expect("GRID_GAME_ROOT"));
        assert_eq!(caps(&root, "medium").unwrap(), [0, 0, 1, 5, 99]);
        assert_eq!(caps(&root, "ultra").unwrap(), [1, 0, 2, 8, 99]);
    }
}
