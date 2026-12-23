//! Quarter-resolution reflected scenery shared by wet roads and markings.
#[path = "road_reflection_filter.rs"]
mod filter;
#[path = "reflection_plane.rs"]
mod reflection_plane;

use super::TrackFilter;
use crate::material_slabs::Switch;
use crate::timeline_lighting::shared_uniform::{self, Shared, SharedSlot};
use bevy::{
    asset::{RenderAssetUsages, uuid_handle},
    camera::{
        CameraProjection, CameraUpdateSystems, MainPassResolutionOverride, RenderTarget,
        SubCameraView,
        primitives::Frustum,
        visibility::{RenderLayers, VisibilitySystems},
    },
    core_pipeline::tonemapping::Tonemapping,
    image::ImageSampler,
    light::NotShadowCaster,
    math::{Vec3A, primitives::ViewFrustum},
    prelude::*,
    render::{
        gpu_readback::{Readback, ReadbackComplete},
        render_resource::*,
        renderer::RenderDevice,
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
    transform::TransformSystems,
};
use grid_formats::{material, pssg, track_visibility};
use grid_tools::{environment::Environment, route::Route, time_of_day::Mode, track::Track};
use grid_world::rectangle_cull::Cache;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    error::Error,
    path::Path,
};

const SHADER: Handle<Shader> = uuid_handle!("539d0327-ac58-4762-a1a2-f1fe73638093");
const LAYER: usize = 47;
const NEAR: f32 = 0.4;
const FAR: f32 = 500.;
const CULL_DISTANCE: f32 = 200.;
const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

#[derive(Clone, Debug)]
struct PlanarProjection {
    fov: f32,
    size: Vec2,
}

impl CameraProjection for PlanarProjection {
    fn get_clip_from_view(&self) -> Mat4 {
        let height = 1. / (self.fov * 0.5).tan();
        let width = height * self.size.y / self.size.x;
        // Reflecting the physical view reverses handedness. A normal camera
        // basis plus a negative X projection preserves source screen X.
        // A half-pixel translation maps D3D9 integer centres to WGPU centres.
        Mat4::from_cols(
            Vec4::new(-width, 0., 0., 0.),
            Vec4::new(0., height, 0., 0.),
            Vec4::new(
                -1. / self.size.x,
                1. / self.size.y,
                NEAR / (FAR - NEAR),
                -1.,
            ),
            Vec4::new(0., 0., NEAR * FAR / (FAR - NEAR), 0.),
        )
    }

    fn get_clip_from_view_for_sub(&self, _: &SubCameraView) -> Mat4 {
        self.get_clip_from_view()
    }

    fn update(&mut self, width: f32, height: f32) {
        self.size = Vec2::new(width, height).max(Vec2::ONE);
    }

    fn far(&self) -> f32 {
        CULL_DISTANCE
    }

    fn get_frustum_corners(&self, near: f32, far: f32) -> [Vec3A; 8] {
        let matrix = self.get_clip_from_view().inverse();
        let corners = [
            Vec2::new(1., -1.),
            Vec2::ONE,
            Vec2::new(-1., 1.),
            Vec2::NEG_ONE,
        ];
        std::array::from_fn(|i| {
            let distance = if i < 4 { near.abs() } else { far.abs() }.max(NEAR);
            let depth = NEAR / (FAR - NEAR) * (FAR / distance - 1.);
            matrix.project_point3(corners[i % 4].extend(depth)).into()
        })
    }

    fn compute_frustum(&self, transform: &GlobalTransform) -> Frustum {
        let clip = self.get_clip_from_view() * transform.affine().inverse();
        Frustum(ViewFrustum::from_clip_from_world(&clip))
    }
}

fn mirrored(view: &Transform, plane: f32) -> Transform {
    let reflection = Vec3::new(1., -1., 1.);
    Transform::from_translation(view.translation * reflection + Vec3::Y * (2. * plane)).looking_to(
        view.forward().as_vec3() * reflection,
        view.up().as_vec3() * reflection,
    )
}

#[derive(Resource)]
struct Planar {
    raw: Handle<Image>,
    filtered: Handle<Image>,
    blur: filter::BlurLengths,
    reference_plane: Option<f32>,
    origin: f32,
    visibility: Option<track_visibility::Visibility>,
}

#[derive(Component)]
struct PlanarView;

#[derive(Component)]
struct CopyOf {
    source: Entity,
    placement: crate::ornament_lod::ReflectionPlacement,
}

// The pass far plane cuts along the reflected view axis. A large object
// can cross it even if its pivot and every corner are over 200 m away.
// The pass-specific box-distance limit is independent of camera cull depth.
fn in_range(part: crate::ornament_lod::ReflectionPlacement, eye: Vec3, forward: Vec3) -> bool {
    if part.distant.is_some() {
        // The distant pass already tested its own far plane. Its LOD
        // metric still uses the 70 m replacement for non-key types.
        return part.range > 0.
            && crate::ornament_lod::metric(part.min, part.max, eye, 1., part.range) > 0.;
    }
    box_in_range(part.min, part.max, part.range, eye, forward)
}

fn box_in_range(min: Vec3, max: Vec3, range: f32, eye: Vec3, forward: Vec3) -> bool {
    let near = Vec3::select(forward.cmpgt(Vec3::ZERO), min, max);
    (near - eye).dot(forward) <= CULL_DISTANCE
        && range > 0.
        && crate::ornament_lod::metric(min, max, eye, 1., range) > 0.
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct WriterKey {
    ao: bool,
    two_sided: bool,
}

type Writer = Shared<WriterBindings>;

#[derive(Asset, TypePath, AsBindGroup, Clone)]
#[bind_group_data(WriterKey)]
#[data(6, Light, binding_array(10))]
#[data(7, Vec4, binding_array(11))]
#[bindless]
struct WriterBindings {
    #[texture(0)]
    #[sampler(1)]
    colour: Handle<Image>,
    #[texture(2)]
    #[sampler(3)]
    ao: Handle<Image>,
    #[texture(4)]
    #[sampler(5)]
    emission: Handle<Image>,
    light: Light,
    terms: Vec4,
    key: WriterKey,
}

impl SharedSlot for WriterBindings {
    const SLOT: u32 = 6;

    fn slabs() -> Option<&'static Switch> {
        static SWITCH: Switch = Switch::new("GRID_PLANAR_BINDLESS");
        Some(&SWITCH)
    }
}

impl From<&WriterBindings> for Light {
    fn from(writer: &WriterBindings) -> Self {
        writer.light
    }
}

impl From<&WriterBindings> for Vec4 {
    fn from(writer: &WriterBindings) -> Self {
        writer.terms
    }
}

impl From<&WriterBindings> for WriterKey {
    fn from(writer: &WriterBindings) -> Self {
        writer.key
    }
}

#[derive(Clone, Copy, Default, PartialEq, ShaderType)]
struct Light {
    sun: Vec4,
    back: Vec4,
    ambient: Vec4,
    direction: Vec4,
}

impl Material for Writer {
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
        _: &bevy::pbr::MaterialPipeline,
        pipeline: &mut RenderPipelineDescriptor,
        _: &bevy::mesh::MeshVertexBufferLayoutRef,
        key: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // MeshPipeline only sets the view bit. This standalone Material
        // does not inherit StandardMaterial's mirrored cull selection.
        pipeline.primitive.cull_mode = writer_culling(key.bind_group_data.two_sided, key.mesh_key);
        if key.bind_group_data.ao
            && let Some(fragment) = &mut pipeline.fragment
        {
            fragment.shader_defs.push("GRID_PLANAR_AO".into());
        }
        Ok(())
    }
}

fn writer_culling(two_sided: bool, view: bevy::pbr::MeshPipelineKey) -> Option<Face> {
    if two_sided {
        None
    } else if view.contains(bevy::pbr::MeshPipelineKey::INVERT_CULLING) {
        Some(Face::Front)
    } else {
        Some(Face::Back)
    }
}

#[derive(Clone)]
pub(super) struct Definition {
    ao: Option<String>,
    emission: Option<String>,
    fixed: bool,
    discard_code: f32,
    two_sided: bool,
    diffuse: String,
}

#[derive(Resource)]
pub(crate) struct Inputs {
    pub(crate) vehicle_frames: crate::planar_frames::MappedPasses,
    external: Vec<ExternalDraw>,
    filters: BTreeMap<String, WriterTexture>,
    definitions: BTreeMap<String, Definition>,
    textures: BTreeMap<String, Handle<Image>>,
    light: Handle<ShaderBuffer>,
}

#[derive(Resource)]
struct PlanarLight {
    authored_ao: [f32; 2],
    current: Light,
}

/// One light buffer for all scenery writers. The receiver's day weight
/// switches ordinary materials, but the reflection still needs night RGB.
fn follow_light(
    timeline: Res<crate::timeline_lighting::TimelineLighting>,
    event: Option<Res<crate::le_mans_event::LeMansEvent>>,
    mut state: ResMut<PlanarLight>,
    inputs: Res<Inputs>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let t = event
        .as_ref()
        .map_or_else(crate::sky::static_start, |clock| clock.time_of_day);
    let Ok((rgb, sample)) = timeline.sample(t) else {
        return;
    };
    let Some([object, fixed, _]) = timeline.packed_writer_controls(t, state.authored_ao) else {
        return;
    };
    let light = Light {
        sun: Vec3::from_array(rgb.sun).extend(object),
        back: Vec3::from_array(rgb.back).extend(0.),
        ambient: Vec3::from_array(rgb.ambient).extend(fixed),
        direction: sample.sun_direction.map_or(state.current.direction, |sun| {
            Vec3::from_array(sun.direction_to_light()).extend(0.)
        }),
    };
    if light != state.current && shared_uniform::set(&mut buffers, &inputs.light, &light) {
        state.current = light;
    }
}

/// Shader texture IDs are local to the package (including sponsor banks).
/// Resolve sampling in the same namespace as the ordinary scene loader.
struct WriterTexture {
    filter: TrackFilter,
    prefix: Option<Vec<u8>>,
}

fn writer_filters(
    root: &Path,
    route: &Route,
    definitions: &BTreeMap<String, Definition>,
    sources: &BTreeMap<String, Vec<u8>>,
) -> Result<BTreeMap<String, WriterTexture>, Box<dyn Error>> {
    let needed: BTreeSet<_> = definitions
        .values()
        .flat_map(|d| {
            std::iter::once(d.diffuse.as_str())
                .chain(d.ao.as_deref())
                .chain(d.emission.as_deref())
        })
        // An optional bank that the scene did not load cannot supply a writer.
        .filter(|&key| sources.contains_key(key))
        .collect();
    let mut result = BTreeMap::new();
    for (owner, path) in crate::scene_load::object_packages(route) {
        let prefix = format!("{owner}#");
        let mut keys = needed
            .iter()
            .copied()
            .filter_map(|key| Some((key, key.strip_prefix(&prefix)?)))
            .peekable();
        if keys.peek().is_none() {
            continue;
        }
        let bytes = crate::read(&root.join(path))?;
        let package = pssg::read_tree(&bytes)?;
        let filters = TrackFilter::read(&package)?;
        let keys: BTreeMap<_, _> = keys.map(|(key, id)| (id.as_bytes(), key)).collect();
        let wanted: Vec<_> = keys.keys().copied().collect();
        for texture in grid_formats::texture::read_named(&package, &wanted)? {
            if let Some(&key) = keys.get(texture.id)
                && let Some(&filter) = filters.get(texture.id)
            {
                // Only reconstruct an exact base-only DDS. A complete chain,
                // replacement or same-name image in another bank stays authoritative.
                let prefix = if sources[key].get(128..) == Some(texture.base_blocks) {
                    crate::texture_upload::planar_bc_prefix(&texture)
                } else {
                    None
                };
                result.insert(key.to_owned(), WriterTexture { filter, prefix });
            }
        }
    }
    Ok(result)
}

/// Prepare the encoded view on first use, once per qualified texture,
/// without changing how the ordinary colour pass samples the same image.
fn writer_image(source: &Image, texture: &WriterTexture) -> Option<Image> {
    source.data.as_ref()?;
    let filter = texture.filter;
    let mut image = if source.texture_descriptor.mip_level_count == 1
        && let Some(dds) = &texture.prefix
        && let Ok(image) = crate::texture_upload::image(
            dds, filter.sampler(), RenderAssetUsages::RENDER_WORLD,
        )
    {
        image
    } else {
        source.clone()
    };
    image.texture_descriptor.format = image.texture_descriptor.format.remove_srgb_suffix();
    image.texture_descriptor.view_formats = &[];
    image.texture_view_descriptor = None;
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    image.sampler = filter.sampler();
    Some(image)
}

fn read_inputs(
    pack: &pssg::Tree,
    objects: &pssg::Tree,
) -> Result<BTreeMap<String, Definition>, Box<dyn Error>> {
    let mut techniques = BTreeMap::new();
    for (index, node) in pack.nodes.iter().enumerate() {
        if pack.name(index) != b"SHADERGROUP" {
            continue;
        }
        let name = pack.string(index, b"id")?;
        for &pass in &node.children {
            if pack.name(pass) != b"SHADERGROUPPASS" || pack.integer(pass, b"passConfigMask")? != 32
            {
                continue;
            }
            let program = pack.string(pass, b"fragmentProgram")?;
            let supported = program.starts_with(b"#object_simple")
                || program.starts_with(b"#object_lod")
                || program.starts_with(b"#object_projected")
                || program.starts_with(b"#object_barrier")
                || program.starts_with(b"#object_catseyes");
            if !supported || !program.ends_with(b".cg.fp_cheap") {
                continue;
            }
            if pack.integer(pass, b"blendEnable")? != 0
                || pack.integer(pass, b"depthMaskEnable")? != 1
            {
                continue;
            }
            let Some(cutoff) = reflection_cutoff(pack, pass)? else {
                continue;
            };
            techniques.insert(
                name,
                (
                    program,
                    cutoff,
                    pack.string(pass, b"cullFaceType")? == b"NONE",
                ),
            );
        }
    }
    let bindings = material::read_texture_bindings(objects)?;
    let definitions = material::read_constants(objects)?
        .into_iter()
        .filter_map(|record| {
            let group = record.group.strip_suffix(b".fx")?;
            let map = |name: &[u8]| {
                bindings
                    .iter()
                    .find(|row| row.shader == record.shader && row.sampler == name)
                    .and_then(|row| {
                        let owner = std::str::from_utf8(row.container?).ok()?;
                        let id = std::str::from_utf8(row.texture).ok()?;
                        Some(format!("{owner}#{id}"))
                    })
            };
            let ao = map(b"TOcclusionMap");
            let mut selected = group.to_vec();
            if ao.is_some() && matches!(group, b"object_simple" | b"object_simple_dxt5nm") {
                selected.extend_from_slice(b"_ao");
            }
            let (program, discard_code, two_sided) = *techniques.get(selected.as_slice())?;
            let emissive =
                program.windows(8).any(|word| word == b"emissive") || group == b"object_catseyes";
            let uses_ao = program.windows(3).any(|word| word == b"_ao")
                || (group == b"object_simple_emissive" && ao.is_some())
                || (group == b"object_simple_emissive_scenery" && ao.is_some());
            if uses_ao && ao.is_none() {
                return None;
            }
            let emission = if emissive {
                Some(map(b"TEmissiveMap")?)
            } else {
                None
            };
            let fixed = !uses_ao;
            Some((
                format!("objects/{}", std::str::from_utf8(record.shader).ok()?),
                Definition {
                    ao: if uses_ao { ao } else { None },
                    emission,
                    fixed,
                    discard_code,
                    two_sided,
                    diffuse: map(b"TDiffuseAlphaMap")?,
                },
            ))
        })
        .collect();
    Ok(definitions)
}

fn reflection_cutoff(pack: &pssg::Tree, pass: usize) -> grid_formats::Result<Option<f32>> {
    if pack.integer(pass, b"alphaTestEnable")? == 0 {
        return Ok(Some(-1.));
    }
    if pack.string(pass, b"alphaTestFunc")? != b"GREATER" {
        return Ok(None);
    }
    let reference = f32::from_bits(pack.integer(pass, b"alphaTestRef")?);
    // The single-sample reflection pass uses GREATER 127 for level-2
    // coverage cutouts despite the stored quarter reference.
    let coverage = reference == 0.25
        && matches!(pack.integer(pass, b"alphaToCoverageEnable"), Ok(1))
        && matches!(pack.integer(pass, b"alphaToCoverageLevel"), Ok(2));
    Ok(Some(if coverage { 127. } else { (reference * 255.).floor() }))
}

struct ExternalDraw {
    material: String,
    mesh: Mesh,
    placements: Vec<crate::ornament_lod::ExternalPlacement>,
}

fn external_draws(
    levels: &crate::ornament_lod::Levels,
    draws: Vec<(u8, grid_formats::scene::Draw<'_>)>,
    sources: &[grid_formats::mesh::Mesh<'_>],
    supported: impl Fn(&str) -> bool,
) -> Vec<ExternalDraw> {
    draws
        .into_iter()
        .filter_map(|(level, draw)| {
            let (coarse, instances) = levels.external.get(draw.prototype?)?;
            if *coarse != level {
                return None;
            }
            let material = format!("objects/{}", std::str::from_utf8(draw.material).ok()?);
            if !supported(&material) {
                return None;
            }
            let source = &sources[draw.source];
            let mut mesh = crate::dynamic_props::draw_mesh(source, draw.indices);
            if let Some(uv) = source.additional_texcoords.first() {
                mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, uv.clone());
            }
            Some(ExternalDraw {
                material,
                mesh,
                placements: instances.clone(),
            })
        })
        .collect()
}

pub(crate) fn prepare_writers(
    app: &mut App,
    root: &Path,
    route: &Route,
    car: &crate::scene_load::Car,
) -> Result<(), Box<dyn Error>> {
    if !app.world().contains_resource::<Inputs>() {
        return Ok(());
    }
    let object_bytes = crate::read(&root.join(route.track_file("objects.pssg")))?;
    let objects = pssg::read_tree(&object_bytes)?;
    let (definitions, vehicle_frames) = {
        let bytes = crate::read(&root.join("shaderpack/shaderpack.pssg"))?;
        let pack = pssg::read_tree(&bytes)?;
        (read_inputs(&pack, &objects)?, crate::planar_frames::MappedPasses::read(&pack)?)
    };
    let levels = &car.ornament_lods;
    let external = if levels.external.is_empty() {
        Vec::new()
    } else {
        let sources = grid_formats::mesh::read_object_meshes(&objects)?;
        let draws = grid_formats::scene::read_object_level_draws(&objects, &sources)?;
        external_draws(levels, draws, &sources, |name| {
            definitions.contains_key(name)
        })
    };
    let filters = writer_filters(root, route, &definitions, &car.textures)?;
    println!(
        "planar_road scenery_materials={} external_sections={}",
        definitions.len(),
        external.len()
    );
    let mut inputs = app.world_mut().resource_mut::<Inputs>();
    inputs.definitions = definitions;
    inputs.vehicle_frames = vehicle_frames;
    inputs.filters = filters;
    inputs.external = external;
    Ok(())
}

fn target(images: &mut Assets<Image>, label: &'static str, size: UVec2) -> Handle<Image> {
    let mut image = Image::new_target_texture(size.x, size.y, FORMAT, None);
    image.texture_descriptor.label = Some(label);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    image.sampler = ImageSampler::linear();
    images.add(image)
}

pub(super) fn install(
    app: &mut App,
    root: &Path,
    route: &Route,
    environment: &Environment,
    size: UVec2,
) -> Result<Handle<Image>, Box<dyn Error>> {
    let scalar = |name| {
        environment
            .lighting
            .scalar(name)
            .ok_or("missing planar lighting control")
    };
    let (_, source) = crate::effective_lighting::PackedLighting::from_static(
        &environment.lighting,
    )?
    .resolve(Mode::None, None, 0.)?;
    let [height_degrees, rotation_degrees] = environment
        .lighting
        .sun()
        .ok_or("missing planar light direction")?;
    let direction = grid_formats::track_lighting::Sun {
        height_degrees,
        rotation_degrees,
    }
    .direction_to_light();
    let light = Light {
        sun: Vec3::from_array(source.sun).extend(scalar("objectao_scale")?),
        back: Vec3::from_array(source.back).extend(0.),
        ambient: Vec3::from_array(source.ambient).extend(scalar("fixedao_scale")?),
        direction: Vec3::from_array(direction).extend(0.),
    };
    let blur = filter::BlurLengths {
        horizontal: scalar("horizontal_blur_length")?,
        vertical: scalar("vertical_blur_length")?,
    };
    let mut images = app.world_mut().resource_mut::<Assets<Image>>();
    let extent = (size / 4).max(UVec2::ONE);
    let raw = target(&mut images, "Planar road reflection unfiltered", extent);
    let filtered = target(&mut images, "Planar road reflection filtered", extent);
    let reference_plane = app
        .world()
        .get_resource::<crate::ordinary_parity_pose::ReferencePlane>()
        .map(|plane| plane.0);
    let origin = crate::grid_slot(root, route, "slot_00")?.w_axis.y;
    let vis_path = root.join(route.file("track.vis"));
    let visibility = if grid_formats::game_fs::is_file(&vis_path) {
        Some(track_visibility::read(&grid_formats::game_fs::read(
            vis_path,
        )?)?)
    } else {
        None
    };
    println!(
        "planar_road live extent={}x{} reference_plane={reference_plane:?}",
        extent.x, extent.y
    );
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        SHADER.id(),
        Shader::from_wgsl(include_str!("road_planar.wgsl"), "grid_road_planar.wgsl"),
    )?;
    if app
        .world()
        .contains_resource::<crate::timeline_lighting::TimelineLighting>()
    {
        app.insert_resource(PlanarLight {
            authored_ao: [light.sun.w, light.ambient.w],
            current: light,
        })
        .add_systems(Update, follow_light.after(crate::le_mans_event::tick));
    }
    let light = app
        .world_mut()
        .resource_mut::<Assets<ShaderBuffer>>()
        .add(shared_uniform::buffer(&light));
    app.insert_resource(Planar {
        raw,
        filtered: filtered.clone(),
        blur,
        reference_plane,
        origin,
        visibility,
    })
    .insert_resource(Inputs {
        vehicle_frames: Default::default(),
        external: Vec::new(),
        filters: BTreeMap::new(),
        definitions: BTreeMap::new(),
        textures: BTreeMap::new(),
        light,
    })
    .add_plugins(MaterialPlugin::<Writer>::default())
    .add_systems(
        PostStartup,
        (
            spawn,
            attach
                .before(super::attach)
                .before(crate::mapped_ornament::attach),
        ),
    )
    .add_systems(
        PostUpdate,
        (
            follow_pieces
                .after(follow)
                .after(crate::replay::present)
                .before(TransformSystems::Propagate),
            follow
                .after(crate::cine::shoot)
                .after(crate::route_audit::shoot)
                .before(TransformSystems::Propagate)
                .before(CameraUpdateSystems),
            resize
                .in_set(super::wet_targets::Resize)
                .after(CameraUpdateSystems)
                .before(VisibilitySystems::UpdateFrusta),
            (select, select_props)
                .after(resize)
                .after(TransformSystems::Propagate)
                .before(VisibilitySystems::VisibilityPropagate),
        ),
    );
    if crate::dev::var("GRID_DIAGNOSTIC_ROAD_PLANAR_DUMP").is_ok() {
        app.add_systems(Update, readback);
    }
    filter::install(app);
    Ok(filtered)
}

fn spawn(mut commands: Commands, config: Res<Planar>) {
    commands.spawn((
        Name::new("Live planar road reflection"),
        PlanarView,
        Camera3d::default(),
        Camera {
            order: -10,
            invert_culling: true,
            clear_color: ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        RenderTarget::Image(config.raw.clone().into()),
        Transform::default(),
        Projection::custom(PlanarProjection {
            fov: 52f32.to_radians(),
            size: Vec2::ONE,
        }),
        Tonemapping::None,
        Msaa::Off,
        RenderLayers::layer(LAYER),
        bevy::light::cluster::ClusterConfig::Single,
        filter::FilterOutput(config.filtered.clone()),
        config.blur,
    ));
}

/// Only currently shown damage pieces need a second material. Keep the
/// originals in charge of the pose, skin, break state and dormancy.
#[derive(Component)]
struct PieceMaterial(Handle<Writer>);

#[derive(Component)]
struct PieceCopy;

#[allow(clippy::type_complexity)]
fn follow_pieces(
    mut commands: Commands,
    view: Query<&Camera, With<PlanarView>>,
    warm: Option<Res<crate::pipeline_warmup::Warmup>>,
    pieces: Query<
        (
            Entity,
            &Mesh3d,
            &PieceMaterial,
            &Transform,
            &Visibility,
            Option<&bevy::mesh::skinning::SkinnedMesh>,
        ),
        Without<PieceCopy>,
    >,
    mut copies: Query<&mut Transform, With<PieceCopy>>,
    mut active: Local<HashMap<Entity, Entity>>,
) {
    // Under the cover the warm-up temporarily exposes every source,
    // even pieces that have never broken. It has dedicated specimens.
    // Resume when the real visibility values are back, before uncovering.
    if warm.is_some_and(|w| w.showing_all()) || !view.single().is_ok_and(|camera| camera.is_active)
    {
        for (_, copy) in active.drain() {
            commands.entity(copy).try_despawn();
        }
        return;
    }
    active.retain(|source, copy| {
        if pieces
            .get(*source)
            .is_ok_and(|(_, _, _, _, shown, _)| *shown != Visibility::Hidden)
        {
            return copies.contains(*copy);
        }
        if let Ok(mut e) = commands.get_entity(*copy) {
            e.despawn();
        }
        false
    });
    for (source, mesh, material, transform, shown, skin) in &pieces {
        if *shown == Visibility::Hidden {
            continue;
        }
        if let Some(copy) = active.get(&source) {
            if let Ok(mut current) = copies.get_mut(*copy) {
                current.set_if_neq(*transform);
            }
            continue;
        }
        let mut copy = commands.spawn((
            PieceCopy,
            mesh.clone(),
            MeshMaterial3d(material.0.clone()),
            *transform,
            NotShadowCaster,
            RenderLayers::layer(LAYER),
        ));
        if let Some(skin) = skin {
            copy.insert((skin.clone(), bevy::camera::visibility::NoFrustumCulling));
        }
        active.insert(source, copy.id());
    }
}

#[derive(Component)]
struct PropCopy {
    owner: Option<Entity>,
    placement: crate::ornament_lod::ExternalPlacement,
}

// The static batch retains the original IntactProp entity and its
// Visibility, even when it takes the mesh. Both live and replay update
// that component, including on restart. Never show an orphaned copy.
fn select_props(
    view: Query<(&Transform, &Camera, &Projection), With<PlanarView>>,
    intact: Query<&Visibility, (With<crate::dynamic_props::IntactProp>, Without<PropCopy>)>,
    mut copies: Query<(&PropCopy, &mut Visibility)>,
) {
    let Ok((view, camera, Projection::Custom(lens))) = view.single() else {
        return;
    };
    let Some(lens) = lens.get::<PlanarProjection>() else {
        return;
    };
    let cull = PlanarCull::new(view, lens);
    for (copy, mut shown) in &mut copies {
        let p = &copy.placement;
        let visible = camera.is_active
            && box_in_range(p.min, p.max, p.range, view.translation, cull.forward)
            && cull.intersects(p.min, p.max)
            && copy
                .owner
                .is_none_or(|e| intact.get(e).is_ok_and(|v| *v != Visibility::Hidden));
        shown.set_if_neq(if visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
    }
}

impl Inputs {
    pub(crate) fn bind(
        &mut self,
        images: &BTreeMap<String, Handle<Image>>,
        overrides: Option<&crate::texture_overrides::Active>,
    ) {
        if let Some(active) = overrides {
            for name in &active.0 {
                if let Some(texture) = self.filters.get_mut(name) {
                    texture.prefix = None;
                }
            }
        }
        self.textures = self
            .filters
            .keys()
            .filter_map(|key| Some((key.clone(), images.get(key)?.clone())))
            .collect();
    }
}

/// A hidden piece can require a skinned pipeline not otherwise seen until
/// the first impact. The material selects AO and winding; the mesh layout
/// and skin select the vertex path. Instance transforms are not part of it.
fn warm_piece_writers(
    specimens: &mut crate::pipeline_warmup::WarmSpecimens,
    meshes: &Assets<Mesh>,
    rows: impl IntoIterator<
        Item = (
            Mesh3d,
            Handle<Writer>,
            Option<bevy::mesh::skinning::SkinnedMesh>,
        ),
    >,
) {
    let mut seen = std::collections::HashSet::new();
    for (mesh, material, skin) in rows {
        let Some(data) = meshes.get(mesh.id()) else {
            continue;
        };
        let layout = data
            .attributes()
            .map(|(a, _)| (a.id, a.format))
            .collect::<Vec<_>>();
        if !seen.insert((
            layout,
            data.primitive_topology(),
            material.id(),
            skin.is_some(),
        )) {
            continue;
        }
        let bundle = (
            mesh,
            MeshMaterial3d(material),
            NotShadowCaster,
            RenderLayers::layer(LAYER),
        );
        if let Some(skin) = skin {
            specimens.add_bundle((bundle, skin));
        } else {
            specimens.add_bundle(bundle);
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn attach(
    mut commands: Commands,
    mut inputs: ResMut<Inputs>,
    start: Option<Res<crate::StartLights>>,
    lods: Option<Res<crate::ornament_lod::Lods>>,
    sources: Query<(
        Entity,
        &super::SourcePart,
        &crate::ornament_lod::OrnamentLevel,
        &Mesh3d,
        &Transform,
    )>,
    intact: Query<(Entity, &crate::dynamic_props::IntactProp)>,
    pieces: Query<
        (
            Entity,
            &super::SourcePart,
            &Mesh3d,
            Option<&bevy::mesh::skinning::SkinnedMesh>,
        ),
        With<crate::dynamic_props::PropPiece>,
    >,
    mut specimens: Option<ResMut<crate::pipeline_warmup::WarmSpecimens>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut writers: ResMut<Assets<Writer>>,
) {
    let textures = std::mem::take(&mut inputs.textures);
    let filters = std::mem::take(&mut inputs.filters);
    let mut cache = BTreeMap::new();
    let mut resolve = |key: &str| -> Option<Handle<Image>> {
        cache
            .entry(key.to_owned())
            .or_insert_with(|| {
                let image = writer_image(images.get(textures.get(key)?)?, filters.get(key)?)?;
                Some(images.add(image))
            })
            .clone()
    };
    let mut material_cache = BTreeMap::new();
    let external = std::mem::take(&mut inputs.external);
    let mut material_for = |name: &str, data: &Mesh| -> Option<Handle<Writer>> {
        let definition = inputs.definitions.get(name)?;
        if !data.contains_attribute(Mesh::ATTRIBUTE_NORMAL)
            || !data.contains_attribute(Mesh::ATTRIBUTE_UV_0)
            || (definition.ao.is_some() && !data.contains_attribute(Mesh::ATTRIBUTE_UV_1))
        {
            return None;
        }
        let material = material_cache.entry(name.to_owned()).or_insert_with(|| {
            let colour = resolve(&definition.diffuse)?;
            let mut auxiliary =
                |key: Option<&str>| key.map_or_else(|| Some(colour.clone()), &mut resolve);
            let ao = auxiliary(definition.ao.as_deref())?;
            let emission = auxiliary(definition.emission.as_deref())?;
            let bindings = WriterBindings {
                colour,
                ao,
                emission,
                light: Light::default(),
                terms: Vec4::new(
                    definition.discard_code,
                    f32::from(definition.fixed),
                    f32::from(definition.emission.is_some()),
                    0.,
                ),
                key: WriterKey {
                    ao: definition.ao.is_some(),
                    two_sided: definition.two_sided,
                },
            };
            Some(writers.add(Shared::new(bindings, inputs.light.clone())))
        });
        material.clone()
    };
    let mut attached = 0;
    for (entity, part, level, mesh, transform) in &sources {
        let Some(placement) = lods.as_ref().and_then(|lods| lods.planar_placement(level)) else {
            continue;
        };
        let Some(material) = meshes
            .get(mesh.id())
            .and_then(|data| material_for(&part.0, data))
        else {
            continue;
        };
        commands.spawn((
            Mesh3d(mesh.0.clone()),
            MeshMaterial3d(material),
            *transform,
            NotShadowCaster,
            RenderLayers::layer(LAYER),
            Visibility::Hidden,
            bevy::camera::visibility::NoFrustumCulling,
            CopyOf {
                source: entity,
                placement,
            },
        ));
        attached += 1;
    }
    // Resolve the shader before the ordinary pipeline takes the base
    // material. A sleeping source has no extra mesh, query row or draw.
    let mut warm_rows = Vec::new();
    for (entity, part, mesh, skin) in &pieces {
        if let Some(material) = meshes
            .get(mesh.id())
            .and_then(|data| material_for(&part.0, data))
        {
            if specimens.as_deref().is_some_and(|s| s.open()) {
                warm_rows.push((mesh.clone(), material.clone(), skin.cloned()));
            }
            commands.entity(entity).insert(PieceMaterial(material));
        }
    }
    if let Some(specimens) = specimens.as_deref_mut() {
        warm_piece_writers(specimens, &meshes, warm_rows);
    }
    let owners: HashMap<_, _> = intact
        .iter()
        .map(|(entity, prop)| (prop.0, entity))
        .collect();
    let mut props = 0;
    for draw in external {
        let Some(material) = material_for(&draw.material, &draw.mesh) else {
            continue;
        };
        let mesh = meshes.add(draw.mesh);
        for placement in draw.placements {
            let owner = match placement.breakable {
                Some(index) => {
                    let Some(&entity) = owners.get(&index) else {
                        continue;
                    };
                    Some(entity)
                }
                None => None,
            };
            commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_matrix(placement.transform),
                NotShadowCaster,
                RenderLayers::layer(LAYER),
                Visibility::Hidden,
                // The world-axis box is deliberate; an oriented mesh
                // cull would reject valid edge placements a second time.
                bevy::camera::visibility::NoFrustumCulling,
                PropCopy { owner, placement },
            ));
            props += 1;
        }
    }
    if let Some(lights) = start
        && let Some(Some(handle)) = material_cache.get(&lights.name)
        && inputs.definitions[&lights.name].emission.is_some()
    {
        lights.bind_writer(&mut commands, &mut images, &mut writers, handle, |writer| (&mut writer.emission, None));
    }
    println!("planar_road prepared scenery_writers={attached} prop_writers={props}");
}

fn surface_height(track: &Track, start: [f32; 4], end: [f32; 4]) -> Option<f32> {
    let hit = track.query(start, end, &mut Cache::default()).ok()?.hit?;
    Some(start[1] + (end[1] - start[1]) * hit.contact.fraction)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn follow(
    viewer: Query<(&Camera, &Transform, &Projection), With<crate::ViewerCamera>>,
    mut reflected: Query<
        (&mut Camera, &mut Transform, &mut Projection),
        (With<PlanarView>, Without<crate::ViewerCamera>),
    >,
    config: Res<Planar>,
    driving: Option<Res<crate::Driving>>,
    replay: Option<Res<crate::replay::Replay>>,
    mut plane_state: Local<reflection_plane::Plane>,
    mut last_camera: Local<Option<usize>>,
) {
    let Ok((mut camera, mut mirrored_view, mut reflected_projection)) = reflected.single_mut()
    else {
        return;
    };
    let Ok((main_camera, view, Projection::Perspective(lens))) = viewer.single() else {
        camera.is_active = false;
        return;
    };
    camera.is_active = main_camera.is_active;
    let plane = config.reference_plane.unwrap_or_else(|| {
        let Some(drive) = driving.as_deref() else {
            return config.origin;
        };
        let runtime = &drive.runtime;
        let session = replay.as_ref().and_then(|replay| replay.session.as_ref());
        let shown = session.and_then(|session| session.shown.as_ref()?.cars.first());
        let recorded = shown.zip(session.and_then(|session| session.words.first()));
        let (words, pose) = if let Some((car, words)) = recorded {
            (words.vehicle.as_slice(), car.pose.to_mat4().to_cols_array())
        } else {
            (
                &runtime.state.car.owner.vehicle[..],
                drive
                    .shown_pose(0)
                    .map_or_else(|| runtime.pose(), |pose| pose.to_cols_array()),
            )
        };
        let track = runtime.track();
        let focus = [pose[12], pose[13], pose[14]];
        let live =
            reflection_plane::live_height(reflection_plane::vehicle_wheels(words, &pose), || {
                let [start, end] = reflection_plane::terrain_segment(focus);
                surface_height(track, start, end)
            });
        let camera = replay
            .as_ref()
            .filter(|replay| replay.session.is_some())
            .and_then(|replay| replay.static_track_camera);
        let mut ray_hit = None;
        let selected = plane_state.select(
            camera.map_or(u64::MAX, |index| index as u64),
            camera.is_some(),
            live,
            || {
                let target = reflection_plane::sight_target(
                    view.translation.to_array(),
                    view.forward().to_array(),
                    view.up().to_array(),
                    lens.fov,
                );
                ray_hit = surface_height(
                    track,
                    view.translation.extend(1.).to_array(),
                    Vec3::from_array(target).extend(1.).to_array(),
                );
                ray_hit
            },
        );
        if *last_camera != camera {
            println!(
                "planar_road camera={camera:?} ray_hit={ray_hit:?} live={live} selected={}",
                selected[0]
            );
            *last_camera = camera;
        }
        selected[0]
    });
    let pose = mirrored(view, plane);
    if *mirrored_view != pose {
        *mirrored_view = pose;
    }
    if let Projection::Custom(lens_reflected) = reflected_projection.as_mut()
        && let Some(projection) = lens_reflected.get_mut::<PlanarProjection>()
    {
        projection.fov = lens.fov;
    }
}

// The window's current physical viewport is only available after camera_system.
// The mirror is a full-target, unit-scale image camera: refresh its projection
// here too, before culling, rather than waiting a frame for the Image event.
#[allow(clippy::type_complexity)]
fn resize(
    viewer: Query<(&Camera, Option<&MainPassResolutionOverride>), With<crate::ViewerCamera>>,
    mut reflected: Query<
        (&mut Camera, &mut Projection),
        (With<PlanarView>, Without<crate::ViewerCamera>),
    >,
    config: Res<Planar>,
    mut images: ResMut<Assets<Image>>,
) {
    let Ok((main_camera, resolution)) = viewer.single() else {
        return;
    };
    let Some(size) = resolution
        .map(|size| size.0)
        .or_else(|| main_camera.physical_viewport_size())
    else {
        return;
    };
    let size = (size / 4).max(UVec2::ONE);
    for handle in [&config.raw, &config.filtered] {
        if images.get(handle).is_some_and(|image| image.size() != size)
            && let Some(mut image) = images.get_mut(handle)
        {
            image.resize(Extent3d {
                width: size.x,
                height: size.y,
                depth_or_array_layers: 1,
            });
        }
    }
    if let Ok((mut camera, mut projection)) = reflected.single_mut()
        && camera.physical_target_size() != Some(size)
    {
        projection.update(size.x as f32, size.y as f32);
        camera.computed.target_info = Some(bevy::camera::RenderTargetInfo {
            physical_size: size,
            scale_factor: 1.,
        });
        camera.computed.clip_from_view = projection.get_clip_from_view();
    }
}

/// Cull in the unsampled view. Raster alignment moves the pixel centres,
/// not the boundaries used for the scene query.
struct PlanarCull {
    eye: Vec3,
    forward: Vec3,
    sides: [Vec3; 4],
}

impl PlanarCull {
    fn new(view: &Transform, lens: &PlanarProjection) -> Self {
        let forward = view.forward().as_vec3();
        let h = (lens.fov * 0.5).tan();
        let w = h * lens.size.x / lens.size.y;
        let x = view.right().as_vec3();
        let y = view.up().as_vec3();
        Self {
            eye: view.translation,
            forward,
            sides: [
                forward * w + x,
                forward * w - x,
                forward * h + y,
                forward * h - y,
            ],
        }
    }

    fn intersects(&self, min: Vec3, max: Vec3) -> bool {
        self.intersects_to(min, max, CULL_DISTANCE)
    }

    fn intersects_to(&self, min: Vec3, max: Vec3, far: f32) -> bool {
        let support = |normal: Vec3| {
            let corner = Vec3::select(normal.cmpgt(Vec3::ZERO), max, min);
            (corner - self.eye).dot(normal)
        };
        support(self.forward) >= NEAR
            && support(-self.forward) >= -far
            && self.sides.iter().all(|&plane| support(plane) >= 0.)
    }

    fn accepts(
        &self,
        part: crate::ornament_lod::ReflectionPlacement,
        ids: Option<&[bool]>,
    ) -> bool {
        // The distant pass (0x979590) visits the type's own instances,
        // using max(view far, authored D) instead of the route BVH depth.
        match (part.distant, ids) {
            (Some(d), _) => self.intersects_to(part.min, part.max, FAR.max(d)),
            (None, Some(ids)) => ids.get(part.id as usize).copied().unwrap_or(false),
            (None, None) => self.intersects(part.min, part.max),
        }
    }

    fn visit(&self, index: &track_visibility::Visibility, visit: impl FnMut(u32)) {
        // The planar query clears P+0x104 (0x005F45D0). Retain the
        // route hierarchy and its per-item boxes, but not the cube PVS.
        index.visit_ornaments(
            self.eye.to_array(),
            false,
            |bounds, _| self.intersects(Vec3::from_array(bounds.min), Vec3::from_array(bounds.max)),
            visit,
        );
    }
}

fn select(
    state: Res<Planar>,
    view: Query<(&Transform, &Camera, &Projection), With<PlanarView>>,
    lods: Option<Res<crate::ornament_lod::Lods>>,
    original: Query<(), With<crate::ornament_lod::OrnamentLevel>>,
    mut copies: Query<(&CopyOf, &mut Visibility)>,
    mut previous: Local<Option<usize>>,
    mut ids: Local<Vec<bool>>,
) {
    let Ok((view, camera, Projection::Custom(lens))) = view.single() else {
        return;
    };
    let Some(lens) = lens.get::<PlanarProjection>() else {
        return;
    };
    let cull = PlanarCull::new(view, lens);
    let index = state.visibility.as_ref().filter(|index| {
        lods.as_ref()
            .is_some_and(|lods| index.ornament_count() == lods.authored_count as usize)
    });
    if let Some(index) = index {
        ids.resize(index.ornament_count(), false);
        ids.fill(false);
        if camera.is_active {
            cull.visit(index, |id| ids[id as usize] = true);
        }
    }
    let mut active = 0;
    let forward = view.forward().as_vec3();
    for (copy, mut shown) in &mut copies {
        let part = copy.placement;
        let visible = camera.is_active
            && cull.accepts(part, index.map(|_| ids.as_slice()))
            && in_range(part, view.translation, forward)
            && original.contains(copy.source);
        let next = if visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *shown != next {
            *shown = next;
        }
        active += usize::from(visible);
    }
    if *previous != Some(active) {
        if previous.is_none() || crate::dev::var("GRID_DIAGNOSTIC_ROAD_PLANAR_DUMP").is_ok() {
            println!(
                "planar_road selected scenery_writers={active} eye={:?}",
                view.translation
            );
        }
        *previous = Some(active);
    }
}

#[derive(Default)]
struct DumpState {
    sizes: Option<[UVec2; 2]>,
    stable_since: u32,
    captured: bool,
    count: u32,
}

fn readback(
    mut commands: Commands,
    config: Res<Planar>,
    mask: Option<Res<crate::ground_ao::ScreenMask>>,
    frame: Res<bevy::diagnostic::FrameCount>,
    warm: Option<Res<crate::pipeline_warmup::Warmup>>,
    images: Res<Assets<Image>>,
    mut state: Local<DumpState>,
) {
    // A cold interactive launch can still be compiling the writers at
    // frame 130. Wait for the restored scene to reach the render world.
    if warm.as_ref().is_some_and(|warm| !warm.ready()) {
        state.sizes = None;
        return;
    }
    // A normal dump is one snapshot. The resize diagnostic additionally
    // captures both legs of a round trip, never an unbounded sequence.
    if state.count >= 3 || (state.count > 0
        && crate::dev::var("GRID_DIAGNOSTIC_ROAD_PLANAR_DUMP").as_deref() != Ok("resizes"))
    {
        return;
    }
    let Some(raw) = images.get(&config.raw) else { return };
    let size = raw.size();
    let contact = mask.as_ref().and_then(|m| images.get(&m.image)).map_or(UVec2::ZERO, Image::size);
    if state.sizes != Some([size, contact]) {
        state.sizes = Some([size, contact]);
        state.stable_since = frame.0;
        state.captured = false;
    }
    if state.captured || frame.0 < 130 || frame.0.wrapping_sub(state.stable_since) < 3 {
        return;
    }
    state.captured = true;
    let sequence = state.count;
    state.count += 1;
    let outputs = [("raw", &config.raw), ("filtered", &config.filtered)];
    for (label, image) in outputs
        .into_iter()
        .chain(mask.iter().map(|m| ("ao", &m.image)))
    {
        let Some(asset) = images.get(image) else {
            continue;
        };
        let size = asset.size();
        commands.spawn(Readback::texture(image.clone())).observe(
            move |event: On<ReadbackComplete>, mut commands: Commands| {
                let bytes = size.x as usize * 4;
                let pitch = RenderDevice::align_copy_bytes_per_row(bytes);
                if event.data.len() == pitch * size.y as usize {
                    let packed: Vec<u8> = event
                        .data
                        .chunks_exact(pitch)
                        .flat_map(|row| row[..bytes].iter().copied())
                        .collect();
                    let suffix = if sequence == 0 { String::new() } else { format!("-{sequence}") };
                    let path = crate::settings::data_dir().join(format!("planar-{label}{suffix}.rgba"));
                    if std::fs::write(&path, packed).is_ok() {
                        println!(
                            "planar_road dump={label} size={}x{} path={}",
                            size.x,
                            size.y,
                            path.display()
                        );
                    }
                }
                commands.entity(event.entity).despawn();
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn planar_samplers_follow_individual_object_and_sponsor_textures() {
        use bevy::image::ImageAddressMode;
        let game = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let route = Route::new("tracks/japan/shibuya/route_0").unwrap();
        let bytes = crate::read(&game.join(route.track_file("objects.pssg"))).unwrap();
        let objects = pssg::read_tree(&bytes).unwrap();
        let bytes = crate::read(&game.join("shaderpack/shaderpack.pssg")).unwrap();
        let pack = pssg::read_tree(&bytes).unwrap();
        let defs = read_inputs(&pack, &objects).unwrap();
        let mut sources = BTreeMap::new();
        for (owner, path) in crate::scene_load::object_packages(&route) {
            if !grid_formats::game_fs::is_file(game.join(&path)) {
                continue;
            }
            let bytes = crate::read(&game.join(path)).unwrap();
            let bank = pssg::read_tree(&bytes).unwrap();
            for texture in grid_formats::texture::read_textures(&bank).unwrap() {
                let key = format!("{owner}#{}", std::str::from_utf8(texture.id).unwrap());
                sources.insert(key, texture.validated_dds().0);
            }
        }
        let filters = writer_filters(&game, &route, &defs, &sources).unwrap();
        assert!(filters.values().any(|entry| entry.prefix.is_some()));
        let source = Image::default();
        let original = source.texture_descriptor.format;
        let check = |key: &str, expected| {
            let entry = WriterTexture { filter: filters[key].filter, prefix: None };
            let image = writer_image(&source, &entry).unwrap();
            assert_eq!(
                image.texture_descriptor.format,
                original.remove_srgb_suffix()
            );
            assert_eq!(image.data, source.data);
            let ImageSampler::Descriptor(sampler) = image.sampler else {
                panic!("no sampler")
            };
            assert_eq!(sampler.address_mode_u, ImageAddressMode::Repeat);
            assert_eq!(sampler.address_mode_v, ImageAddressMode::Repeat);
            assert_eq!(sampler.anisotropy_clamp, expected, "{key}");
        };
        let signs = &defs["objects/gg_building_grandstand_01_a_05"];
        assert_eq!(signs.diffuse, "sponsor_minor.pssg#sponsor_02_d.tga");
        check(&signs.diffuse, 8);
        check(signs.ao.as_deref().unwrap(), 1);
        let seats = &defs["objects/building_grandstand_01_a_03"];
        check(&seats.diffuse, 1);
        let stand = &defs["objects/building_grandstand_01_a_01"];
        check(&stand.diffuse, 2);
        assert_eq!(stand.discard_code, 127.);
        assert_eq!(defs["objects/barrier_meshfence_long_01"].discard_code, 127.);
        assert_eq!(seats.discard_code, 63.);
        let glass = &defs["objects/building_glass_b_x2"];
        check(&glass.diffuse, 2);
        check(glass.emission.as_deref().unwrap(), 2);
        let post = &defs["objects/post_lamp_c_01"];
        check(&post.diffuse, 4);
        check(post.ao.as_deref().unwrap(), 1);
        assert_eq!(source.texture_descriptor.format, original);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn reflected_mesh_cutoff_follows_coverage_not_sidedness() {
        let game = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let bytes = crate::read(&game.join("shaderpack/shaderpack.pssg")).unwrap();
        let pack = pssg::read_tree(&bytes).unwrap();
        for (group, expected) in [
            ("object_simple_mesh", 127.),
            ("object_simple_mesh_instanced", 127.),
            ("object_simple_mesh_scenery", 127.),
            ("object_simple_mesh_skin", 63.),
        ] {
            let index = (0..pack.nodes.len())
                .find(|&i| pack.name(i) == b"SHADERGROUP" && pack.string(i, b"id").unwrap() == group.as_bytes())
                .unwrap();
            let pass = *pack.nodes[index].children.iter().find(|&&i| {
                pack.name(i) == b"SHADERGROUPPASS" && pack.integer(i, b"passConfigMask").unwrap() == 32
            }).unwrap();
            assert_eq!(pack.string(pass, b"cullFaceType").unwrap(), b"NONE");
            assert_eq!(reflection_cutoff(&pack, pass).unwrap(), Some(expected), "{group}");
        }
    }

    #[test]
    fn piece_writers_share_the_live_skin_and_retire_on_reset_or_sleep() {
        use bevy::ecs::entity_disabling::Disabled;
        use bevy::mesh::skinning::SkinnedMesh;
        let mut app = App::new();
        app.add_systems(PostUpdate, follow_pieces);
        let world = app.world_mut();
        let view = world.spawn((PlanarView, Camera::default())).id();
        let joint = world.spawn(Transform::IDENTITY).id();
        let source = world
            .spawn((
                PieceMaterial(Handle::default()),
                Mesh3d::default(),
                Transform::IDENTITY,
                SkinnedMesh {
                    inverse_bindposes: Handle::default(),
                    joints: vec![joint],
                },
                Visibility::Hidden,
            ))
            .id();
        let rigid = world
            .spawn((
                PieceMaterial(Handle::default()),
                Mesh3d::default(),
                Transform::IDENTITY,
                Visibility::Hidden,
            ))
            .id();
        let mut copies =
            world.query_filtered::<(Entity, &Transform, Option<&SkinnedMesh>), With<PieceCopy>>();
        let count = |world: &mut World, n| {
            world.run_schedule(PostUpdate);
            assert_eq!(
                world
                    .query_filtered::<Entity, With<PieceCopy>>()
                    .iter(world)
                    .count(),
                n
            );
        };
        count(world, 0);
        world.entity_mut(source).insert(Visibility::Inherited);
        count(world, 1);
        let (copy, _, skin) = copies.single(world).unwrap();
        assert_eq!(skin.unwrap().joints, [joint]);
        assert!(
            world
                .get::<bevy::camera::visibility::NoFrustumCulling>(copy)
                .is_some()
        );
        let pose = Transform::from_xyz(10., 4., -6.).with_rotation(Quat::from_rotation_x(0.7));
        world.entity_mut(source).insert(pose);
        world.entity_mut(rigid).insert(Visibility::Inherited);
        count(world, 2);
        assert_eq!(*world.get::<Transform>(copy).unwrap(), pose);
        world.entity_mut(source).insert(Disabled);
        count(world, 1);
        assert!(copies.single(world).unwrap().2.is_none());
        world.get_mut::<Camera>(view).unwrap().is_active = false;
        count(world, 0);
        world.entity_mut(source).remove::<Disabled>();
        count(world, 0);
        world.get_mut::<Camera>(view).unwrap().is_active = true;
        count(world, 2);
        world.entity_mut(source).insert(Visibility::Hidden);
        world.despawn(rigid);
        count(world, 0);
        assert!(world.get::<Transform>(joint).is_some());
        world.entity_mut(source).insert(Visibility::Inherited);
        count(world, 1);
        world.despawn(view);
        count(world, 0);
    }

    #[test]
    fn distant_types_use_their_own_frustum_and_the_same_range_metric() {
        use crate::ornament_lod::ReflectionPlacement;
        let cull = PlanarCull::new(
            &Transform::IDENTITY,
            &PlanarProjection {
                fov: 52f32.to_radians(),
                size: Vec2::new(320., 256.),
            },
        );
        let visible =
            |part| cull.accepts(part, Some(&[false])) && in_range(part, cull.eye, cull.forward);
        let mut p = ReflectionPlacement {
            id: 0,
            min: Vec3::new(-2., -2., -350.),
            max: Vec3::new(2., 2., -305.),
            range: 500.,
            distant: None,
        };
        assert!(!visible(p));
        assert!(!cull.accepts(p, None));
        p.distant = Some(500.);
        assert!(visible(p));
        p.range = 70.;
        assert!(cull.accepts(p, None));
        assert!(!visible(p));
        p.min.z -= 300.;
        p.max.z -= 300.;
        p.range = 750.;
        assert!(!cull.accepts(p, None));
        p.distant = Some(750.);
        assert!(visible(p));
        p.min.x += 500.;
        p.max.x += 500.;
        assert!(!cull.accepts(p, None));
    }
    #[test]
    fn mirrored_frustum_uses_world_boxes_and_resized_aspect() {
        let view = Transform::from_xyz(2., 4., 1.);
        let mut lens = PlanarProjection {
            fov: 90f32.to_radians(),
            size: Vec2::splat(100.),
        };
        let visible = |lens: &PlanarProjection, x: f32, depth: f32| {
            let centre = view.translation + Vec3::new(x, 0., -depth);
            PlanarCull::new(&view, lens).intersects(centre - Vec3::ONE, centre + Vec3::ONE)
        };
        assert!(!visible(&lens, 0., -2.));
        assert!(visible(&lens, 11., 10.));
        assert!(!visible(&lens, -13., 10.));
        assert!(visible(&lens, 0., 201.));
        assert!(!visible(&lens, 0., 201.1));
        lens.size.x *= 2.;
        assert!(visible(&lens, -13., 10.));
    }

    #[test]
    fn reflected_props_follow_break_restart_camera_and_orphaning() {
        let mut app = App::new();
        app.add_systems(Update, select_props);
        let view = app
            .world_mut()
            .spawn((
                Camera::default(),
                Transform::IDENTITY,
                PlanarView,
                Projection::custom(PlanarProjection {
                    fov: 52f32.to_radians(),
                    size: Vec2::new(320., 256.),
                }),
            ))
            .id();
        let owner = app
            .world_mut()
            .spawn((crate::dynamic_props::IntactProp(7), Visibility::Inherited))
            .id();
        let mut spawn = |source: Option<Entity>| {
            let placement = crate::ornament_lod::ExternalPlacement {
                transform: Mat4::from_translation(Vec3::NEG_Z * 72.),
                breakable: source.map(|_| 7),
                min: Vec3::new(-1., -1., -75.),
                max: Vec3::new(1., 1., -69.),
                range: 70.,
            };
            app.world_mut()
                .spawn((
                    PropCopy {
                        owner: source,
                        placement,
                    },
                    Visibility::Hidden,
                ))
                .id()
        };
        let breakable = spawn(Some(owner));
        let fixed = spawn(None);
        let check = |app: &mut App, expected| {
            app.world_mut().run_schedule(Update);
            assert_eq!(
                [breakable, fixed]
                    .map(|id| *app.world().get::<Visibility>(id).unwrap() == Visibility::Visible),
                expected
            );
        };
        check(&mut app, [true, true]);
        *app.world_mut().get_mut::<Visibility>(owner).unwrap() = Visibility::Hidden;
        check(&mut app, [false, true]);
        *app.world_mut().get_mut::<Visibility>(owner).unwrap() = Visibility::Inherited;
        check(&mut app, [true, true]);
        app.world_mut()
            .get_mut::<Transform>(view)
            .unwrap()
            .translation = Vec3::Z;
        check(&mut app, [false, false]);
        app.world_mut()
            .get_mut::<Transform>(view)
            .unwrap()
            .translation = Vec3::ZERO;
        app.world_mut().despawn(owner);
        check(&mut app, [false, true]);
        app.world_mut().get_mut::<Camera>(view).unwrap().is_active = false;
        check(&mut app, [false, false]);
    }

    #[test]
    fn mirrored_writer_keeps_the_same_side_of_a_facade() {
        use bevy::pbr::MeshPipelineKey;

        let lens = PlanarProjection {
            fov: 52f32.to_radians(),
            size: Vec2::new(320., 256.),
        };
        let eye = Transform::from_xyz(0., 2., 0.);
        let mirror = mirrored(&eye, 0.);
        let project = |clip: Mat4, camera: Transform| {
            let m = clip * camera.to_matrix().inverse();
            let [a, b, c] = [
                Vec3::new(-1., 1., -8.),
                Vec3::new(1., 1., -8.),
                Vec3::new(-1., 3., -8.),
            ]
            .map(|p| m.project_point3(p).truncate());
            if (b - a).perp_dot(c - a) > 0. {
                Face::Front
            } else {
                Face::Back
            }
        };
        let normal = Mat4::perspective_infinite_reverse_rh(lens.fov, 1.25, NEAR);
        let front = project(normal, eye);
        let reflected = project(lens.get_clip_from_view(), mirror);
        assert_ne!(front, reflected);
        for (view, visible) in [
            (MeshPipelineKey::empty(), front),
            (MeshPipelineKey::INVERT_CULLING, reflected),
        ] {
            assert_ne!(writer_culling(false, view).unwrap(), visible);
            assert_eq!(writer_culling(true, view), None);
        }
    }

    #[test]
    fn reflected_depth_uses_the_near_box_side_and_keeps_authored_range() {
        let part = crate::ornament_lod::ReflectionPlacement {
            id: 1,
            min: Vec3::new(85., -5., -213.),
            max: Vec3::new(95., 5., -197.),
            range: 450.,
            distant: None,
        };
        let eye = Vec3::ZERO;
        assert!(in_range(part, eye, Vec3::NEG_Z));
        assert!(!in_range(part, Vec3::Z * 4., Vec3::NEG_Z));
        assert!(!in_range(part, eye, (part.min + part.max).normalize()));
        assert!(!in_range(
            crate::ornament_lod::ReflectionPlacement {
                range: 150.,
                ..part
            },
            eye,
            Vec3::NEG_Z,
        ));
        assert!(in_range(part, Vec3::NEG_Z * 412., Vec3::Z));
        assert!(!in_range(part, Vec3::NEG_Z * 414., Vec3::Z));
    }

    #[test]
    fn reflected_view_tracks_camera_cuts_and_render_resolution() {
        let mut app = App::new();
        let mut images = Assets::<Image>::default();
        let raw = target(&mut images, "test raw", UVec2::ONE);
        let filtered = target(&mut images, "test filtered", UVec2::ONE);
        app.insert_resource(images)
            .insert_resource(Planar {
                raw: raw.clone(),
                filtered: filtered.clone(),
                blur: filter::BlurLengths {
                    horizontal: 1.,
                    vertical: 1.,
                },
                reference_plane: Some(5.),
                origin: 0.,
                visibility: None,
            })
            .add_systems(Update, (follow, resize).chain());
        let viewer = app
            .world_mut()
            .spawn((Camera::default(), crate::ViewerCamera))
            .id();
        let reflected = app
            .world_mut()
            .spawn((
                Camera::default(),
                PlanarView,
                Transform::default(),
                Projection::custom(PlanarProjection {
                    fov: 1.,
                    size: Vec2::ONE,
                }),
            ))
            .id();
        for (height, size, fov) in [
            (7., UVec2::new(1920, 1080), 0.9),
            (12., UVec2::new(960, 540), 1.2),
        ] {
            let pose = Transform::from_xyz(3., height, -2.).with_rotation(Quat::from_euler(
                EulerRot::YXZ,
                0.6,
                -0.2,
                0.15,
            ));
            app.world_mut().entity_mut(viewer).insert((
                pose,
                MainPassResolutionOverride(size),
                Projection::Perspective(PerspectiveProjection { fov, ..default() }),
            ));
            app.update();
            let world = app.world();
            let image = world.resource::<Assets<Image>>();
            assert_eq!(image.get(&raw).unwrap().size(), size / 4);
            assert_eq!(image.get(&filtered).unwrap().size(), size / 4);
            let mirror = world.get::<Transform>(reflected).unwrap();
            assert_eq!(mirror.translation, Vec3::new(3., 10. - height, -2.));
            let flip = Vec3::new(1., -1., 1.);
            assert!(
                mirror
                    .forward()
                    .as_vec3()
                    .abs_diff_eq(pose.forward().as_vec3() * flip, 1e-5)
            );
            assert!(
                mirror
                    .up()
                    .as_vec3()
                    .abs_diff_eq(pose.up().as_vec3() * flip, 1e-5)
            );
            let Projection::Custom(lens) = world.get::<Projection>(reflected).unwrap() else {
                panic!()
            };
            assert_eq!(lens.get::<PlanarProjection>().unwrap().fov, fov);
        }
        app.world_mut().get_mut::<Camera>(viewer).unwrap().is_active = false;
        app.update();
        assert!(!app.world().get::<Camera>(reflected).unwrap().is_active);
    }

    #[test]
    fn reflected_view_and_images_use_the_resized_window_on_the_same_frame() {
        use bevy::{
            render::{camera::camera_system, texture::ManualTextureViews},
            window::{PrimaryWindow, WindowCreated, WindowResized, WindowScaleFactorChanged},
        };
        let mut app = App::new();
        let mut images = Assets::<Image>::default();
        let raw = target(&mut images, "test raw", UVec2::ONE);
        let filtered = target(&mut images, "test filtered", UVec2::ONE);
        app.insert_resource(images)
            .insert_resource(Planar {
                raw: raw.clone(),
                filtered: filtered.clone(),
                blur: filter::BlurLengths {
                    horizontal: 1.,
                    vertical: 1.,
                },
                reference_plane: Some(0.),
                origin: 0.,
                visibility: None,
            })
            .init_resource::<ManualTextureViews>()
            .add_message::<AssetEvent<Image>>()
            .add_message::<WindowCreated>()
            .add_message::<WindowResized>()
            .add_message::<WindowScaleFactorChanged>()
            .add_systems(Startup, spawn)
            .add_systems(
                PostUpdate,
                (
                    follow.before(CameraUpdateSystems),
                    camera_system.in_set(CameraUpdateSystems),
                    resize.after(CameraUpdateSystems),
                ),
            );
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        let viewer = app
            .world_mut()
            .spawn((
                Camera::default(),
                RenderTarget::default(),
                crate::ViewerCamera,
                Projection::Perspective(PerspectiveProjection {
                    fov: 1.,
                    ..default()
                }),
                Transform::default(),
            ))
            .id();
        for (width, height, render) in [
            (960, 540, None),
            (1279, 769, None),
            (1280, 800, Some(UVec2::new(864, 488))),
            (1280, 800, None),
        ] {
            let world = app.world_mut();
            world
                .get_mut::<Window>(window)
                .unwrap()
                .resolution
                .set_physical_resolution(width, height);
            world.write_message(WindowResized {
                window,
                width: width as f32,
                height: height as f32,
            });
            if let Some(size) = render {
                world
                    .entity_mut(viewer)
                    .insert(MainPassResolutionOverride(size));
            } else {
                world
                    .entity_mut(viewer)
                    .remove::<MainPassResolutionOverride>();
            }
            app.update();
            let world = app.world_mut();
            let expected = render.unwrap_or(UVec2::new(width, height)) / 4;
            let mirror = world
                .query_filtered::<&Camera, With<PlanarView>>()
                .single(world)
                .unwrap();
            assert_eq!(mirror.physical_viewport_size(), Some(expected));
            assert_eq!(
                mirror.clip_from_view(),
                PlanarProjection {
                    fov: 1.,
                    size: expected.as_vec2(),
                }
                .get_clip_from_view()
            );
            for handle in [&raw, &filtered] {
                assert_eq!(
                    world
                        .resource::<Assets<Image>>()
                        .get(handle)
                        .unwrap()
                        .size(),
                    expected
                );
            }
        }
    }
}
