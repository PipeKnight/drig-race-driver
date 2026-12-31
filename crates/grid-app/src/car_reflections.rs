//! The cars' dynamic environment cube, after the original's `dynamic_env_map`
//! (docs/CAR_REFLECTIONS.md): one cube a frame, every face redrawn, centred
//! 0.5 m above the focused car's origin (0x5FBC10), far plane 1000 m (the far
//! map, 0x602400). Six cameras draw [`LAYER`], which holds every mesh of the
//! default layer except the focused car's and a copy of the sun without
//! shadow maps: Bevy gives a view the shadow cascades of every sun on its
//! layers, so the probe takes none of the main sun's. After the frame the
//! faces are copied into one cube texture.
//!
//! Levels as a setting ([`Level`]): the original's 256 per face, 512 and 1024.
//! `--car-reflections` or `GRID_CAR_REFLECTIONS` names a level; without one a
//! track race takes [`Level::automatic`] (owner, 7 December 2026): the
//! original's six faces of 256 ([`Level::Original`], what the shipped
//! hardware_settings_config.xml asks for) on a discrete GPU, a static
//! sky capture ([`Level::Static`], drawn once at load) on any other adapter, on Android and on macOS.
//!
//! The downward face holds no objects, only the clear colour (0x5BCC40 gives
//! face 3 no visibility list). AUTHORED: the focused car is the player's; the
//! probe draws the main camera's choice of track and car levels; point and spot
//! lights stay out of the probe.
use bevy::{
    camera::{
        Exposure, Hdr, RenderTarget, primitives::Aabb, visibility::RenderLayers,
    },
    core_pipeline::tonemapping::Tonemapping,
    light::EnvironmentMapLight,
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        gpu_readback::{Readback, ReadbackComplete},
        render_asset::RenderAssets,
        render_resource::*,
        renderer::{RenderDevice, RenderQueue},
        texture::GpuImage,
    },
};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

/// The reflection cameras' layer.
pub const LAYER: usize = 27;
/// The face that looks down (−Y).
const DOWN: usize = 3;
/// Whether the main views draw a mesh like one on the default layer: no
/// layers, the default layer, or the default layer and [`LAYER`]. Systems that
/// read a mesh's layers (batching, ornament levels) treat these alike.
pub fn default_layers(layers: Option<&RenderLayers>) -> bool {
    layers.is_none_or(|l| l.clone().without(LAYER) == RenderLayers::layer(0))
}

/// Height of the cube's centre above the focused car's origin (0x5FBC10).
const CENTRE_HEIGHT: f32 = 0.5;
/// Far plane of the far map (0x602400: 0.1, 1000, cull 600).
const NEAR: f32 = 0.1;
const FAR: f32 = 1000.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    /// No environment reflection (diagnostic).
    Off,
    /// A sky-only static map, 128 per face, drawn once at load for the
    /// original's low setting (`reflections faces="0"`).
    #[default]
    Static,
    /// 256 per face, the original's medium/high.
    Original,
    /// 512, the original's ultra.
    High,
    /// 1024.
    Ultra,
}

impl Level {
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "off" => Self::Off,
            "static" | "low" | "128" => Self::Static,
            "original" | "256" => Self::Original,
            "high" | "512" => Self::High,
            "ultra" | "1024" => Self::Ultra,
            _ => return None,
        })
    }

    /// `GRID_CAR_REFLECTIONS`, when set and valid.
    pub fn from_env() -> Option<Self> {
        Self::parse(&crate::dev::var("GRID_CAR_REFLECTIONS").ok()?)
    }

    pub fn size(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Static => crate::water_probe::SIZE,
            Self::Original => 256,
            Self::High => 512,
            Self::Ultra => 1024,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Static => "static",
            Self::Original => "original",
            Self::High => "high",
            Self::Ultra => "ultra",
        }
    }
}

impl Level {
    /// The level a track race takes when none is named: [`default_for`] the
    /// adapter the renderer will pick ([`expected_adapter`]). Decided once per
    /// process and logged with its reason; [`report_adapter`] logs the
    /// renderer's actual adapter at startup.
    pub fn automatic() -> Self {
        AUTOMATIC
            .get_or_init(|| {
                let (adapter, source) = expected_adapter();
                let level = default_for(adapter);
                println!(
                    "car_reflections default={} adapter_type={} source={source}",
                    level.name(),
                    adapter.map_or("unknown".into(), |t| format!("{t:?}"))
                );
                (level, adapter)
            })
            .0
    }
}

/// [`Level::automatic`]'s choice and the adapter type it assumed.
static AUTOMATIC: std::sync::OnceLock<(Level, Option<wgpu::DeviceType>)> = std::sync::OnceLock::new();

/// The default level for a render adapter of this type (owner, 7 December
/// 2026): the original's dynamic cube on a discrete GPU, the static map on an
/// integrated, virtual, software or unknown one.
pub fn default_for(adapter: Option<wgpu::DeviceType>) -> Level {
    match adapter {
        Some(wgpu::DeviceType::DiscreteGpu) => Level::Original,
        _ => Level::Static,
    }
}

/// Restricting the backend to Vulkan still lets the shared Vulkan probe
/// predict adapter selection. A named or fallback adapter bypasses its ranking.
fn can_use_vulkan_probe(backends: Option<wgpu::Backends>, adapter_override: bool) -> bool {
    !adapter_override && backends.is_none_or(|set| set == wgpu::Backends::VULKAN)
}

/// The device type of the adapter the renderer will pick, when it is certain
/// before the app is built (the race app installs its level while it is
/// built, before the render device exists in its world), and where that came
/// from. Android and macOS keep the static map until measured otherwise.
fn expected_adapter() -> (Option<wgpu::DeviceType>, &'static str) {
    if cfg!(any(target_os = "android", target_os = "macos", target_os = "ios")) {
        return (None, "platform");
    }
    // The phone's look on a desktop takes the phone's level: the scenery's
    // reflective materials bind only with the static map.
    if crate::mobile::enabled() {
        return (None, "mobile-preset");
    }
    // Bevy and wgpu read these in every build, so the player build does too.
    let adapter_override = std::env::var_os("WGPU_ADAPTER_NAME").is_some()
        || std::env::var_os("WGPU_FORCE_FALLBACK_ADAPTER").is_some();
    if !can_use_vulkan_probe(wgpu::Backends::from_env(), adapter_override) {
        return (None, "wgpu-environment");
    }
    let power = wgpu::PowerPreference::from_env().unwrap_or(wgpu::PowerPreference::HighPerformance);
    match crate::texture_upload::certain_vulkan_choice(crate::texture_upload::vulkan_adapter_types(), power) {
        Some(adapter) => (Some(adapter), "vulkan-probe"),
        None => (None, "vulkan-probe-uncertain"),
    }
}

/// Logs the renderer's actual adapter once the render device exists, and
/// whether [`Level::automatic`]'s choice fits it (a player report then shows
/// both). Added for races that take the automatic level.
pub fn report_adapter(info: Option<Res<bevy::render::renderer::RenderAdapterInfo>>) {
    let (Some(info), Some(&(level, assumed))) = (info, AUTOMATIC.get()) else {
        return;
    };
    let fits = default_for(Some(info.device_type)) == level;
    println!(
        "car_reflections adapter=\"{}\" type={:?} backend={:?} default={} assumed={} fits={fits}",
        info.name,
        info.device_type,
        info.backend,
        level.name(),
        assumed.map_or("unknown".into(), |t| format!("{t:?}"))
    );
    if !fits {
        eprintln!(
            "car_reflections: the default {} does not fit this {:?} adapter; --car-reflections names a level",
            level.name(),
            info.device_type
        );
    }
}

/// One face camera; the face index in Bevy's cube order (+X, −X, +Y, −Y,
/// +Z, −Z).
#[derive(Component, Clone, Copy)]
pub struct FaceCamera(pub usize);

/// The sun's copy that lights the probe, without shadow maps.
#[derive(Component)]
struct ProbeSun;

/// The cube and its faces' render targets.
#[derive(Resource, Clone, ExtractResource)]
pub struct Cube {
    pub image: Handle<Image>,
    pub size: u32,
    faces: Vec<Handle<Image>>,
    /// No face is drawn in this frame, so there is nothing to copy.
    resting: bool,
    /// Copies submitted; the cube holds the scene from the second one on.
    pub copies: Arc<AtomicU64>,
}

/// Which meshes the probe draws: the original's reflection object selection
/// (docs/TRACK_LOD.md 3.3) with the cube's centre as the eye, re-chosen when
/// the centre has moved [`RESELECT`] metres.
/// Reference-scene player mesh excluded from its own reflection.
#[derive(Component)]
pub(crate) struct StationaryVehicle;

#[derive(Resource)]
struct Selection {
    /// Smallest bounding radius over distance drawn (`refmap_obj_size`).
    min_size: f32,
    /// Farthest object drawn (`refmap_dist`, at most the far plane).
    far: f32,
    centre: Option<Vec3>,
    chosen_at: Option<Vec3>,
}
const RESELECT: f32 = 2.;

/// Faces redrawn per frame, in turn (`GRID_CAR_REFLECTIONS_FACES`, 1–6). The
/// original redraws all six every frame (0x5BCA80); fewer is an option to
/// weigh against the cost, not the default.
#[derive(Resource)]
struct Rotation {
    per_frame: usize,
    frame: usize,
    /// Nothing the cube shows moves: draw it rarely once it has settled.
    still: bool,
    /// Face choice by motion (`GRID_REFL_ORDER=motion`) and cut detection.
    scheduler: slice::Scheduler,
}
/// `route_overrides.xml` defaults when the route sets none (0x64C070), and
/// the clamp of `refmap_dist` (0x62E680).
const REFMAP_OBJ_SIZE: f32 = 0.2;
const REFMAP_DIST: f32 = 2500.;
const REFMAP_DIST_MAX: f32 = 500.;
/// `main_obj_size`, the main view's smallest object (0x64C070): ultra draws
/// what the main view would.
const MAIN_OBJ_SIZE: f32 = 0.004;

pub(crate) mod packed_far;
pub(crate) mod slice;

/// The route's `refmap_obj_size` and `refmap_dist` (`route_overrides.xml`
/// `default`), else the engine defaults.
fn route_refmap(root: &std::path::Path, route: &grid_tools::route::Route) -> (f32, f32) {
    let mut size = REFMAP_OBJ_SIZE;
    let mut dist = REFMAP_DIST;
    if let Ok(bytes) = grid_formats::game_fs::read(root.join(route.file("route_overrides.xml")))
        && let Ok(document) = grid_formats::binxml::read(&bytes)
        && let Some(values) = document.elements.iter().find(|e| e.name == "default")
    {
        let field = |key: &str| {
            values
                .attributes
                .iter()
                .find(|(k, _)| *k == key)
                .and_then(|(_, v)| v.trim().parse::<f32>().ok())
                .filter(|v| *v > 0.)
        };
        size = field("refmap_obj_size").unwrap_or(size);
        dist = field("refmap_dist").unwrap_or(dist);
    }
    (size, dist.min(REFMAP_DIST_MAX))
}

/// The track's static environment map centre: the world origin of the
/// scene node `static_env_map` (0x985550 looks it up in the track's scenes
/// and makes a 128-texel probe there with 0x9853C0; with no node the probe
/// stands at the world origin). Every shipped track saves it, in land.pssg
/// or tracksplit.pssg. With the dynamic map off (the original's `faces` 0),
/// `_TEnvironmentMap` binds this cube (0x602FE0).
pub fn static_origin(root: &std::path::Path, route: &grid_tools::route::Route) -> Option<Vec3> {
    ["land.pssg", "tracksplit.pssg"].into_iter().find_map(|file| {
        let bytes = crate::read(&root.join(route.track_file(file))).ok()?;
        // Most of tracksplit.pssg is geometry; skip the parse without the name.
        bytes.windows(14).any(|w| w == b"static_env_map").then_some(())?;
        static_node(&grid_formats::pssg::read_tree(&bytes).ok()?)
    })
}

/// The translation of a tree's scene node named `static_env_map`.
fn static_node(tree: &grid_formats::pssg::Tree<'_>) -> Option<Vec3> {
    let node = (0..tree.nodes.len()).find(|&i| {
        matches!(tree.name(i), b"NODE" | b"RENDERNODE" | b"ROOTNODE")
            && tree.string(i, b"id").is_ok_and(|v| v == b"static_env_map")
    })?;
    let m = grid_formats::scene::node_matrix(tree, node).ok()?;
    Some(Vec3::new(m[12], m[13], m[14]))
}

#[derive(Resource)]
struct Dump {
    after: u64,
    done: bool,
}

pub fn install(
    app: &mut App,
    level: Level,
    root: &std::path::Path,
    route: &grid_tools::route::Route,
    reference_vehicle: Option<Mat4>,
    forward_track: bool,
    garage: bool,
) {
    match level {
        Level::Off => return,
        Level::Static => {
            install_scenery(app, root, route);
            return install_static(app);
        }
        _ => {}
    }
    let reference_centre = reference_vehicle.map(|pose| pose.transform_point3(Vec3::Y * CENTRE_HEIGHT));
    if let Some(centre) = reference_centre {
        println!("car_reflections static_reference_centre={:?}", centre.to_array());
    }
    let size = level.size();
    let per_frame = crate::dev::var("GRID_CAR_REFLECTIONS_FACES")
        .ok()
        .and_then(|v| v.parse().ok())
        // [authored] Nothing the cube shows moves in a garage: a face a frame,
        // in turn, gives the same picture for a sixth of the views.
        .unwrap_or(if garage { 1 } else { 6usize })
        .clamp(1, 6);
    let (refmap_size, refmap_dist) = route_refmap(root, route);
    // The packed cube draws the race tracks' source families only; in a garage
    // it would show the sky through the walls and the roof.
    let ordinary_packed = forward_track && !garage && level == Level::Original;
    let route_mode = ordinary_packed
        .then(|| grid_tools::time_of_day::Mode::for_route(root, route).ok())
        .flatten();
    let timeline = route_mode == Some(grid_tools::time_of_day::Mode::Timeline);
    let current_frame = match route_mode {
        Some(grid_tools::time_of_day::Mode::None) => {
            crate::dev::var("GRID_VEHICLE_PACKED_CURRENT_FRAME").as_deref() == Ok("1")
        }
        Some(grid_tools::time_of_day::Mode::Timeline) => {
            crate::dev::var("GRID_VEHICLE_PACKED_TIMELINE").as_deref() != Ok("writers")
        }
        _ => false,
    };
    let levers = slice::Levers::from_env();
    levers.log();
    app.insert_resource(levers);
    packed_far::install(
        app, size, per_frame, ordinary_packed, &root.join(route.file("track.vis")),
        refmap_size, refmap_dist, current_frame, timeline, levers,
    );
    let (min_size, far) = match level {
        Level::Original => (refmap_size, refmap_dist),
        Level::High => (refmap_size / 4., refmap_dist),
        _ => (MAIN_OBJ_SIZE, FAR),
    };
    let mut images = app.world_mut().resource_mut::<Assets<Image>>();
    let mut cube = Image::new_fill(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 6,
        },
        TextureDimension::D2,
        &[0; 8],
        TextureFormat::Rgba16Float,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    );
    cube.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::COPY_SRC;
    cube.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    let image = images.add(cube);
    let faces = (0..6)
        .map(|_| {
            let mut face = Image::new_target_texture(size, size, TextureFormat::Rgba16Float, None);
            face.texture_descriptor.usage |= TextureUsages::COPY_SRC;
            images.add(face)
        })
        .collect();
    app.insert_resource(crate::car_reflection_overlay::Environment::working(image.clone()))
    .insert_resource(Cube {
        image,
        size,
        faces,
        resting: false,
        copies: Arc::default(),
    })
    .insert_resource(Selection {
        min_size,
        far,
        centre: reference_centre,
        chosen_at: None,
    })
    .insert_resource(Rotation {
        per_frame,
        frame: 0,
        still: garage && crate::dev::var("GRID_CAR_REFLECTIONS_STILL").as_deref() != Ok("0"),
        // The downward face holds the clear colour alone.
        scheduler: slice::Scheduler::new(0.1),
    })
    .add_plugins(ExtractResourcePlugin::<Cube>::default())
    .add_systems(Update, spawn)
    .add_systems(
        PostUpdate,
        (
            assign_layers
                .after(bevy::transform::TransformSystems::Propagate)
                .after(bevy::camera::visibility::VisibilitySystems::CalculateBounds)
                .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
            drop_cascades
                .after(bevy::light::SimulationLightSystems::UpdateDirectionalLightCascades)
                .before(bevy::light::SimulationLightSystems::UpdateLightFrusta),
            follow
                .after(crate::replay::present)
                .before(bevy::transform::TransformSystems::Propagate),
        ),
    );
    if let Some(after) = crate::dev::var("GRID_CAR_REFLECTIONS_DUMP")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        app.insert_resource(Dump { after, done: false })
            .add_systems(Last, dump);
    }
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(Render, copy_faces.in_set(RenderSystems::Cleanup));
    }
    println!(
        "car_reflections level={} size={size} faces=6 per_frame={per_frame} far={far} min_object_size={min_size} layer={LAYER} centre=focused-car+{CENTRE_HEIGHT}",
        level.name()
    );
}

/// AUTHORED: a baked track landmark would follow the car around the entire
/// lap. Capture the scene dome at its origin, leaving the full map for
/// scenery materials. The car shader still evaluates the sun separately.
fn install_static(app: &mut App) {
    let cube = crate::water_probe::install_static_sky(app);
    app.insert_resource(crate::car_reflection_overlay::Environment::working(cube));
    println!("car_reflections level=static size={} sky_only=true", crate::water_probe::SIZE);
}

#[derive(Resource)]
pub(crate) struct SceneryEnvironment(pub Handle<Image>);

pub(crate) fn install_scenery(
    app: &mut App,
    root: &std::path::Path,
    route: &grid_tools::route::Route,
) {
    if !app.world().contains_resource::<SceneryEnvironment>() {
        let origin = static_origin(root, route).unwrap_or(Vec3::ZERO);
        scenery_cube(app, origin);
    }
}

fn scenery_cube(app: &mut App, origin: Vec3) -> Handle<Image> {
    let cube = crate::water_probe::install_scenery(app, origin);
    app.insert_resource(SceneryEnvironment(cube.clone()));
    println!("scenery_environment static_origin={:?}", origin.to_array());
    cube
}

/// Bevy's cube face directions (the environment map's sampling convention),
/// as scene_probe::direction.
pub(crate) fn direction(face: usize, u: f32, v: f32) -> Vec3 {
    let (u, v) = (2. * u - 1., 2. * v - 1.);
    match face {
        0 => Vec3::new(1., -v, u),
        1 => Vec3::new(-1., -v, -u),
        2 => Vec3::new(u, 1., -v),
        3 => Vec3::new(u, -1., v),
        4 => Vec3::new(u, -v, -1.),
        5 => Vec3::new(-u, -v, 1.),
        _ => unreachable!(),
    }
    .normalize()
}

pub(crate) fn face_transform(face: usize, centre: Vec3) -> Transform {
    let forward = direction(face, 0.5, 0.5);
    let right = (direction(face, 0.75, 0.5) - direction(face, 0.25, 0.5)).normalize();
    let up = (direction(face, 0.5, 0.25) - direction(face, 0.5, 0.75)).normalize();
    Transform {
        translation: centre,
        rotation: Quat::from_mat3(&Mat3::from_cols(right, up, -forward)),
        ..default()
    }
}

/// What a face sees: the sky, and the scene unless the face looks down.
fn face_layers(face: usize, floor: bool) -> RenderLayers {
    let sky = RenderLayers::layer(crate::sky::VEHICLE_SKY_LAYER);
    if face == DOWN && !floor { sky } else { sky.with(LAYER) }
}

/// The face cameras and the probe's sun, once the viewer camera exists.
#[expect(clippy::too_many_arguments)] // Separate scene inputs and reflection render stores.
fn spawn(
    mut commands: Commands,
    cube: Res<Cube>,
    packed: Option<Res<packed_far::Producer>>,
    sky: Option<Res<crate::sky::VehicleProbeSky>>,
    geometry: Option<Res<packed_far::geometry::OrdinaryReady>>,
    cameras: Query<(), With<FaceCamera>>,
    viewer: Query<Option<&Exposure>, With<crate::ViewerCamera>>,
    mut done: Local<bool>,
) {
    if *done || !cameras.is_empty() {
        return;
    }
    let Ok(exposure) = viewer.single() else {
        return;
    };
    // `GRID_REFLECTION_FLOOR=1`: the ground in the downward face, as before.
    let floor = crate::dev::var("GRID_REFLECTION_FLOOR").as_deref() == Ok("1");
    let clear = if floor { Color::BLACK } else {
        let [r, g, b, _] = packed_far::CLEAR_RGBA;
        Color::srgb_u8(r, g, b)
    };
    for (face, target) in cube.faces.iter().enumerate() {
        commands.spawn((
            FaceCamera(face),
            Name::new(format!("car reflection face {face}")),
            Camera3d::default(),
            Camera {
                order: -20 + face as isize,
                clear_color: ClearColorConfig::Custom(clear),
                ..default()
            },
            RenderTarget::Image(target.clone().into()),
            Projection::Perspective(PerspectiveProjection {
                fov: std::f32::consts::FRAC_PI_2,
                aspect_ratio: 1.,
                near: NEAR,
                far: FAR,
                ..default()
            }),
            face_transform(face, Vec3::ZERO),
            Hdr,
            exposure.cloned().unwrap_or_default(),
            Tonemapping::None,
            Msaa::Off,
            face_layers(face, floor),
            // No point or spot lights reach the probe: one cluster (None fails GPU clustering).
            bevy::light::cluster::ClusterConfig::Single,
        ));
    }
    if let Some(packed) = packed {
        packed_far::spawn_faces(&mut commands, &packed, sky.is_some(), geometry.is_some());
    }
    commands.spawn((
        ProbeSun,
        Name::new("car reflection sun"),
        DirectionalLight {
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::default(),
        RenderLayers::layer(LAYER),
    ));
    *done = true;
}

/// Meshes on the default layer are drawn by the probe too when they are big
/// enough seen from the cube's centre ([`Selection`]), except the focused
/// car's; a mesh that leaves the default layer leaves the probe. Every mesh
/// is checked when the centre has moved; otherwise the new and re-layered
/// ones. While the Performance test's switch (part of the phone preset) draws
/// no face, nothing is chosen; every mesh is checked once it does again.
#[allow(clippy::type_complexity)]
fn assign_layers(
    mut commands: Commands,
    mut selection: ResMut<Selection>,
    mut removed: RemovedComponents<RenderLayers>,
    sky: Option<Res<crate::sky::VehicleProbeSky>>,
    test: Option<Res<crate::perf_test::PerfTest>>,
    meshes: Query<
        (
            Entity,
            Ref<Mesh3d>,
            Option<Ref<RenderLayers>>,
            &GlobalTransform,
            Option<&Aabb>,
            Has<crate::MovingPart>,
            Has<StationaryVehicle>,
            Has<crate::sky::SkyDome>,
            Has<crate::exterior_driver::PlayerDriver>,
            Option<&crate::car_batch::Batch>,
            Has<crate::source_trees::NoEnvPass>,
        ),
        (
            Without<FaceCamera>,
            Without<crate::car_reflection_overlay::OverlayOf>,
        ),
    >,
) {
    let Some(centre) = selection.centre else {
        return;
    };
    if test.is_some_and(|t| t.active().reflections) {
        if selection.chosen_at.is_some() {
            selection.chosen_at = None;
        }
        return;
    }
    let all = selection
        .chosen_at
        .is_none_or(|at| at.distance(centre) >= RESELECT);
    if all {
        selection.chosen_at = Some(centre);
    }
    // A mesh whose layers were removed is back on the default layer.
    let reset: bevy::platform::collections::HashSet<Entity> = removed.read().collect();
    for (entity, mesh, layers, transform, aabb, own, stationary, is_sky, driver, batch, no_env) in &meshes {
        if !all
            && !mesh.is_added()
            && !layers.as_ref().is_some_and(Ref::is_changed)
            && !reset.contains(&entity)
        {
            continue;
        }
        // Trees without an env-map pass are in no reflection (source_trees::has_env_pass).
        let own = own || stationary || driver || batch.is_some_and(|b| b.car == 0) || no_env;
        let current = layers.as_deref().cloned().unwrap_or_default();
        // Bounds not computed yet: drawn until the next choice.
        let big = aabb.is_none_or(|aabb| {
            let world = transform.affine();
            let radius = world.transform_vector3(aabb.half_extents.into()).length();
            let distance = world.transform_point3(aabb.center.into()).distance(centre);
            distance - radius <= selection.far
                && radius >= selection.min_size * distance.max(f32::EPSILON)
        });
        let takes_sky = !is_sky || sky.is_none();
        let wanted = if current.intersects(&RenderLayers::layer(0)) && !own && big && takes_sky {
            current.clone().with(LAYER)
        } else {
            current.clone().without(LAYER)
        };
        if wanted != current {
            commands.entity(entity).insert(wanted);
        }
    }
}

/// Bevy builds every sun's cascades for every active camera and then finds
/// each cascade's casters on the CPU, whether or not the view takes that sun.
/// The faces take none: drop theirs before the casters are found (4 cascades
/// of 6 faces doubled the render schedule's CPU time).
#[expect(clippy::type_complexity)] // The cascade exclusion covers both probe camera types.
fn drop_cascades(
    faces: Query<Entity, Or<(With<FaceCamera>, With<packed_far::Face>)>>,
    mut lights: Query<&mut bevy::light::Cascades>,
) {
    for mut cascades in &mut lights {
        for face in &faces {
            cascades.cascades.remove(&face);
        }
    }
}

/// Whether a face is redrawn this frame: `per_frame` faces in turn.
fn drawn(face: usize, frame: usize, per_frame: usize) -> bool {
    (face + 6 - frame * per_frame % 6) % 6 < per_frame
}

/// Frames after which the cube of a still scene has settled: the scene has
/// loaded and every face has been drawn many times.
const SETTLED: usize = 240;
/// [authored] A settled cube still draws a face this often, every face within
/// a few seconds, and so takes in what finished loading late.
const REFRESH: usize = 30;

/// The turn of a still scene's cube: every frame until it has settled, then
/// every [`REFRESH`] frames; `None` rests.
fn still_turn(frame: usize) -> Option<usize> {
    match frame.checked_sub(SETTLED) {
        None => Some(frame),
        Some(after) => after.is_multiple_of(REFRESH).then_some(after / REFRESH),
    }
}

/// Centre the faces on the focused car and keep the probe's sun, exposure,
/// sky lighting and fog those of the scene.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn follow(
    mut commands: Commands,
    driving: Option<Res<crate::Driving>>,
    replay: Option<Res<crate::replay::Replay>>,
    mut faces: Query<(Entity, &FaceCamera, &mut Camera, &mut Transform, &mut Exposure)>,
    viewer: Query<
        (
            Option<Ref<Exposure>>,
            Option<Ref<EnvironmentMapLight>>,
            Option<Ref<DistanceFog>>,
        ),
        (With<crate::ViewerCamera>, Without<FaceCamera>),
    >,
    suns: Query<(&DirectionalLight, &Transform), (Without<ProbeSun>, Without<FaceCamera>)>,
    mut probe_sun: Query<(&mut DirectionalLight, &mut Transform), (With<ProbeSun>, Without<FaceCamera>)>,
    mut selection: ResMut<Selection>,
    mut rotation: ResMut<Rotation>,
    test: Option<Res<crate::perf_test::PerfTest>>,
    environment: Res<crate::car_reflection_overlay::Environment>,
    levers: Res<slice::Levers>,
    mut cube: ResMut<Cube>,
) {
    // The Performance test's `reflections` switch: no face is drawn.
    let off = test.is_some_and(|t| t.active().reflections);
    // `GRID_REFL_WORKING_IDLE`: nothing samples the working cube while the
    // materials read the packed near cube alone (packed_far::activate_receiver
    // wakes these faces in the frame it falls back to them).
    let idle = levers.working_idle && environment.packed && environment.current_packed.is_none();
    // A replay presents snapshot poses while the live runtime is paused.
    let pose = replay
        .as_deref()
        .and_then(|r| r.session.as_ref())
        .and_then(|s| s.shown.as_ref())
        .and_then(|s| s.cars.first())
        .map(|car| car.drawn_pose())
        .or_else(|| driving.as_deref().and_then(|d| d.shown_pose(0)));
    let centre = pose.map(|p| p.transform_point3(Vec3::Y * CENTRE_HEIGHT))
        .or(selection.centre);
    if centre.is_some() {
        selection.centre = centre;
    }
    let view = viewer.single().ok();
    let turn = if rotation.still { still_turn(rotation.frame) } else { Some(rotation.frame) };
    rotation.frame += 1;
    let per_frame = rotation.per_frame;
    let (step, cut) = rotation.scheduler.moved(centre);
    let mask = match turn {
        None if !cut => 0,
        _ if per_frame < 6 && levers.motion_order => rotation.scheduler.pick(per_frame, step, cut),
        _ if cut => 0b111111,
        turn => (0..6).filter(|&face| drawn(face, turn.unwrap_or(0), per_frame)).fold(0, |mask, face| mask | 1 << face),
    };
    let resting = mask == 0;
    if cube.resting != resting {
        cube.resting = resting;
    }
    for (entity, face, mut camera, mut transform, mut exposure) in &mut faces {
        let drawn = !off && !idle && mask & 1 << face.0 != 0;
        if camera.is_active != drawn {
            camera.is_active = drawn;
        }
        if let Some(centre) = centre {
            *transform = face_transform(face.0, centre);
        }
        let Some((viewer_exposure, environment, fog)) = &view else {
            continue;
        };
        if let Some(e) = viewer_exposure
            && e.is_changed()
        {
            *exposure = **e;
        }
        if let Some(e) = environment
            && e.is_changed()
        {
            commands.entity(entity).insert((**e).clone());
        }
        if let Some(f) = fog
            && f.is_changed()
        {
            commands.entity(entity).insert((**f).clone());
        }
    }
    // The brightest sun of the default layer.
    let sun = suns
        .iter()
        .filter(|(light, _)| light.illuminance > 0.)
        .max_by(|a, b| a.0.illuminance.total_cmp(&b.0.illuminance));
    if let (Some((light, transform)), Ok((mut copy, mut copy_transform))) =
        (sun, probe_sun.single_mut())
    {
        *copy = DirectionalLight {
            shadow_maps_enabled: false,
            contact_shadows_enabled: false,
            ..*light
        };
        *copy_transform = *transform;
    }
}

/// The frame's faces into the cube, after every camera has drawn. A face not
/// redrawn this frame (`GRID_CAR_REFLECTIONS_FACES`) keeps its last image.
///
/// The faces write their own targets: a face with its output skipped
/// (`CameraOutputMode::Skip`) and a clear colour gets no view target from
/// Bevy (`prepare_view_targets`), so it is not drawn at all.
fn copy_faces(
    cube: Option<Res<Cube>>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let Some(cube) = cube.filter(|cube| !cube.resting) else {
        return;
    };
    let Some(target) = images.get(&cube.image) else {
        return;
    };
    let Some(faces) = cube
        .faces
        .iter()
        .map(|h| images.get(h))
        .collect::<Option<Vec<_>>>()
    else {
        return;
    };
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor {
        label: Some("car reflection faces"),
    });
    for (face, source) in faces.iter().enumerate() {
        let mut destination = target.texture.as_image_copy();
        destination.origin.z = face as u32;
        encoder.copy_texture_to_texture(
            source.texture.as_image_copy(),
            destination,
            Extent3d {
                width: cube.size,
                height: cube.size,
                depth_or_array_layers: 1,
            },
        );
    }
    queue.submit([encoder.finish()]);
    cube.copies.fetch_add(1, Ordering::AcqRel);
}

/// `GRID_CAR_REFLECTIONS_DUMP=N`: after N copies, the cube's six faces side
/// by side (+X, −X, +Y, −Y, +Z, −Z) as a PNG in the data directory's
/// `graphics/`, tone mapped x/(1+x) for viewing.
fn dump(mut commands: Commands, cube: Res<Cube>, mut state: ResMut<Dump>) {
    if state.done || cube.copies.load(Ordering::Acquire) < state.after {
        return;
    }
    state.done = true;
    commands
        .spawn(Readback::texture(cube.image.clone()))
        .observe(write_dump);
}

fn write_dump(event: On<ReadbackComplete>, mut commands: Commands, cube: Res<Cube>) {
    commands.entity(event.entity).despawn();
    let directory = crate::settings::data_dir().join("graphics");
    let path = directory.join(format!(
        "car-reflections-{}.png",
        cube.copies.load(Ordering::Acquire)
    ));
    match save_cube_strip(&event.data, cube.size as usize, &path) {
        Ok(()) => println!("car_reflections dump={}", path.display()),
        Err(error) => eprintln!("car_reflections dump=failed {error}"),
    }
}

/// A read-back Rgba16Float cube's six faces side by side (+X, −X, +Y, −Y,
/// +Z, −Z) as an sRGB PNG, tone mapped x/(1+x) for viewing.
pub(crate) fn save_cube_strip(data: &[u8], size: usize, path: &std::path::Path) -> Result<(), String> {
    if data.len() != size * size * 6 * 8 {
        return Err(format!("bytes={}", data.len()));
    }
    let mut rgba = vec![255u8; size * 6 * size * 4];
    for (i, pixel) in data.as_chunks::<8>().0.iter().enumerate() {
        let (face, rest) = (i / (size * size), i % (size * size));
        let (y, x) = (rest / size, rest % size);
        let at = (y * size * 6 + face * size + x) * 4;
        for c in 0..3 {
            let v = crate::scene_probe::half(u16::from_le_bytes([pixel[c * 2], pixel[c * 2 + 1]]));
            let v = (v / (1. + v)).clamp(0., 1.);
            let srgb = if v <= 0.003_130_8 {
                12.92 * v
            } else {
                1.055 * v.powf(1. / 2.4) - 0.055
            };
            rgba[at + c] = (srgb * 255. + 0.5) as u8;
        }
    }
    let image = Image::new(
        Extent3d {
            width: (size * 6) as u32,
            height: size as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::MAIN_WORLD,
    );
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    }
    image
        .try_into_dynamic()
        .map_err(|e| format!("{e:?}"))?
        .to_rgb8()
        .save(path)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No layer is chosen while the switch draws no face; the first frame that
    /// draws them again checks every mesh, also the ones spawned meanwhile.
    #[test]
    fn layers_wait_while_no_face_is_drawn() {
        let mut app = App::new();
        let centre = Some(Vec3::ZERO);
        app.insert_resource(Selection { min_size: 0., far: 100., centre, chosen_at: None })
            .init_resource::<crate::perf_test::PerfTest>()
            .add_systems(Update, assign_layers);
        let mesh = |app: &mut App| app.world_mut().spawn((Mesh3d::default(), GlobalTransform::default())).id();
        let reflected = |app: &App, e: Entity| {
            app.world().get::<RenderLayers>(e).is_some_and(|l| l.intersects(&RenderLayers::layer(LAYER)))
        };
        let first = mesh(&mut app);
        app.update();
        assert!(reflected(&app, first));
        app.world_mut().resource_mut::<crate::perf_test::PerfTest>().switches.reflections = true;
        let second = mesh(&mut app);
        app.update();
        app.update();
        assert!(!reflected(&app, second));
        app.world_mut().resource_mut::<crate::perf_test::PerfTest>().switches.reflections = false;
        app.update();
        assert!(reflected(&app, first) && reflected(&app, second));
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_track_saves_its_static_env_map() {
        let root = std::path::PathBuf::from(
            std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"),
        );
        let mut tracks = 0;
        for region in ["europe", "japan", "usa"] {
            let mut dirs: Vec<_> = std::fs::read_dir(root.join("tracks").join(region))
                .unwrap()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.join("land.pssg").exists())
                .collect();
            dirs.sort();
            for dir in dirs {
                let name = dir.file_name().unwrap().to_string_lossy().into_owned();
                let mut routes: Vec<_> = std::fs::read_dir(&dir)
                    .unwrap()
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|n| n.starts_with("route_") && dir.join(n).join("track.jpk").exists())
                    .collect();
                routes.sort();
                let Some(first) = routes.first() else { continue };
                let route = grid_tools::route::Route::new(&format!("tracks/{region}/{name}/{first}")).unwrap();
                let each: Vec<Option<Vec3>> = ["land.pssg", "tracksplit.pssg"]
                    .into_iter()
                    .map(|file| {
                        let bytes = grid_formats::game_fs::read(root.join(route.track_file(file))).ok()?;
                        static_node(&grid_formats::pssg::read_tree(&bytes).ok()?)
                    })
                    .collect();
                println!("static_env_map track={name} land={:?} tracksplit={:?}", each[0], each[1]);
                let origin = static_origin(&root, &route).unwrap_or_else(|| panic!("{name}"));
                assert_eq!(Some(origin), each[0].or(each[1]), "{name}");
                if let (Some(a), Some(b)) = (each[0], each[1]) {
                    assert!(a.distance(b) < 0.01, "{name}: land {a} tracksplit {b}");
                }
                tracks += 1;
            }
        }
        assert!(tracks >= 15, "{tracks}");
    }

    #[test]
    fn the_face_that_looks_down_holds_no_scene() {
        let scene = RenderLayers::layer(LAYER);
        for face in 0..6 {
            assert_eq!(face_layers(face, false).intersects(&scene), direction(face, 0.5, 0.5).y >= 0.);
            assert!(face_layers(face, true).intersects(&scene));
        }
    }

    #[test]
    fn static_cars_and_scenery_bind_different_cubes() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>();
        let scenery = scenery_cube(&mut app, Vec3::X);
        install_static(&mut app);
        let world = app.world();
        let car = &world.resource::<crate::car_reflection_overlay::Environment>().image;
        assert_eq!(Some(car), world.resource::<crate::water_probe::Probes>().static_sky.as_ref());
        assert_ne!(car, &scenery);
        assert_eq!(world.resource::<SceneryEnvironment>().0, scenery);
        assert!(!world.contains_resource::<Cube>());
    }

    #[test]
    fn levels_follow_the_original_sizes() {
        assert_eq!(Level::parse("original").map(Level::size), Some(256));
        assert_eq!(Level::parse("high").map(Level::size), Some(512));
        assert_eq!(Level::parse("ultra").map(Level::size), Some(1024));
        assert_eq!(Level::parse("off"), Some(Level::Off));
        assert_eq!(Level::parse("static").map(Level::size), Some(128));
        assert_eq!(Level::default(), Level::Static);
        assert_eq!(Level::parse("2048"), None);
    }

    #[test]
    fn explicit_vulkan_keeps_the_automatic_adapter_probe() {
        use wgpu::Backends;
        assert!(can_use_vulkan_probe(None, false));
        for value in ["vulkan", "VK", " Vulkan "] {
            let backends = Some(Backends::from_comma_list(value));
            assert!(can_use_vulkan_probe(backends, false));
            assert!(!can_use_vulkan_probe(backends, true));
        }
        assert!(!can_use_vulkan_probe(None, true));
        for set in [Backends::DX12, Backends::VULKAN | Backends::DX12, Backends::empty()] {
            assert!(!can_use_vulkan_probe(Some(set), false));
        }
    }

    #[test]
    fn a_discrete_gpu_takes_the_original_cube() {
        use wgpu::DeviceType::*;
        assert_eq!(default_for(Some(DiscreteGpu)), Level::Original);
        for other in [IntegratedGpu, VirtualGpu, Cpu, Other] {
            assert_eq!(default_for(Some(other)), Level::Static, "{other:?}");
        }
        assert_eq!(default_for(None), Level::Static);
    }

    #[test]
    fn the_reflection_layer_keeps_a_mesh_on_the_default_layer() {
        assert!(default_layers(None));
        assert!(default_layers(Some(&RenderLayers::layer(0))));
        assert!(default_layers(Some(&RenderLayers::from_layers(&[0, LAYER]))));
        assert!(!default_layers(Some(&RenderLayers::layer(LAYER))));
        assert!(!default_layers(Some(&crate::car_batch::hidden_layer())));
        assert!(!default_layers(Some(&RenderLayers::from_layers(&[0, 3]))));
    }

    #[test]
    fn a_still_cube_rests_but_keeps_taking_every_face() {
        assert!((0..SETTLED).all(|frame| still_turn(frame) == Some(frame)));
        let turns: Vec<_> = (SETTLED..SETTLED + 6 * REFRESH).filter_map(still_turn).collect();
        assert_eq!(turns, [0, 1, 2, 3, 4, 5]);
        let faces: Vec<_> = turns.iter().flat_map(|&turn| (0..6).filter(move |&face| drawn(face, turn, 1))).collect();
        assert_eq!(faces, [0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn rotation_draws_every_face_in_turn() {
        for per_frame in 1..=6 {
            let mut count = [0; 6];
            for frame in 0..6 {
                let faces = (0..6).filter(|&f| drawn(f, frame, per_frame));
                for face in faces {
                    count[face] += 1;
                }
            }
            assert_eq!(count, [per_frame; 6], "per_frame={per_frame}");
        }
        assert!((0..6).all(|f| drawn(f, 7, 6)));
    }

    #[test]
    fn faces_look_along_the_cube_directions() {
        for face in 0..6 {
            let t = face_transform(face, Vec3::new(1., 2., 3.));
            // A camera looks down its −Z.
            let forward = t.rotation * Vec3::NEG_Z;
            assert!(forward.distance(direction(face, 0.5, 0.5)) < 1e-5, "face {face}");
            assert_eq!(t.translation, Vec3::new(1., 2., 3.));
        }
    }
}
