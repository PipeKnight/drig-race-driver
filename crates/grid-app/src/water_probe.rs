//! The original's static water environment maps (`WaterEnvMap`,
//! docs/WATER.md "Environment map"): one cube per child of land.pssg's `water`
//! node, centred on that child's world origin (sea level: y 0, Detroit
//! −8.9), 128 texels a face, cleared to grey 0.2 and drawn once while the
//! race is set up with the water hidden, far plane 2000 m (0x5FBA30,
//! 0x64C9B0). The water draws of a child sample its cube. The track's
//! static_env_map node (0x985550 and 0x9853C0) supplies the scenery cube.
//! Static cars use their own six sky-only faces, excluding the world layer.
//!
//! The port draws the six faces of each cube while the pipeline
//! warm-up's cover is still up after the scene is restored
//! ([`crate::pipeline_warmup::Warmup::restoring`]). The cover stays up until
//! startup copies complete or the probe wait expires. Meanwhile every sun
//! drops its shadow maps (otherwise each face gets four cascades), and the sky
//! dome sits on the first probe's centre. Without the warm-up
//! (`GRID_PIPELINE_WARMUP=0`) the faces draw for [`FALLBACK_FRAMES`] frames
//! from the start, visibly.
//!
//! AUTHORED: Rgba16Float (the original: A8R8G8B8 with the peak in alpha),
//! near 0.1 m, sunlit without shadows; cars on the grid and the main camera's
//! choice of track levels are drawn; several probes share one sky position.
//! `GRID_WATER_PROBE_DUMP=1` writes each cube as a PNG strip to the data
//! directory's `graphics/`.
use bevy::{
    camera::{
        Exposure, Hdr, RenderTarget,
        visibility::{RenderLayers, VisibilitySystems, VisibleEntities},
    },
    core_pipeline::tonemapping::Tonemapping,
    light::EnvironmentMapLight,
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        extract_component::ExtractComponentPlugin,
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

/// Texels a face (0x9853C0's render target).
pub const SIZE: u32 = 128;
/// The env pass's far distance (0x5FBA30: 2000.0).
pub const FAR: f32 = 2000.;
/// AUTHORED near plane.
const NEAR: f32 = 0.1;
/// The comparison mode of the scenery's cube, in linear light.
const CLEAR: f32 = 0.2;
/// The clear colour of the water's cubes and of the cars' sky cube below the
/// horizon, a display value (0x9853C0: 0.2, 0.2, 0.2, 1; the running game
/// clears to 0xFF333333).
const STATIC_CLEAR: f32 = 0.2;
const SCENERY_NEAR: f32 = 0.2;
const SCENERY_CLEAR: f32 = 25. / 255.;
/// Frames drawn without a cover, or the capture budget before the warm-up
/// may finish with an incomplete probe [authored].
pub const FALLBACK_FRAMES: u32 = 120;
/// Copies needed before a capture may end [authored].
const MIN_COPIES: u64 = 2;

/// A water draw; hidden while the probes draw (the original hides the water
/// root).
#[derive(Component)]
pub struct WaterSurface;

#[derive(Component)]
struct Face;

#[derive(Component)]
struct SceneryFace;

#[derive(Component)]
struct WaterFace;

/// The route's water samples cubes of its own.
#[derive(Resource)]
pub(crate) struct WaterCubes;

#[derive(Component)]
pub(crate) struct RouteProbeDecal;

#[derive(Component)]
pub(crate) struct SceneryOrnament;

pub(crate) fn authored_scenery_ornaments() -> bool {
    crate::dev::var("GRID_DIAGNOSTIC_SCENERY_CUBE_ORNAMENTS").as_deref() != Ok("legacy")
}

pub(crate) const SCENERY_LAYER: usize = 26;
pub(crate) const WATER_SKY_LAYER: usize = 46;

pub(crate) fn authored_scenery_cheap() -> bool {
    crate::dev::var("GRID_DIAGNOSTIC_SCENERY_CUBE_CHEAP").as_deref() == Ok("native")
}

pub(crate) fn scenery_cheap_trial() -> bool {
    matches!(
        crate::dev::var("GRID_DIAGNOSTIC_SCENERY_CUBE_CHEAP").as_deref(),
        Ok("legacy" | "native")
    )
}

pub(crate) fn authored_scenery_sky() -> bool {
    crate::dev::var("GRID_DIAGNOSTIC_SCENERY_CUBE_SKY").as_deref() != Ok("legacy")
}

/// The cubes and their faces' render targets.
#[derive(Resource, Clone, ExtractResource)]
pub struct Probes {
    pub(crate) static_sky: Option<Handle<Image>>,
    origins: Vec<Vec3>,
    cubes: Vec<Handle<Image>>,
    faces: Vec<Vec<Handle<Image>>>,
    /// The faces are drawn and copied this frame.
    active: bool,
    copies: Arc<AtomicU64>,
}

#[cfg(test)]
impl Probes {
    pub(crate) fn set_completed_copies(&self, copies: u64) {
        self.copies.store(copies, Ordering::Release);
    }
}

#[derive(Default, PartialEq, Eq, Debug, Clone, Copy)]
enum Stage {
    #[default]
    Waiting,
    Capturing,
    Done,
}

#[derive(Resource, Default)]
pub(crate) struct Capture {
    stage: Stage,
    frames: u32,
    suns: Vec<Entity>,
    hidden: Vec<(Entity, Visibility)>,
    dump: bool,
    cheap: bool,
}

impl Capture {
    pub(crate) fn done(&self) -> bool {
        self.stage == Stage::Done
    }

    pub(crate) fn collecting(&self) -> bool {
        self.stage == Stage::Capturing
    }

    fn finished(&self, warmup: Option<&crate::pipeline_warmup::Warmup>, copies: u64) -> bool {
        let expired = self.frames >= FALLBACK_FRAMES;
        match warmup {
            Some(warmup) => warmup.finishing() && (copies >= MIN_COPIES || expired),
            None => expired,
        }
    }
}

/// One cube per origin, filled with the clear colour until drawn; returns
/// their handles in origin order. Additive: water, scenery and static car
/// sky probes share capture timing but use independent targets.
pub fn install(app: &mut App, origins: Vec<Vec3>) -> Vec<Handle<Image>> {
    if !origins.is_empty() {
        app.insert_resource(WaterCubes);
    }
    let clear = Color::srgb(STATIC_CLEAR, STATIC_CLEAR, STATIC_CLEAR).to_linear().red;
    if crate::cube_mips::enabled() {
        crate::cube_mips::install(app);
        return install_cubes(app, origins, clear, crate::cube_mips::levels(SIZE));
    }
    install_cubes(app, origins, clear, 1)
}

pub(crate) fn install_static_sky(app: &mut App) -> Handle<Image> {
    let sky = install_cubes(app, vec![Vec3::ZERO], sky_clear().to_linear().red, 1).remove(0);
    app.world_mut().resource_mut::<Probes>().static_sky = Some(sky.clone());
    sky
}

/// `GRID_STATIC_SKY_CLEAR=linear`: 0.2 in linear light, as before.
fn sky_clear() -> Color {
    if crate::dev::var("GRID_STATIC_SKY_CLEAR").as_deref() == Ok("linear") {
        Color::linear_rgb(CLEAR, CLEAR, CLEAR)
    } else {
        Color::srgb(STATIC_CLEAR, STATIC_CLEAR, STATIC_CLEAR)
    }
}

pub(crate) fn install_scenery(app: &mut App, origin: Vec3) -> Handle<Image> {
    let clear = if authored_scenery_camera() {
        Color::srgb(SCENERY_CLEAR, SCENERY_CLEAR, SCENERY_CLEAR).to_linear().red
    } else {
        CLEAR
    };
    install_cubes(app, vec![origin], clear, 1).remove(0)
}

fn authored_scenery_camera() -> bool {
    crate::dev::var("GRID_DIAGNOSTIC_SCENERY_CUBE_CAMERA").as_deref() != Ok("legacy")
}

fn install_cubes(app: &mut App, origins: Vec<Vec3>, initial_clear: f32, levels: u32) -> Vec<Handle<Image>> {
    if origins.is_empty() {
        return Vec::new();
    }
    let (cubes, faces) = allocate(app, origins.len(), initial_clear, levels);
    println!(
        "water_probe probes={} size={SIZE} levels={levels} far={FAR} origins={:?}",
        origins.len(),
        origins.iter().map(|o| o.to_array()).collect::<Vec<_>>()
    );
    if let Some(mut probes) = app.world_mut().get_resource_mut::<Probes>() {
        probes.origins.extend(origins);
        probes.cubes.extend(cubes.iter().cloned());
        probes.faces.extend(faces);
        return cubes;
    }
    app.insert_resource(Probes {
        static_sky: None,
        origins,
        cubes: cubes.clone(),
        faces,
        active: false,
        copies: Arc::default(),
    })
    .insert_resource(Capture {
        dump: crate::dev::var("GRID_WATER_PROBE_DUMP").is_ok_and(|v| v == "1"),
        cheap: authored_scenery_cheap(),
        ..default()
    })
    .add_plugins(ExtractResourcePlugin::<Probes>::default())
    .add_systems(Update, capture)
    .add_systems(
        PostUpdate,
        (filter_scenery_faces, filter_water_faces, env_pass_trees)
            .chain()
            .after(VisibilitySystems::CheckVisibility)
            .before(VisibilitySystems::MarkNewlyHiddenEntitiesInvisible),
    );
    app.add_plugins(ExtractComponentPlugin::<bevy::pbr::StaticSceneryCheapMaterials>::default());
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(Render, copy_faces.in_set(RenderSystems::Cleanup));
    }
    cubes
}

/// `count` grey cubes of `levels` levels and their face targets.
#[allow(clippy::type_complexity)]
fn allocate(app: &mut App, count: usize, initial_clear: f32, levels: u32) -> (Vec<Handle<Image>>, Vec<Vec<Handle<Image>>>) {
    let mut images = app.world_mut().resource_mut::<Assets<Image>>();
    let grey = half_bits(initial_clear).to_le_bytes();
    let one = half_bits(1.).to_le_bytes();
    let pixel = [grey[0], grey[1], grey[0], grey[1], grey[0], grey[1], one[0], one[1]];
    let mut cubes = Vec::new();
    let mut faces = Vec::new();
    for _ in 0..count {
        let mut cube = Image::new_fill(
            Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 6 },
            TextureDimension::D2,
            &pixel,
            TextureFormat::Rgba16Float,
            bevy::asset::RenderAssetUsages::RENDER_WORLD,
        );
        cube.texture_descriptor.usage =
            TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::COPY_SRC;
        if levels > 1 {
            cube.texture_descriptor.mip_level_count = levels;
            cube.texture_descriptor.usage |= TextureUsages::RENDER_ATTACHMENT;
            cube.data = Some(crate::cube_mips::fill(SIZE, levels, &pixel));
            cube.sampler = bevy::image::ImageSampler::linear();
        }
        cube.texture_view_descriptor = Some(TextureViewDescriptor {
            dimension: Some(TextureViewDimension::Cube),
            ..default()
        });
        cubes.push(images.add(cube));
        faces.push(
            (0..6)
                .map(|_| {
                    let mut face = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba16Float, None);
                    face.texture_descriptor.usage |= TextureUsages::COPY_SRC;
                    images.add(face)
                })
                .collect(),
        );
    }
    (cubes, faces)
}

/// The ground and its decals. The original draws neither into the scenery's
/// cube nor into the water's: in San Francisco both have an empty face
/// downwards, though the sea bed lies 20 m under the water's probe.
type Ground = Or<(With<RouteProbeDecal>, With<MeshMaterial3d<crate::track_surface::SurfaceMaterial>>)>;

fn filter_scenery_faces(
    mut faces: Query<&mut VisibleEntities, With<SceneryFace>>,
    sky: Query<(), With<crate::sky::SkyDome>>,
    loading_dome: Query<(), With<crate::sky::SceneryProbeDome>>,
    levels: Option<Res<crate::ornament_lod::Lods>>,
    ornaments: Query<&crate::ornament_lod::OrnamentLevel>,
    ground: Query<(), Ground>,
) {
    let replace_sky = !loading_dome.is_empty();
    let replace_ornaments = levels.as_deref().filter(|_| authored_scenery_ornaments());
    for mut visibility in &mut faces {
        visibility.get_mut(std::any::TypeId::of::<Mesh3d>()).retain(|&entity| {
            !(ground.contains(entity)
                || replace_sky && sky.contains(entity)
                || replace_ornaments.is_some_and(|levels| {
                    ornaments.get(entity).is_ok_and(|ornament| levels.is_route_ornament(ornament.instance))
                }))
        });
    }
}

/// The water's cubes hold what the scenery's does, under a sky of their own:
/// no ground, and of the ornaments only the copies of the key features. The
/// recorded original draws only the sky towards San Francisco's bay; far
/// waves, nearly flat, mirror that strip above the horizon, so a hill in it
/// darkens the whole bay.
fn filter_water_faces(
    mut faces: Query<&mut VisibleEntities, With<WaterFace>>,
    sky: Query<(), With<crate::sky::SkyDome>>,
    scenery_dome: Query<(), With<crate::sky::SceneryProbeDome>>,
    loading_dome: Query<(), With<crate::sky::WaterProbeDome>>,
    levels: Option<Res<crate::ornament_lod::Lods>>,
    ornaments: Query<&crate::ornament_lod::OrnamentLevel>,
    ground: Query<(), Ground>,
) {
    let replace_sky = !loading_dome.is_empty();
    let replace_ornaments = levels.as_deref().filter(|_| authored_scenery_ornaments());
    for mut visibility in &mut faces {
        visibility.get_mut(std::any::TypeId::of::<Mesh3d>()).retain(|&entity| {
            !(ground.contains(entity)
                || scenery_dome.contains(entity)
                || replace_sky && sky.contains(entity)
                || replace_ornaments.is_some_and(|levels| {
                    ornaments.get(entity).is_ok_and(|ornament| levels.is_route_ornament(ornament.instance))
                }))
        });
    }
}

struct RuleOnce(bool);
impl Default for RuleOnce {
    fn default() -> Self {
        Self(crate::source_trees::env_pass_rule())
    }
}

/// The probes are env-map passes (0x5C1880), which draw only the shader
/// passes of mask 0x10: of the trees, only the impostor cards, faced to the
/// cube centre ([`crate::source_trees::has_env_pass`]). Every face drops the
/// tree parts without that pass and draws each card from a twin faced to the
/// face's own centre, shared by the six faces of a probe and kept on a layer
/// no camera draws. A twin made this frame draws from the next one (the cube
/// is redrawn every frame of the capture); the twins go with the faces.
#[allow(clippy::type_complexity)]
fn env_pass_trees(
    mut commands: Commands,
    mut faces: Query<(&GlobalTransform, &mut VisibleEntities), With<Face>>,
    excluded: Query<(), With<crate::source_trees::NoEnvPass>>,
    cards: Query<(
        &crate::source_trees::Facing,
        &Mesh3d,
        &Transform,
        Option<&bevy::camera::primitives::Aabb>,
        Option<&MeshMaterial3d<StandardMaterial>>,
        Option<&MeshMaterial3d<crate::tree_cards::CardMaterial>>,
        Option<&bevy::mesh::MeshTag>,
    )>,
    mut seen: Query<&mut ViewVisibility, With<crate::source_trees::TwinOf>>,
    mut meshes: ResMut<Assets<Mesh>>,
    (mut twins, rule): (Local<std::collections::HashMap<(Entity, [u32; 3]), Option<Entity>>>, Local<RuleOnce>),
) {
    if faces.is_empty() || !rule.0 {
        for twin in twins.drain().filter_map(|(_, twin)| twin) {
            commands.entity(twin).despawn();
        }
        return;
    }
    for (centre, mut visible) in &mut faces {
        let eye = centre.translation();
        let key = eye.to_array().map(f32::to_bits);
        let list = visible.get_mut(std::any::TypeId::of::<Mesh3d>());
        let mut swapped = false;
        list.retain_mut(|entity| {
            if excluded.contains(*entity) {
                return false;
            }
            let Ok((facing, mesh, transform, aabb, standard, card, shade)) = cards.get(*entity) else {
                return true;
            };
            if !facing.is_card() {
                return true;
            }
            match twins.get(&(*entity, key)) {
                Some(Some(twin)) => {
                    if let Ok(mut view) = seen.get_mut(*twin) {
                        bevy::camera::visibility::SetViewVisibility::set_visible(&mut view);
                        *entity = *twin;
                        swapped = true;
                    }
                }
                Some(None) => {}
                None => {
                    if let Some(faced) = meshes.get(&mesh.0).map(|m| crate::source_trees::eye_faced(facing, m, eye)) {
                        let twin = crate::source_trees::spawn_twin(
                            &mut commands,
                            ("probe card twin", crate::car_batch::hidden_layer()),
                            meshes.add(faced),
                            (transform, aabb),
                            (standard, card),
                        );
                        if let (Some(twin), Some(shade)) = (twin, shade) {
                            commands.entity(twin).insert(shade.clone());
                        }
                        twins.insert((*entity, key), twin);
                    }
                }
            }
            true
        });
        if swapped {
            list.sort_unstable();
            list.dedup();
        }
    }
}

/// A positive normal f32 as half-float bits (truncated mantissa).
fn half_bits(value: f32) -> u16 {
    let bits = value.to_bits();
    let exponent = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    ((exponent.clamp(1, 30) as u16) << 10) | ((bits >> 13) & 0x3ff) as u16
}

/// Start the faces once the scene is restored under the warm-up's cover and
/// end them before it lifts.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn capture(
    mut commands: Commands,
    mut state: ResMut<Capture>,
    mut probes: ResMut<Probes>,
    scenery: Option<Res<crate::car_reflections::SceneryEnvironment>>,
    warmup: Option<Res<crate::pipeline_warmup::Warmup>>,
    viewer: Query<
        (Option<&Exposure>, Option<&EnvironmentMapLight>, Option<&DistanceFog>),
        With<crate::ViewerCamera>,
    >,
    faces: Query<Entity, With<Face>>,
    scenery_ornaments: Query<Entity, With<SceneryOrnament>>,
    mut suns: Query<(Entity, &mut DirectionalLight)>,
    mut water: Query<(Entity, &mut Visibility), With<WaterSurface>>,
) {
    match state.stage {
        Stage::Done => {}
        Stage::Waiting => {
            if warmup.as_ref().is_some_and(|w| !w.restoring()) {
                return;
            }
            let Ok((exposure, environment, fog)) = viewer.single() else {
                return;
            };
            let legacy_raster = crate::dev::var("GRID_DIAGNOSTIC_SCENERY_CUBE_RASTER")
                .as_deref() == Ok("legacy");
            for (probe, (origin, targets)) in probes.origins.iter().zip(&probes.faces).enumerate() {
                let is_scenery = scenery.as_ref().is_some_and(|cube| cube.0 == probes.cubes[probe]);
                let sky_only = probes.static_sky.as_ref() == Some(&probes.cubes[probe]);
                let authored = is_scenery && authored_scenery_camera();
                let (near, clear) = if authored {
                    (SCENERY_NEAR, Color::srgb(SCENERY_CLEAR, SCENERY_CLEAR, SCENERY_CLEAR))
                } else if is_scenery {
                    (NEAR, Color::linear_rgb(CLEAR, CLEAR, CLEAR))
                } else if sky_only {
                    (NEAR, sky_clear())
                } else {
                    (NEAR, Color::srgb(STATIC_CLEAR, STATIC_CLEAR, STATIC_CLEAR))
                };
                if is_scenery {
                    println!("scenery_environment probe={probe} authored_camera={authored} near={near} clear={clear:?}");
                    if scenery_cheap_trial() {
                        println!("scenery_cheap route_probe={probe} native={}", state.cheap);
                    }
                }
                // The authored scenery projection uses D3D9's integer pixel centers.
                // Shift its raster by half a pixel to retain the same coverage on wgpu.
                let raster = is_scenery && !legacy_raster;
                if raster {
                    println!("scenery_environment authored_raster=true offset_px=-0.5,-0.5 probe={probe}");
                }
                for (face, target) in targets.iter().enumerate() {
                    let mut camera = commands.spawn((
                        Face,
                        Name::new(format!("water probe {probe} face {face}")),
                        Camera3d::default(),
                        Camera {
                            order: -40 + (probe * 6 + face) as isize,
                            clear_color: ClearColorConfig::Custom(clear),
                            sub_camera_view: raster.then_some(bevy::camera::SubCameraView {
                                full_size: UVec2::splat(SIZE),
                                offset: Vec2::splat(-0.5),
                                size: UVec2::splat(SIZE),
                            }),
                            ..default()
                        },
                        RenderTarget::Image(target.clone().into()),
                        Projection::Perspective(PerspectiveProjection {
                            fov: std::f32::consts::FRAC_PI_2,
                            aspect_ratio: 1.,
                            near,
                            far: FAR,
                            ..default()
                        }),
                        crate::car_reflections::face_transform(face, *origin),
                        Hdr,
                        exposure.cloned().unwrap_or_default(),
                        Tonemapping::None,
                        Msaa::Off,
                        bevy::light::cluster::ClusterConfig::Single,
                    ));
                    if sky_only {
                        // Never include layer zero, even when a route has no dome.
                        camera.insert(RenderLayers::layer(crate::sky::VEHICLE_SKY_LAYER));
                    } else if is_scenery {
                        camera.insert(SceneryFace);
                        if authored_scenery_sky() || authored_scenery_ornaments() {
                            camera.insert(RenderLayers::layer(0).with(SCENERY_LAYER));
                        }
                        if state.cheap {
                            camera.insert(bevy::pbr::StaticSceneryCheapMaterials::new::<
                                crate::mapped_ornament::MappedMaterial,
                                crate::foundation_backing::RawMaterial,
                            >());
                        } else {
                            // Ambient objects do not depend on loading-light parameters.
                            camera.insert(bevy::pbr::StaticSceneryCheapMaterials::new::<
                                crate::mapped_ornament::MappedMaterial,
                                crate::mapped_ornament::MappedMaterial,
                            >());
                        }
                    } else {
                        // The scenery's layer holds the copies of the key features.
                        camera.insert((WaterFace, RenderLayers::layer(0).with(SCENERY_LAYER).with(WATER_SKY_LAYER)));
                    }
                    if let Some(e) = environment {
                        camera.insert(e.clone());
                    }
                    if let Some(f) = fog {
                        camera.insert(f.clone());
                    }
                }
            }
            for (entity, mut light) in &mut suns {
                if light.shadow_maps_enabled {
                    light.shadow_maps_enabled = false;
                    state.suns.push(entity);
                }
            }
            for (entity, mut visibility) in &mut water {
                state.hidden.push((entity, *visibility));
                *visibility = Visibility::Hidden;
            }
            probes.active = true;
            state.stage = Stage::Capturing;
            println!(
                "water_probe capture=start cameras={} suns_unshadowed={} water_hidden={} warmup={}",
                probes.origins.len() * 6,
                state.suns.len(),
                state.hidden.len(),
                warmup.is_some()
            );
        }
        Stage::Capturing => {
            state.frames += 1;
            let copies = probes.copies.load(Ordering::Acquire);
            if !state.finished(warmup.as_deref(), copies) {
                return;
            }
            for face in &faces {
                commands.entity(face).despawn();
            }
            for ornament in &scenery_ornaments {
                commands.entity(ornament).despawn();
            }
            let restored = std::mem::take(&mut state.suns);
            for entity in &restored {
                if let Ok((_, mut light)) = suns.get_mut(*entity) {
                    light.shadow_maps_enabled = true;
                }
            }
            for (entity, visibility) in std::mem::take(&mut state.hidden) {
                if let Ok((_, mut shown)) = water.get_mut(entity) {
                    *shown = visibility;
                }
            }
            probes.active = false;
            state.stage = Stage::Done;
            if copies < MIN_COPIES {
                warn!("water probe capture expired: complete copies={copies}");
            }
            println!(
                "water_probe capture=done frames={} copies={copies} suns_restored={}",
                state.frames,
                restored.len()
            );
            if state.dump {
                let raw_probe = crate::dev::var("GRID_DIAGNOSTIC_SCENERY_CUBE_RAW");
                for (i, cube) in probes.cubes.iter().enumerate() {
                    let raw = match raw_probe.as_deref() {
                        Ok("all") => true,
                        Ok("1") => scenery.as_ref().is_some_and(|route| route.0 == *cube),
                        _ => false,
                    };
                    commands.spawn(Readback::texture(cube.clone())).observe(
                        move |event: On<ReadbackComplete>, mut commands: Commands| {
                            commands.entity(event.entity).despawn();
                            let path = crate::settings::data_dir()
                                .join("graphics")
                                .join(format!("water-probe-{i}.png"));
                            match crate::car_reflections::save_cube_strip(&event.data, SIZE as usize, &path) {
                                Ok(()) => {
                                    println!("water_probe dump={}", path.display());
                                    if raw {
                                        let raw_path = path.with_extension("rgba16f");
                                        match std::fs::write(&raw_path, &event.data) {
                                            Ok(()) => println!("scenery_cheap raw={}", raw_path.display()),
                                            Err(error) => eprintln!("scenery_cheap raw_dump=failed {error}"),
                                        }
                                    }
                                }
                                Err(error) => eprintln!("water_probe dump=failed {error}"),
                            }
                        },
                    );
                }
            }
        }
    }
}

// The sky texture itself can include a narrow strip of painted landscape
// (Donington starts one row above the equator). Leave the lower hemisphere
// and a two-texel guard at the initial fill, the original's clear colour. Cube face 2 points up.
fn copy_height(sky_only: bool, face: usize) -> u32 {
    match (sky_only, face) {
        (false, _) | (true, 2) => SIZE,
        (true, 3) => 0,
        (true, _) => SIZE / 2 - 2,
    }
}

/// The frame's faces into their cubes, after every camera has drawn.
fn copy_faces(
    probes: Option<Res<Probes>>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    (cache, mips): (Res<PipelineCache>, Option<Res<crate::cube_mips::CubeMips>>),
) {
    let Some(probes) = probes.filter(|p| p.active) else {
        return;
    };
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor {
        label: Some("water probe faces"),
    });
    for (cube, faces) in probes.cubes.iter().zip(&probes.faces) {
        let Some(target) = images.get(cube) else {
            return;
        };
        for (face, source) in faces.iter().enumerate() {
            let Some(source) = images.get(source) else {
                // Drop the unsubmitted encoder: one ready face must not
                // count as publication of a complete set of cubes.
                return;
            };
            let height = copy_height(probes.static_sky.as_ref() == Some(cube), face);
            if height == 0 {
                continue;
            }
            let mut destination = target.texture.as_image_copy();
            destination.origin.z = face as u32;
            encoder.copy_texture_to_texture(
                source.texture.as_image_copy(),
                destination,
                Extent3d { width: SIZE, height, depth_or_array_layers: 1 },
            );
        }
        if target.texture.mip_level_count() > 1
            && !mips.as_ref().is_some_and(|mips| mips.draw(&cache, &device, &mut encoder, target))
        {
            // Not a complete cube until its smaller levels are drawn too.
            return;
        }
    }
    queue.submit([encoder.finish()]);
    probes.copies.fetch_add(1, Ordering::AcqRel);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_faces_draw_cards_faced_to_their_centre_and_no_other_tree() {
        use crate::source_trees::{FacingSource, NoEnvPass, ShadowTwin, TwinOf};
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>().add_systems(PostUpdate, env_pass_trees);
        let source = crate::source_trees::census_tests::card_quad();
        let world = Mat4::from_translation(Vec3::new(120., 0., 40.));
        let facing = FacingSource::from_mesh("trees/card/x2", &source).unwrap().placed(world);
        let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(source.clone());
        let material = MeshMaterial3d::<StandardMaterial>(Handle::default());
        let card = app.world_mut().spawn((facing, Mesh3d(mesh), Transform::from_matrix(world), material)).id();
        let full = app.world_mut().spawn((NoEnvPass, Transform::IDENTITY)).id();
        let wall = app.world_mut().spawn(Transform::IDENTITY).id();
        let centre = Vec3::new(-30., 4., 10.);
        let face = app.world_mut().spawn((Face, GlobalTransform::from_translation(centre), VisibleEntities::default())).id();
        let fill = |app: &mut App| {
            let mut list = vec![card, full, wall];
            list.sort_unstable();
            *app.world_mut().get_mut::<VisibleEntities>(face).unwrap().get_mut(std::any::TypeId::of::<Mesh3d>()) = list;
        };
        let list = |app: &App| app.world().get::<VisibleEntities>(face).unwrap().get(std::any::TypeId::of::<Mesh3d>()).to_vec();
        // First frame: the full tree is dropped, the card's twin is made.
        fill(&mut app);
        app.update();
        let mut kept = vec![card, wall];
        kept.sort_unstable();
        assert_eq!(list(&app), kept);
        let twin = app.world_mut().query_filtered::<Entity, With<TwinOf>>().single(app.world()).unwrap();
        assert!(app.world().get::<ShadowTwin>(card).is_none());
        assert_eq!(app.world().get::<RenderLayers>(twin), Some(&crate::car_batch::hidden_layer()));
        app.world_mut().entity_mut(twin).insert(ViewVisibility::default());
        // Next frames: the twin draws in the card's place, faced to the centre.
        fill(&mut app);
        app.update();
        let mut drawn = vec![twin, wall];
        drawn.sort_unstable();
        assert_eq!(list(&app), drawn);
        assert!(app.world().get::<ViewVisibility>(twin).unwrap().get());
        let handle = app.world().get::<Mesh3d>(twin).unwrap().0.clone();
        let facing = FacingSource::from_mesh("trees/card/x2", &source).unwrap().placed(world);
        let expected = crate::source_trees::eye_faced(&facing, &source, centre);
        assert_eq!(
            app.world().resource::<Assets<Mesh>>().get(&handle).unwrap().attribute(Mesh::ATTRIBUTE_POSITION).map(|a| format!("{a:?}")),
            expected.attribute(Mesh::ATTRIBUTE_POSITION).map(|a| format!("{a:?}")),
        );
        // The twins go with the faces.
        app.world_mut().entity_mut(face).despawn();
        app.update();
        assert!(app.world().get_entity(twin).is_err());
    }

    #[test]
    fn static_sky_keeps_only_upward_rays_and_full_scene_cubes_keep_all_faces() {
        for face in 0..6 {
            assert_eq!(copy_height(false, face), SIZE);
            let rows = copy_height(true, face);
            for row in 0..rows {
                let v = (row as f32 + 0.5) / SIZE as f32;
                assert!(crate::car_reflections::direction(face, 0.5, v).y > 0.);
            }
            assert_eq!(rows, [62, 62, 128, 0, 62, 62][face]);
        }
    }

    #[test]
    fn the_waters_cube_keeps_the_sky_and_the_city_and_no_ground() {
        let mut app = App::new();
        app.add_systems(PostUpdate, filter_water_faces);
        let ground = MeshMaterial3d::<crate::track_surface::SurfaceMaterial>(Handle::default());
        let bed = app.world_mut().spawn(ground).id();
        let line = app.world_mut().spawn(RouteProbeDecal).id();
        let other_sky = app.world_mut().spawn(crate::sky::SceneryProbeDome).id();
        let copy = app.world_mut().spawn(SceneryOrnament).id();
        let house = app.world_mut().spawn_empty().id();
        let mut all = vec![bed, line, other_sky, copy, house];
        all.sort_unstable();
        let face = app.world_mut().spawn((WaterFace, VisibleEntities::default())).id();
        *app.world_mut().get_mut::<VisibleEntities>(face).unwrap().get_mut(std::any::TypeId::of::<Mesh3d>()) = all;
        app.update();
        let seen = app.world().get::<VisibleEntities>(face).unwrap().get(std::any::TypeId::of::<Mesh3d>()).to_vec();
        let mut kept = vec![copy, house];
        kept.sort_unstable();
        assert_eq!(seen, kept);
    }

    #[test]
    fn the_clear_fill_is_grey_in_half_floats() {
        assert_eq!(half_bits(CLEAR), 0x3266);
        assert_eq!(half_bits(1.), 0x3C00);
    }
}
