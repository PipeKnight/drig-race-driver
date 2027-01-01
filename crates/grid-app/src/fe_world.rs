//! A front-end 3D world (docs/FRONT_END_FLOW.md §2): the drawn meshes below
//! one node of a front-end PSSG package, seen through one of the package's
//! target cameras as its animation channels move it. The loading screen
//! uses it for `loading_root` and `load_cam`; any other front-end world
//! (another root, camera or lighting group) goes through the same [`Spec`].
//!
//! - Surfaces: the original draws this world with the `pregarage` mapping of
//!   `fe_shadersetup.xml`, so `fe3d_tracksurface` becomes
//!   `feir3d_tracksurface` [D; that the loading world takes this mapping: V,
//!   by the brightness in the original's pictures]. Its pixel program lights
//!   the texture with the group's ambient, its overhead light and the
//!   spotlight between `camera=lightsource` and `target=lightsource`
//!   (`fe_world.wgsl`, [`Surface`], [`lights`]); the letters and boards in
//!   the world get the same lights (`fe3d.rs`).
//! - Camera: `camera=NAME` looks at `target=NAME` (the saved matrix's view
//!   axis points at the target, roll free [D]); both follow their
//!   `Translation` channels from the world's start (held before the first
//!   key and after the last); vertical field of view `FOV` [I, as the OSD
//!   camera]. On top, the camera noise of the world's `camera_tweaks`
//!   block orbits it slowly about its target ([`crate::camera_noise`]), and
//!   the pad's right stick turns it a little further on its block's spring
//!   ([`crate::camera_spring`]; spring after noise [I]).
//! - Instances: a node `kind/glyph=instance` draws the glyph `<glyph>_root`
//!   below its transform (`grid_formats::osd_glyph`, F787), except a
//!   `screen/` instance: that is a front-end screen's panel, which its screen
//!   shows while it is active (`ScreenLoadingStats` looks up `loading_stats`
//!   by name [D]), not part of the world [I]. `loading_root` places 16 of
//!   them (2434 meshes, mostly the `fe3d_generic` family); none is drawn here.
use bevy::{
    asset::{RenderAssetUsages, uuid_handle},
    core_pipeline::tonemapping::Tonemapping,
    mesh::MeshVertexBufferLayoutRef,
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError},
    shader::ShaderRef,
};
use grid_formats::osd;
use grid_formats::osd_glyph::{self, Placed};
use std::collections::HashMap;
use std::path::Path;

/// One front-end world: where it is and how it is lit.
pub struct Spec<'a> {
    /// The PSSG package (the `FE::DatabaseHandler` "database"), relative
    /// to the install root.
    pub package: &'a str,
    /// The package loaded beside it as its "bundle"
    /// (`system/render_persistent_data.xml`): the database's textures are
    /// 4 × 4 stubs, the bundle holds the full ones under the same ids [D].
    /// A texture the bundle lacks keeps the database's copy.
    pub bundle: &'a str,
    /// The node whose descendants are drawn.
    pub root: &'a str,
    /// `NAME` of `camera=NAME` and `target=NAME`.
    pub camera: &'a str,
    /// The `fe_paramcontrol.xml` parameter group that lights it.
    pub lights: &'a str,
    /// The group's zone the world is seen in, whose values replace the
    /// group's own.
    pub zone: Option<&'a str>,
    /// The bundle's cubemap that the letters and boards in it reflect.
    pub reflection: &'a str,
    /// The `frontend/persistentdatarender.xml` `<camera_tweaks>` block
    /// whose `noise_tweaks` move its camera.
    pub tweaks: &'a str,
}

/// The loading screen's world [D fePersistentDatabase.pssg, b_persistent.pssg,
/// fe_paramcontrol.xml]. Its stats screen sits in `l_zone_loading_stats`,
/// zone 9 [D flow.bin, states.bin]; the career pages before it have zones of
/// their own ([`zone_views`]). The cube is the renderer's default one,
/// `reflection_load.dds` (loaded by 0x4E2750, chosen by 0x4DCFA0 outside the
/// garage and track modes) [D].
pub const LOADING: Spec<'static> = Spec {
    package: "frontend/fePersistentDatabase.pssg",
    bundle: "frontend/b_persistent.pssg",
    root: "loading_root",
    camera: "load_cam",
    lights: "loading",
    zone: Some("zone_09"),
    reflection: "reflection_load.dds",
    tweaks: "loading",
};

/// The front end's camera styles and tweaks.
const RENDER: &str = "frontend/persistentdatarender.xml";

const SHADER: Handle<Shader> = uuid_handle!("3d1c6f0a-8b52-4e7d-9a41-5f2e0c7b9d18");

/// A `feir3d_tracksurface` surface (`fe_world.wgsl`).
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct Surface {
    #[texture(0)]
    #[sampler(1)]
    diffuse: Handle<Image>,
    #[uniform(2)]
    params: SurfaceParams,
    /// The maps of the spotlight's shadows (`fe_shadow.rs`).
    #[texture(3, filterable = false)]
    pub(crate) shadow: Handle<Image>,
}

/// The pixel program's constants, as `fe_world.wgsl` names them.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct SurfaceParams {
    colour: Vec4,
    ambient: Vec4,
    overhead_dir: Vec4,
    overhead: Vec4,
    spot_place: Vec4,
    spot_toward: Vec4,
    spot_light: Vec4,
}

impl SurfaceParams {
    fn new(material: &osd::Material, light: &crate::fe3d::Constants) -> Self {
        let value = |name: &str, default: f32| material.floats(name).and_then(|v| v.first().copied()).unwrap_or(default);
        let colour = material.floats("DiffuseColour").filter(|c| c.len() >= 3).map_or(Vec3::ONE, |c| Vec3::new(c[0], c[1], c[2]));
        SurfaceParams {
            colour: colour.extend(value("Alpha", 1.)),
            ambient: light.ambient.truncate().extend(value("Emmisive", 0.)),
            overhead_dir: light.d3dir.truncate().extend(value("SpecularPow", 1.)),
            overhead: light.d3col.truncate().extend(value("SpecularLevel", 0.) * light.d1colss.w),
            spot_place: light.spot_place,
            spot_toward: light.spot_toward,
            spot_light: light.spot_light,
        }
    }
}

impl Material for Surface {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// A position over time: three curves in the parent's space.
pub(crate) struct Path3 {
    curves: Option<[osd::Curve; 3]>,
    rest: Vec3,
    parent: Mat4,
}

impl Path3 {
    /// A place that does not move.
    pub(crate) fn fixed(at: Vec3) -> Self {
        Self { curves: None, rest: at, parent: Mat4::IDENTITY }
    }

    pub(crate) fn at(&self, t: f32) -> Vec3 {
        let local = match &self.curves {
            Some([x, y, z]) => Vec3::new(x.sample(t), y.sample(t), z.sample(t)),
            None => self.rest,
        };
        self.parent.transform_point3(local)
    }
}

/// How long the noise takes to fade for a page's own view: as long as the
/// camera's way there [V: half a second].
const CALM: f32 = 0.5;

/// The world's camera and its paths.
#[derive(Component)]
pub struct WorldCamera {
    eye: Path3,
    target: Path3,
    noise: Option<crate::camera_noise::CameraNoise>,
    spring: Option<crate::camera_spring::CameraSpring>,
    /// A page's own view in place of the world's: the eye and the target.
    pub(crate) aim: Option<[Vec3; 2]>,
    /// A page's `camera_shake`: how far the target is off its place now.
    pub(crate) shake: Vec3,
    /// How far the noise is faded out for a page's own view, 0 to 1.
    calm: f32,
    /// The moves to other zones' cameras, and when each began.
    moves: Vec<(ZoneView, f32)>,
}

impl WorldCamera {
    /// Where the camera is and what it looks at now, without its noise.
    pub(crate) fn looks(&self, t: f32) -> [Vec3; 2] {
        self.aim.unwrap_or_else(|| self.place(t))
    }

    /// The camera's transform `t` seconds into the world.
    pub fn transform(&self, t: f32) -> Transform {
        let [eye, target] = self.place(t);
        Transform::from_translation(eye).looking_at(target, Vec3::Y)
    }

    /// Starts the move to another zone's camera, `t` seconds in.
    pub(crate) fn go(&mut self, view: ZoneView, t: f32) {
        self.moves.push((view, t));
    }

    /// Where the camera stands and looks `t` seconds in: each move blends
    /// from the place before it, eased by its style's clock.
    fn place(&self, t: f32) -> [Vec3; 2] {
        self.moves.iter().fold([self.eye.at(t), self.target.at(t)], |[eye, target], (to, started)| {
            let weight = if to.clock.duration == 0. { 1. } else { to.clock.progress((t - started) / to.clock.duration) };
            [eye.lerp(to.eye.at(t), weight), target.lerp(to.target.at(t), weight)]
        })
    }

    /// The transform `t` seconds in, `dt` after the last call, with the
    /// noise orbit on the path's place and then the spring's orbit for the
    /// stick `[Right − Left, Up − Down]` of this frame.
    pub fn advance(&mut self, t: f32, dt: f32, stick: [f32; 2]) -> Transform {
        let [mut eye, mut target] = self.looks(t);
        target += self.shake;
        if let Some(noise) = &mut self.noise {
            // A page's own camera stands still: three recordings of the
            // reputation page keep it within 0.2 degrees for 6 s [V].
            let way = if self.aim.is_some() { dt } else { -dt } / CALM;
            self.calm = (self.calm + way).clamp(0., 1.);
            let left = crate::camera_noise::fade(self.calm);
            let (pitch, yaw) = noise.angles(dt);
            eye = crate::camera_noise::orbit(eye, target, Vec3::Y, pitch * left, yaw * left);
        }
        if let Some(spring) = &mut self.spring {
            spring.input(stick);
            let (pitch, yaw) = spring.angles(dt);
            eye = crate::camera_noise::orbit(eye, target, Vec3::Y, pitch, yaw);
        }
        Transform::from_translation(eye).looking_at(target, Vec3::Y)
    }
}

/// What a front-end zone's event does to its world: the camera it goes to
/// and the light it asks for.
pub(crate) struct ZoneView {
    pub(crate) camera: String,
    eye: Path3,
    target: Path3,
    /// The clock of the `setcamera` cue's style.
    clock: osd::Clock,
    pub(crate) light: crate::fe3d::ZoneCue,
}

#[cfg(test)]
impl ZoneView {
    /// Where its camera stands and what it looks at `t` seconds in.
    pub(crate) fn looks(&self, t: f32) -> [Vec3; 2] {
        [self.eye.at(t), self.target.at(t)]
    }
}

/// The views of the pages a front-end world shows one after another, by
/// their zones; `None` where a page keeps the zone of the one before. The
/// first zone's event is `enter_NN`, a change's `zone_AA_BB` (the zone
/// states' entry 0x586CF0) [D].
pub(crate) fn zone_views(
    install_root: &Path,
    scene: &osd::Scene<'_>,
    database: &grid_formats::pssg::Tree<'_>,
    root: &str,
    zones: &[u8],
) -> Result<Vec<Option<ZoneView>>, String> {
    if zones.is_empty() {
        return Ok(Vec::new());
    }
    let render = grid_formats::game_fs::read(install_root.join(RENDER)).map_err(|e| format!("{RENDER}: {e}"))?;
    let styles = crate::garage_world::styles(&String::from_utf8_lossy(&render)).map_err(|e| format!("{RENDER}: {e}"))?;
    let root = scene.node(root).ok_or(format!("no {root}"))?;
    let animations = scene.root_animations(database, root).map_err(|error| error.to_string())?;
    let view = |name: String| -> Result<ZoneView, String> {
        let event = animations.iter().find_map(|a| a.event(&name)).ok_or(format!("no event {name}"))?;
        let light = crate::fe3d::ZoneCue::of_event(event).pop().ok_or(format!("{name}: no material zone"))?;
        let (_, cues, _) = event.sample(0., f32::INFINITY);
        let cue = cues.into_iter().find(|c| c.name == "setcamera").ok_or(format!("{name}: no setcamera"))?;
        let camera = cue.attribute("camera").ok_or(format!("{name}: no camera"))?;
        let style = cue.attribute("style").unwrap_or("default");
        let node = |kind| scene.node_in(root, &format!("{kind}={camera}")).ok_or(format!("{name}: no {kind}={camera}"));
        Ok(ZoneView {
            camera: camera.to_owned(),
            eye: path(scene, &animations, node("camera")?),
            target: path(scene, &animations, node("target")?),
            clock: *styles.get(style).ok_or(format!("{name}: no camera style {style}"))?,
            light,
        })
    };
    let mut from = None;
    zones
        .iter()
        .map(|&zone| match from.replace(zone) {
            Some(from) if from == zone => Ok(None),
            Some(from) => view(format!("zone_{from:02}_{zone:02}")).map(Some),
            None => view(format!("enter_{zone:02}")).map(Some),
        })
        .collect()
}

/// The matrix of a saved row-vector array.
fn mat(m: &[f32; 16]) -> Mat4 {
    Mat4::from_cols_array(m)
}

/// The `Translation` channel of the node in its root's animation set.
fn translation(animations: &[&osd::Animation], node: &osd::Node) -> Option<[osd::Curve; 3]> {
    animations.iter().flat_map(|a| &a.channels).find_map(|c| {
        (crate::results_art::targets(c, node) && c.semantic == osd::Semantic::Translation && c.components.len() == 3)
            .then(|| [c.components[0].clone(), c.components[1].clone(), c.components[2].clone()])
    })
}

pub(crate) fn path(scene: &osd::Scene<'_>, animations: &[&osd::Animation], node: usize) -> Path3 {
    let n = &scene.nodes[node];
    path_below(n, animations, n.parent.map_or(Mat4::IDENTITY, |p| mat(&scene.world(p))))
}

/// The path of a node that stands somewhere else than in its file.
pub(crate) fn path_below(n: &osd::Node, animations: &[&osd::Animation], parent: Mat4) -> Path3 {
    Path3 {
        curves: translation(animations, n),
        rest: Vec3::new(n.local[12], n.local[13], n.local[14]),
        parent,
    }
}

/// The world's lights: its group and zone, with the spotlight where the
/// scene has its two nodes. The original opens the loading world, like the
/// garages, at 1:100 (0x4CD600 passes 0.01 to 0x4A7B70) [V], but not the
/// spotlight's place and reach [O]; the port draws the world in the scene's
/// own units, and `fe_spot.wgsl` scales the lit places.
pub(crate) fn lights(scene: &osd::Scene<'_>, params: &str, spec: &Spec) -> Option<crate::fe3d::Lights> {
    let mut lights = crate::fe3d::Lights::read(params, spec.lights, spec.zone)?;
    let root = scene.node(spec.root);
    let place = |id: &str| {
        let node = scene.node_in(root?, id)?;
        Some(mat(&scene.world(node)).transform_point3(Vec3::ZERO))
    };
    lights.spot.place = place("camera=lightsource").zip(place("target=lightsource")).map(<[Vec3; 2]>::from);
    Some(lights)
}

/// Whether an instance node belongs to a front-end screen (`screen/…=…`).
fn is_screen(id: &str) -> bool {
    osd_glyph::instance_glyph(id).is_some() && id.starts_with("screen/")
}

/// The nodes of the world below `root` (the root excluded), each instance's
/// glyph grafted in except a screen's; returns them and the number of
/// screen instances left out.
pub fn drawn(scene: &osd::Scene<'_>, root: usize) -> (Vec<Placed>, usize) {
    let mut screens = 0;
    // A graft follows its instance directly (the instance is a leaf), so the
    // last depth-0 node owns every deeper one.
    let mut skip = false;
    let nodes = osd_glyph::expand(&[scene], 0, root)
        .into_iter()
        .skip(1)
        .filter(|p| {
            if p.depth == 0 {
                skip = is_screen(&scene.nodes[p.node].id);
                screens += usize::from(skip);
                true
            } else {
                !skip
            }
        })
        .collect();
    (nodes, screens)
}

/// Parsed data shared by a front-end world and the screens it places.
pub struct WorldAssets<'a> {
    pub scene: osd::Scene<'a>,
    pub bundle: grid_formats::pssg::Tree<'a>,
    pub params: &'a str,
}

/// The reflection cube of the loading world, as `fe3d` reads it: raw texels.
/// Every material needs one, whether its shader reads it or not: a flat picture
/// in its place is an error that ends the game.
pub(crate) fn reflection(bundle: &grid_formats::pssg::Tree<'_>) -> Result<Image, String> {
    let cubes = osd::read_cubemaps(bundle).map_err(|e| format!("{}: {e}", LOADING.bundle))?;
    let cube = cubes.iter().find(|c| c.id == LOADING.reflection).ok_or(format!("{}: no {}", LOADING.bundle, LOADING.reflection))?;
    let mut cube = crate::osd_scene::cube(cube);
    cube.texture_descriptor.format = bevy::render::render_resource::TextureFormat::Rgba8Unorm;
    Ok(cube)
}

/// Spawns the world and its camera; returns the camera (for the UI over it).
pub fn install(
    app: &mut App,
    install_root: &Path,
    spec: &Spec,
    assets: &WorldAssets<'_>,
    database: &grid_formats::pssg::Tree<'_>,
    shadows: bool,
) -> Result<Entity, String> {
    let WorldAssets { scene, bundle, params } = assets;
    let light = lights(scene, params, spec).ok_or_else(|| format!("no {} lights", spec.lights))?.constants(None, None, 0.);
    let root = scene.node(spec.root).ok_or(format!("no {}", spec.root))?;
    let (nodes, screens) = drawn(scene, root);
    let animations = scene.root_animations(database, root).map_err(|error| error.to_string())?;
    let camera_id = format!("camera={}", spec.camera);
    let camera_node = scene.node_in(root, &camera_id).ok_or(format!("no {camera_id} in {}", spec.root))?;
    let camera = scene
        .cameras
        .iter()
        .find(|c| c.node == camera_node)
        .ok_or(format!("no perspective camera {camera_id}"))?;
    let target = scene
        .node_in(root, &format!("target={}", spec.camera))
        .ok_or(format!("no target={} in {}", spec.camera, spec.root))?;
    let render_bytes = grid_formats::game_fs::read(install_root.join(RENDER)).map_err(|e| format!("{RENDER}: {e}"))?;
    let render = String::from_utf8_lossy(&render_bytes);
    let tweaks = crate::camera_noise::Tweaks::read(&render, spec.tweaks).ok_or(format!("no {} camera tweaks", spec.tweaks))?;
    let spring = crate::camera_spring::Tweaks::read(&render, spec.tweaks).ok_or(format!("no {} spring tweaks", spec.tweaks))?;
    let world_camera = WorldCamera {
        eye: path(scene, &animations, camera.node),
        target: path(scene, &animations, target),
        noise: Some(crate::camera_noise::CameraNoise::new(tweaks)),
        spring: Some(crate::camera_spring::CameraSpring::new(spring)),
        aim: None,
        shake: Vec3::ZERO,
        calm: 0.,
        moves: Vec::new(),
    };
    let start = world_camera.transform(0.);
    let projection = Projection::Perspective(PerspectiveProjection {
        fov: camera.fov_degrees.to_radians(),
        near: camera.near.max(0.1),
        far: camera.far,
        ..default()
    });

    if !app.is_plugin_added::<MaterialPlugin<Surface>>() {
        app.add_plugins(MaterialPlugin::<Surface>::default());
    }
    let world = app.world_mut();
    world
        .resource_mut::<Assets<Shader>>()
        .insert(SHADER.id(), Shader::from_wgsl(concat!(include_str!("fe_world.wgsl"), include_str!("fe_spot.wgsl")), "grid_fe_world.wgsl"))
        .map_err(|e| e.to_string())?;
    let mut textures = HashMap::new();
    let mut materials = HashMap::new();
    let mut parts = Vec::new();
    let mut grafted = 0;
    for placed in &nodes {
        let Some(render) = scene.nodes[placed.node].render.as_ref() else {
            continue;
        };
        grafted += usize::from(placed.depth > 0);
        let m = &scene.materials[render.material];
        let material = match materials.get(&render.material) {
            Some(h) => Handle::clone(h),
            None => {
                let name = m.texture("TDiffuseMap").or_else(|| m.texture("DiffuseMap"));
                let texture = match name {
                    Some(name) if !textures.contains_key(name) => {
                        let full = grid_formats::texture::read_named(bundle, &[name.as_bytes()])
                            .map_err(|e| format!("{}: {name}: {e}", spec.bundle))?;
                        let stub = scene.textures.iter().zip(&scene.wraps).find(|(t, _)| t.id == name.as_bytes());
                        // The bundle's copy, with the database node's addressing.
                        let found = match (full.first(), stub) {
                            (Some(t), stub) => {
                                let wrap = match stub {
                                    Some((_, &wrap)) => wrap,
                                    None => grid_formats::texture::wrap(bundle, t.id)
                                        .unwrap_or([grid_formats::texture::Wrap::Repeat; 2]),
                                };
                                Some((t.validated_dds().0, wrap))
                            }
                            (None, stub) => stub.map(|(t, &wrap)| (t.validated_dds().0, wrap)),
                        };
                        let image = match found {
                            Some((dds, wrap)) => {
                                let image = crate::texture_upload::image_ui(
                                    &dds,
                                    crate::osd_scene::sampler(wrap),
                                    RenderAssetUsages::RENDER_WORLD,
                                )
                                .map_err(|e| format!("{name}: {e}"))?;
                                Some(world.resource_mut::<Assets<Image>>().add(image))
                            }
                            None => None,
                        };
                        textures.insert(name.to_owned(), image.clone());
                        image
                    }
                    Some(name) => textures[name].clone(),
                    None => None,
                };
                let handle = world.resource_mut::<Assets<Surface>>().add(Surface {
                    // No texture: white (the default image).
                    diffuse: texture.unwrap_or_default(),
                    params: SurfaceParams::new(m, &light),
                    shadow: Handle::default(),
                });
                materials.insert(render.material, handle.clone());
                handle
            }
        };
        let mesh = world.resource_mut::<Assets<Mesh>>().add(crate::osd_scene::mesh(&render.mesh));
        parts.push((Mesh3d(mesh), MeshMaterial3d(material), Transform::from_matrix(mat(&placed.world))));
    }
    println!(
        "fe_world root={} parts={} grafted={grafted} screens_left={screens} materials={} textures={} spotlight={} camera={} fov={:.1}",
        spec.root,
        parts.len(),
        materials.len(),
        textures.len(),
        light.spot_light.w > 0.,
        spec.camera,
        camera.fov_degrees
    );
    world.spawn_batch(parts);
    let entity = world
        .spawn((Camera3d::default(), projection, start, Tonemapping::None, world_camera))
        .id();
    app.add_systems(Update, follow);
    if shadows {
        crate::fe3d::plugin(app);
        crate::fe_shadow::install(app, &light)?;
    }
    Ok(entity)
}

/// Moves the camera along its paths by the app's clock (each loading screen
/// is a new app, so the world starts at zero), turned by the Fe View Tweak
/// stick when the app reads input.
pub(crate) fn follow(
    time: Res<Time>,
    actions: Option<Res<crate::input::Actions>>,
    mut cameras: Query<(&mut WorldCamera, &mut Transform)>,
) {
    let stick = actions.map_or([0.; 2], |a| a.fe_view_tweak());
    for (mut camera, mut transform) in &mut cameras {
        *transform = camera.advance(time.elapsed_secs(), time.delta_secs(), stick);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn garage_camera_paths_follow_the_active_root() {
        let install = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for file in ["feNonPersistentDatabase.pssg", "fe_DLC_0.pssg"] {
            let bytes = grid_formats::game_fs::read(install.join("frontend").join(file)).unwrap();
            let tree = grid_formats::pssg::read_tree(&bytes).unwrap();
            let scene = osd::read_scene(&tree).unwrap();
            for room in 1..=3 {
                let root = scene.node(&format!("garage_{room:02}_root")).unwrap();
                let animations = scene.root_animations(&tree, root).unwrap();
                let animation = animations[0];
                for (event, src, dst) in [("zone_01_02", "01", "02"), ("zone_02_01", "02", "01")] {
                    let event = animation.event(event).unwrap();
                    let (from, cues, _) = event.sample(animation.default_frame, 0.);
                    let camera = cues[0].attribute("camera").unwrap();
                    let half = event.at(animation.default_frame, 0.5).0;
                    let to = event.at(animation.default_frame, event.seconds(animation.default_frame)).0;
                    for kind in ["camera", "target"] {
                        let node = scene.node_in(root, &format!("{kind}={camera}")).unwrap();
                        let path = path(&scene, &animations, node);
                        let saved = |zone| {
                            let node = scene.node_in(root, &format!("{kind}=zone_{zone}")).unwrap();
                            mat(&scene.world(node)).transform_point3(Vec3::ZERO)
                        };
                        assert!(path.at(from).abs_diff_eq(saved(src), 0.001), "{file}: room {room} {kind} start");
                        assert!(path.at(to).abs_diff_eq(saved(dst), 0.001), "{file}: room {room} {kind} end");
                        assert!(path.at(half).distance(saved(src)) > 1., "{file}: room {room} {kind} midpoint");
                    }
                }
            }
        }
    }

    fn node(id: &str, parent: Option<usize>, x: f32) -> osd::Node {
        let mut local = Mat4::IDENTITY.to_cols_array();
        local[12] = x;
        osd::Node { id: id.into(), parent, local, bounds: [0.; 6], render: None, text: None }
    }

    #[test]
    fn worlds_graft_instances_but_leave_screens_to_their_screens() {
        let scene = osd::Scene {
            textures: vec![],
            wraps: vec![],
            cubemaps: vec![],
            materials: vec![],
            nodes: vec![
                node("world_root", None, 0.),
                node("null=floor", Some(0), 1.),
                node("object/cone=a", Some(0), 10.),
                node("screen/panel=p", Some(0), 20.),
                node("null=sky", Some(0), 30.),
                node("cone_root", None, 500.),
                node("mesh=cone", Some(5), 2.),
                node("panel_root", None, 0.),
                node("text=1", Some(7), 3.),
            ],
            camera: None,
            cameras: vec![],
            animations: vec![],
        };
        let (nodes, screens) = drawn(&scene, 0);
        let got: Vec<(&str, f32, usize)> =
            nodes.iter().map(|p| (scene.nodes[p.node].id.as_str(), p.world[12], p.depth)).collect();
        assert_eq!(
            got,
            [("null=floor", 1., 0), ("object/cone=a", 10., 0), ("mesh=cone", 12., 1), ("screen/panel=p", 20., 0), ("null=sky", 30., 0)]
        );
        assert_eq!(screens, 1);
    }

    /// The interactive path: a key bound to Fe View Tweak Right, sampled by
    /// the input systems each frame, turns the camera through `follow`, and
    /// the spring brings it back after release (F820).
    #[test]
    fn the_view_tweak_stick_turns_the_camera_and_lets_it_return() {
        use crate::input::{Action, ActionMap, Actions, Calibration, Pads, Source};
        let mut map = ActionMap::default();
        map.bind(Action::FeViewTweakRight, Source::Key(KeyCode::KeyL), Calibration::default());
        let mut app = App::new();
        app.init_resource::<Time>().init_resource::<ButtonInput<KeyCode>>();
        crate::input::install(&mut app, Actions::new(map, Pads::Off));
        app.add_systems(Update, follow);
        let fixed = |rest| Path3 { curves: None, rest, parent: Mat4::IDENTITY };
        let loading = crate::camera_spring::Tweaks {
            centering_tension: 1.,
            centering_damping: 2.,
            user_tension: 5.,
            user_damping: 1.,
            threshold: [0.1; 2],
            limit: [0.35; 2],
            final_scale: [0.25; 2],
            dampen: 0.5,
        };
        let camera = WorldCamera {
            eye: fixed(Vec3::new(0., 0., 10.)),
            target: fixed(Vec3::ZERO),
            noise: None,
            spring: Some(crate::camera_spring::CameraSpring::new(loading)),
            aim: None,
            shake: Vec3::ZERO,
            calm: 0.,
            moves: Vec::new(),
        };
        let entity = app.world_mut().spawn((camera, Transform::default())).id();
        let run = |app: &mut App, held: bool, frames: usize| {
            for _ in 0..frames {
                let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
                if held {
                    keys.press(KeyCode::KeyL);
                } else {
                    keys.release(KeyCode::KeyL);
                }
                app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_micros(16_667));
                app.update();
            }
            app.world().get::<Transform>(entity).unwrap().translation
        };
        assert!(run(&mut app, false, 10).distance(Vec3::new(0., 0., 10.)) < 1e-5, "no input, no turn");
        // Held: yaw settles at 0.25 × 5/6 × −0.175 rad; a negative yaw turns
        // +Z towards −X, at the same distance and height.
        let held = run(&mut app, true, 60 * 20);
        let yaw = 0.25 * 5. / 6. * -0.175f32;
        assert!((held.x - 10. * yaw.sin()).abs() < 1e-3 && held.y.abs() < 1e-4, "{held:?}");
        assert!((held.length() - 10.).abs() < 1e-3);
        // Released: the centering spring takes it back.
        let back = run(&mut app, false, 60 * 20);
        assert!(back.x.abs() < 1e-2, "{back:?}");
    }

    /// A page's own camera stands still, even where it looks down and a sway
    /// would lean the picture; the world's sways before and after it.
    #[test]
    fn a_pages_own_camera_does_not_sway() {
        let (eye, target) = (Vec3::new(25.1, 68.4, 4.2), Vec3::new(25.15, 4.4, -7.5));
        let noise = crate::camera_noise::Tweaks { rotation: [0.1; 3], rate: 0.066 };
        let mut camera = WorldCamera {
            eye: Path3::fixed(eye),
            target: Path3::fixed(target),
            noise: Some(crate::camera_noise::CameraNoise::new(noise)),
            spring: None,
            aim: None,
            shake: Vec3::ZERO,
            calm: 0.,
            moves: Vec::new(),
        };
        let level = Transform::from_translation(eye).looking_at(target, Vec3::Y).rotation;
        let lean = |own: bool, camera: &mut WorldCamera| {
            camera.aim = own.then_some([eye, target]);
            let turns = (0..120).map(|i| camera.advance(i as f32 / 60., 1. / 60., [0.; 2]).rotation.angle_between(level));
            turns.collect::<Vec<_>>()
        };
        let world = lean(false, &mut camera);
        let page = lean(true, &mut camera);
        let after = lean(false, &mut camera);
        let most = |angles: &[f32]| angles.iter().copied().fold(0., f32::max);
        assert!(most(&world) > 0.01 && most(&after) > 0.01, "{} {}", most(&world), most(&after));
        assert!(most(&page[31..]) < 3e-3, "{page:?}");
        let jump = world.iter().chain(&page).chain(&after).collect::<Vec<_>>();
        assert!(jump.windows(2).all(|w| (w[0] - w[1]).abs() < 0.06), "no jump");
    }

    /// The loading world from the install: its six drawn meshes and the
    /// camera's saved start looking at its target.
    #[test]
    #[ignore = "needs the GRID install (GRID_GAME_ROOT)"]
    fn the_loading_world_reads_from_the_install() {
        let root = std::env::var("GRID_GAME_ROOT").expect("GRID_GAME_ROOT");
        let bytes = grid_formats::game_fs::read(Path::new(&root).join(LOADING.package)).unwrap();
        let tree = grid_formats::pssg::read_tree(&bytes).unwrap();
        let scene = osd::read_scene(&tree).unwrap();
        let world_root = scene.node(LOADING.root).unwrap();
        let animations = scene.root_animations(&tree, world_root).unwrap();
        let camera_node = scene.node_in(world_root, "camera=load_cam").unwrap();
        let cam = scene.cameras.iter().find(|c| c.node == camera_node).unwrap();
        assert!((cam.fov_degrees - 55.4).abs() < 0.1, "{}", cam.fov_degrees);
        let target = scene.node_in(world_root, "target=load_cam").unwrap();
        let mut camera = WorldCamera {
            eye: path(&scene, &animations, cam.node),
            target: path(&scene, &animations, target),
            noise: None,
            spring: None,
            aim: None,
            shake: Vec3::ZERO,
            calm: 0.,
            moves: Vec::new(),
        };
        // Before its first key (1 s) the camera holds its saved place; its
        // forward axis matches the saved matrix's -Z.
        let t = camera.transform(0.);
        // Six meshes of its own; the 16 screen panels it places stay with their screens.
        let (nodes, screens) = drawn(&scene, world_root);
        let meshes = nodes.iter().filter(|p| scene.nodes[p.node].render.is_some()).count();
        assert_eq!((meshes, screens), (6, 16));
        // Every drawn texture is a stub in the database and full in the bundle.
        let bundle_bytes = grid_formats::game_fs::read(Path::new(&root).join(LOADING.bundle)).unwrap();
        let bundle = grid_formats::pssg::read_tree(&bundle_bytes).unwrap();
        for name in ["extra_text.tga", "sky.tga", "tarmac_d.tga", "tarmac_logo.tga"] {
            let stub = scene.textures.iter().find(|t| t.id == name.as_bytes()).unwrap();
            let full = grid_formats::texture::read_named(&bundle, &[name.as_bytes()]).unwrap();
            assert_eq!((stub.width, full[0].width, full[0].height), (4, 512, 512), "{name}");
        }
        let saved = mat(&cam.world);
        assert!(t.translation.distance(saved.w_axis.truncate()) < 0.01);
        let forward = -saved.z_axis.truncate().normalize();
        assert!(t.forward().dot(forward) > 0.9999, "{:?} {forward:?}", t.forward());
        // It drifts to its last key by 18.333 s.
        assert!((camera.transform(30.).translation.x - -148.6768).abs() < 0.01);
        // The loading tweaks orbit it by at most about 0.1 rad about its
        // target, keeping the distance.
        let render = grid_formats::game_fs::read_to_string(Path::new(&root).join("frontend/persistentdatarender.xml")).unwrap();
        let tweaks = crate::camera_noise::Tweaks::read(&render, LOADING.tweaks).unwrap();
        assert_eq!((tweaks.rotation[0], tweaks.rate), (0.1, 0.066));
        camera.noise = Some(crate::camera_noise::CameraNoise::new(tweaks));
        let (eye, aim) = (camera.eye.at(30.), camera.target.at(30.));
        for _ in 0..600 {
            let moved = camera.advance(30., 0.05, [0.; 2]);
            assert!((moved.translation.distance(aim) - eye.distance(aim)).abs() < 0.01);
            assert!((moved.translation - aim).angle_between(eye - aim) < 0.2);
        }
        // The loading spring (F820): a held stick settles at 5/6 of the
        // halved, clamped input times final_scale 0.25.
        let spring = crate::camera_spring::Tweaks::read(&render, LOADING.tweaks).unwrap();
        assert_eq!((spring.user_tension, spring.limit, spring.final_scale, spring.dampen), (5., [0.35; 2], [0.25; 2], 0.5));
        // The tables are seen straight on (zone 4), the sponsors and the
        // facts from the loading camera: the pages' own events say so.
        let views = zone_views(Path::new(&root), &scene, &tree, LOADING.root, &[4, 4, 2, 9]).unwrap();
        let seen: Vec<_> = views.iter().map(|v| v.as_ref().map(|v| (v.camera.as_str(), v.light.zone.as_str(), v.clock.duration))).collect();
        assert_eq!(seen, [Some(("zone_04", "zone_04", 0.)), None, Some(("load_cam", "zone_02", 0.5)), Some(("load_cam", "zone_09", 0.5))]);
        let [straight, _, back, _] = <[_; 4]>::try_from(views).ok().unwrap();
        let mut camera = WorldCamera { noise: None, moves: vec![(straight.unwrap(), 0.)], ..camera };
        let level = camera.transform(5.);
        camera.go(back.unwrap(), 5.);
        assert_eq!(camera.transform(5.), level);
        let [half, end] = [5.25, 6.].map(|t| camera.transform(t).translation);
        assert!(end.distance(camera.eye.at(6.)) < 1e-3);
        assert!(half.distance((level.translation + camera.eye.at(5.25)) / 2.) < 1e-2, "{half:?}");
        // The reflection: the bundle's one cube, and zone 9's gamma and
        // scale over the group's box.
        let cubes = grid_formats::osd::read_cubemaps(&bundle).unwrap();
        let ids: Vec<_> = cubes.iter().map(|c| (c.id.as_str(), c.size)).collect();
        assert_eq!(ids, [(LOADING.reflection, 128)]);
        let params = grid_formats::game_fs::read_to_string(Path::new(&root).join("frontend/fe_paramcontrol.xml")).unwrap();
        // The spotlight stands behind the camera and reaches the whole
        // world but the sky, warmer than white.
        let lights = lights(&scene, &params, &LOADING).unwrap();
        assert!(lights.d1.locked && lights.d2.locked && lights.d3_locked);
        assert_eq!((lights.spot.falloff, lights.spot.intensity, lights.spot.size.round()), (150., 1.5, 3000.));
        let [from, to] = lights.spot.place.unwrap();
        assert!(from.distance(Vec3::new(-306.231, 201.382, 334.895)) < 0.01 && to.distance(Vec3::new(-34.518, -105.294, -25.375)) < 0.01);
        assert_eq!((lights.r_gamma, lights.r_scale), (1., 1.));
        assert!((lights.ambient - Vec3::new(5., 20., 36.)).length() < 1e-3, "zone 9 keeps the group's ambient");
        // Every drawn material has the program's Fresnel constants.
        for p in &nodes {
            if let Some(r) = &scene.nodes[p.node].render {
                let m = &scene.materials[r.material];
                let max = m.floats("FresnelMax").and_then(|v| v.first().copied());
                assert_eq!(max, Some(0.2), "{}", scene.nodes[p.node].id);
            }
        }
    }
}
