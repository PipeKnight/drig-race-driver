//! Authored vehicle optics, with encoded blending on compatible main views.
use super::{
    DISPLAY_ROWS, Environment, ExteriorGrill, ExteriorWindow, HasOverlay, Overlay, Reflective,
    SourceFinishLight, Tuning, VEHICLE_DISPLAY,
};
use crate::lamp_association::{BankKey, OpticalKind as Kind, Package};
use crate::track_surface::{NormalBasis, SOURCE_BINORMAL, SOURCE_TANGENT};
use grid_formats::track_lighting::Fog;
use bevy::{
    asset::{AssetEvent, AssetEventSystems, UntypedAssetId, uuid_handle},
    core_pipeline::oit::OrderIndependentTransparencySettings,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    platform::collections::HashMap,
    mesh::{MeshTag, MeshVertexAttribute, MeshVertexBufferLayoutRef},
    pbr::{
        ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
        MaterialExtractionSystems, MeshExtractionSystems, MeshPipelineKey,
        MeshesToReextractNextFrame, RenderMaterialBindings,
        RenderMaterialInstance, RenderMaterialInstances,
    },
    prelude::*,
    render::{
        Extract, ExtractSchedule, RenderApp,
        camera::{DirtySpecializationSystems, DirtySpecializations},
        render_resource::{
            AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, ColorWrites,
            CompareFunction, Face, FragmentState, RenderPipelineDescriptor, ShaderType,
            SpecializedMeshPipelineError, VertexFormat,
        },
        renderer::RenderDevice,
        sync_world::{MainEntity, MainEntityHashMap, MainEntityHashSet},
    },
    shader::{ShaderDefVal, ShaderRef},
};
use std::{collections::BTreeMap, ops::Range, path::PathBuf};

#[path = "encoded_lamp_owner.rs"]
pub(crate) mod encoded_lamp_owner;
#[path = "day_mask.rs"]
pub(crate) mod day_mask;

const SHADER: Handle<Shader> = uuid_handle!("e58fa70d-5b13-422a-9c55-7134a9eb2be5");
/// The timeline light and the cabin's timeline fog, shared by every authored
/// optics material (see [`shared_light_bytes`]).
const SHARED_LIGHT: Handle<Image> = uuid_handle!("3f6c2b8e-9d41-4a7f-b2e5-0c8d7a16e953");
/// Texels of [`SHARED_LIGHT`]: four light rows, the fog colour row and the fog range row.
const SHARED_LIGHT_TEXELS: u32 = 24;
/// The lamp program's alpha test: GREATER 0.5.
pub(crate) const CUTOFF: f32 = (127.0_f32 / 255.0).next_up();
pub(crate) const SAVED_NORMAL: MeshVertexAttribute =
    MeshVertexAttribute::new("LampSavedNormal", 0x4c50_4e4d, VertexFormat::Float32x3);
const LAMP_BASIS: &str = "GRID_LAMP_SAVED_BASIS";

fn normals_enabled(kind: Kind) -> bool {
    let variable = match kind {
        Kind::Pod => "GRID_ORDINARY_LAMP_POD_NORMAL",
        Kind::Cover => "GRID_ORDINARY_LAMP_COVER_NORMAL",
    };
    crate::dev::var(variable).as_deref() != Ok("off")
}

/// Keep the independently authored axes in joint space for the typed optics
/// receiver and mapped reflections. Stock shading still uses its own (possibly deformed) mesh normal.
pub(crate) fn retain_lamp_basis(
    mesh: &mut Mesh,
    source: &grid_formats::mesh::Mesh<'_>,
    vertices: Range<usize>,
    material: &[u8],
    staged: bool,
) {
    if !staged && !crate::lamp_association::optical_material(material).is_some_and(normals_enabled) {
        return;
    }
    let (Some(uv), Some(normal)) = (
        source.texcoords.get(vertices.clone()),
        source.normals.get(vertices.clone()),
    ) else {
        return;
    };
    if !uv.iter().flatten().all(|value| value.is_finite())
        || mesh.attribute(Mesh::ATTRIBUTE_UV_1).is_none()
    {
        return;
    }
    // Identity preserves the saved skew and zero tangent/binormal entries.
    if let Some(basis) = NormalBasis::from_draw(source, vertices, &Mat4::IDENTITY.to_cols_array()) {
        basis.insert(mesh);
        mesh.insert_attribute(SAVED_NORMAL, crate::vertex_basis::directions(normal));
    }
}

#[derive(Clone, Copy, Debug)]
enum Mode {
    Control,
    Pod,
    Cover,
    Both,
}

impl Mode {
    fn uses(self, kind: Kind) -> bool {
        matches!(
            (self, kind),
            (Self::Both, _) | (Self::Pod, Kind::Pod) | (Self::Cover, Kind::Cover)
        )
    }
}

#[derive(Resource)]
pub(crate) struct Settings {
    mode: Mode,
    windows: bool,
    cabin_specular: Option<Vec2>,
    static_fog: Option<Fog>,
    root: PathBuf,
    tuning: Tuning,
}

#[derive(Component)]
pub(crate) struct Cabin;

impl Cabin {
    pub(crate) fn attach(entity: &mut EntityCommands<'_>, material: &str) {
        if crate::part_model(material).is_some()
            && material.split_once('/').is_some_and(|(_, name)| name == "Cabin")
        {
            entity.insert(Self);
        }
    }
}

#[derive(Component, Clone)]
pub(crate) struct Source {
    kind: Kind,
    diffuse: Handle<Image>,
    packed: Handle<Image>,
    normal: Option<Handle<Image>>,
    environment: Vec4,
    fresnel: Vec4,
    specular: Vec4,
}

pub(crate) fn discard_unused_pod_basis(mesh: &mut Mesh, source: Option<&Source>, mapped: bool) {
    if !mapped && source.is_none_or(|source| source.normal.is_none())
        && mesh.remove_attribute(SAVED_NORMAL).is_some()
        && !super::paint_normal::AXES.iter().any(|axis| mesh.contains_attribute(*axis))
    {
        // Paint uses the same two axes with its own tier-specific normal.
        mesh.remove_attribute(SOURCE_TANGENT);
        mesh.remove_attribute(SOURCE_BINORMAL);
    }
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum BankRole {
    Diffuse,
    Normal,
    Packed,
}

#[derive(Default)]
pub(crate) struct Banks(BTreeMap<(BankKey, BankRole), Result<Handle<Image>, String>>);

impl Banks {
    fn image(
        &mut self,
        settings: &Settings,
        key: BankKey,
        role: BankRole,
        images: &mut Assets<Image>,
    ) -> Result<Handle<Image>, String> {
        self.0
            .entry((key.clone(), role))
            .or_insert_with(|| {
                let dds = match role {
                    BankRole::Packed => crate::lamp_signals::read_packed_light_dds(&settings.root, &key),
                    _ => crate::lamp_signals::read_bank_dds(&settings.root, &key),
                }?;
                let mut descriptor = ImageSamplerDescriptor::linear();
                descriptor.set_address_mode(ImageAddressMode::Repeat);
                let sampler = ImageSampler::Descriptor(descriptor);
                let image = match role {
                    BankRole::Diffuse => crate::texture_upload::image(&dds, sampler, default()),
                    _ => crate::texture_upload::image_linear(&dds, sampler, default()),
                }
                .map_err(|error| error.to_string())?;
                Ok(images.add(image))
            })
            .clone()
    }
}

impl Settings {
    pub(crate) fn resolve<'a>(
        &self,
        packages: impl IntoIterator<Item = &'a Package>,
        part: &crate::Part,
        images: &mut Assets<Image>,
        banks: &mut Banks,
    ) -> Option<Source> {
        let result = (|| -> Result<Option<Source>, String> {
            let mut receipt = None;
            for package in packages {
                if let Some(candidate) = package.optical_receipt(part)?
                    && receipt.replace(candidate).is_some()
                {
                    return Err("ambiguous geometry package".into());
                }
            }
            let Some(receipt) = receipt else {
                return Ok(None);
            };
            let record = self
                .tuning
                .record(&receipt.material)
                .ok_or("no installed tuning record for admitted material")?;
            if !record
                .iter()
                .chain(&receipt.environment)
                .all(|value| value.is_finite())
                || record[6] <= 0.
            {
                return Err("invalid source optical controls".into());
            }
            let normal_key = if normals_enabled(receipt.kind) && self.mode.uses(receipt.kind) {
                if part.mesh.attribute(SAVED_NORMAL).is_none() {
                    return Err("missing or nonfinite saved lamp frame, UV or normal control".into());
                }
                Some(receipt.normal.as_ref().map_err(Clone::clone)?
                    .as_ref().ok_or("missing bank-authenticated normal atlas")?)
            } else {
                None
            };
            let normal = normal_key
                .map(|key| banks.image(self, key.clone(), BankRole::Normal, images))
                .transpose()?;
            let diffuse = banks.image(self, receipt.diffuse.clone(), BankRole::Diffuse, images)?;
            let packed = banks.image(self, receipt.packed.clone(), BankRole::Packed, images)?;
            println!(
                "lamp_linear_receipt geometry={:?} lod={} palette={} material={:?} kind={:?} diffuse={:?} packed={:?} normal={:?}",
                receipt.geometry,
                receipt.lod,
                receipt.palette,
                receipt.material,
                receipt.kind,
                receipt.diffuse,
                receipt.packed,
                normal_key,
            );
            Ok(Some(Source {
                kind: receipt.kind,
                diffuse,
                packed,
                normal,
                environment: Vec3::from_array(receipt.environment).extend(record[6]),
                fresnel: Vec4::new(record[7], record[8], super::FLOORS.x, super::FLOORS.y),
                specular: Vec4::new(record[0], record[1], record[5], 0.),
            }))
        })();
        result.unwrap_or_else(|error| {
            eprintln!("lamp_linear_stock part={:?} reason={error}", part.name);
            None
        })
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
#[data(50, Parameters, binding_array(101))]
#[bindless(index_table(range(50..64), binding(100)))]
#[bind_group_data(OpticsPipelineKey)]
pub struct LampOptics {
    #[texture(51, dimension = "cube")]
    #[sampler(52)]
    cube: Handle<Image>,
    #[texture(53)]
    #[sampler(54)]
    packed: Handle<Image>,
    #[texture(55)]
    #[sampler(56)]
    normal: Option<Handle<Image>>,
    #[texture(57, dimension = "cube")]
    #[sampler(58)]
    packed_cube: Option<Handle<Image>>,
    #[texture(59)]
    packed_validity: Option<Handle<Image>>,
    /// Always [`SHARED_LIGHT`]. The shader reads it when `parameters.light`
    /// carries the timeline marker.
    #[texture(60)]
    shared_light: Handle<Image>,
    #[texture(61)]
    vehicle_display: Handle<Image>,
    #[texture(62)]
    cockpit_ownership: Handle<Image>,
    #[texture(63)]
    cabin_depth: Handle<Image>,
    parameters: Parameters,
}

#[derive(Clone, Copy, Debug, PartialEq, ShaderType)]
pub struct Parameters {
    environment: Vec4,
    fresnel: Vec4,
    specular: Vec4,
    light: SourceFinishLight,
    fog: Vec4,
    /// Bit 0 selects carglass optics; bit 1 enables the resolved S2 dust map.
    window: u32,
    cube_mode: u32,
    cabin: u32,
}

impl From<&LampOptics> for Parameters {
    fn from(material: &LampOptics) -> Self {
        material.parameters
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OpticsPipelineKey {
    saved_basis: bool,
    cabin: bool,
    player_cabin: bool,
}

impl From<&LampOptics> for OpticsPipelineKey {
    fn from(material: &LampOptics) -> Self {
        Self {
            saved_basis: material.normal.is_some(),
            cabin: material.parameters.cabin != 0,
            player_cabin: material.parameters.cabin == 2,
        }
    }
}

type Material = ExtendedMaterial<StandardMaterial, LampOptics>;

impl MaterialExtension for LampOptics {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let multisampled = descriptor.multisample.count > 1;
        if key.bind_group_data.player_cabin
            && key.mesh_key.intersects(MeshPipelineKey::DEPTH_PREPASS
                | MeshPipelineKey::NORMAL_PREPASS | MeshPipelineKey::MOTION_VECTOR_PREPASS)
            && descriptor.fragment.as_ref().is_none_or(|f| f.shader.id() != SHADER.id())
        {
            let fragment = descriptor.fragment.get_or_insert_with(|| FragmentState {
                shader: crate::cockpit::ownership::DEPTH,
                shader_defs: descriptor.vertex.shader_defs.clone(),
                ..default()
            });
            fragment.shader_defs.push("GRID_COCKPIT_PRIORITY".into());
            if multisampled {
                fragment.shader_defs.push("GRID_COCKPIT_MSAA".into());
            }
        }
        // Stock StandardMaterial also specializes the pod's prepass/shadow.
        // Their alpha coverage and culling come from the same cloned base.
        let Some(fragment) = descriptor
            .fragment
            .as_mut()
            .filter(|fragment| fragment.shader.id() == SHADER.id())
        else {
            return Ok(());
        };
        if key.bind_group_data.cabin {
            descriptor.label = Some("grid_cabin_basic".into());
            fragment.shader_defs.push("GRID_CABIN_BASIC".into());
            if key.bind_group_data.player_cabin {
                fragment.shader_defs.push("GRID_COCKPIT_PRIORITY".into());
                if multisampled {
                    fragment.shader_defs.push("GRID_COCKPIT_MSAA".into());
                }
            }
            if descriptor.multisample.count == 1 {
                fragment.shader_defs.push("GRID_CABIN_INTEGER_UV".into());
            }
            // The opaque Cabin still uses its stock depth, alpha and culling.
            return Ok(());
        }
        let cover = key
            .mesh_key
            .intersection(MeshPipelineKey::BLEND_RESERVED_BITS)
            == MeshPipelineKey::BLEND_ALPHA;
        if key.bind_group_data.saved_basis && specialize_lamp_basis(&mut descriptor.vertex, layout)? {
            fragment.shader_defs.push(LAMP_BASIS.into());
            static POD: std::sync::Once = std::sync::Once::new();
            static COVER: std::sync::Once = std::sync::Once::new();
            if cover {
                COVER.call_once(|| println!("authored_lamp_cover normal_basis=saved"));
            } else {
                POD.call_once(|| println!("authored_lamp_pod normal_basis=saved"));
            }
        }
        descriptor.label = Some(
            if cover {
                "grid_linear_lamp_cover"
            } else {
                "grid_linear_lamp_pod"
            }
            .into(),
        );
        if let Some(Some(target)) = fragment.targets.first_mut() {
            if cover {
                fragment.shader_defs.push("GRID_LINEAR_LAMP_COVER".into());
                if descriptor.multisample.count == 1 {
                    fragment.shader_defs.push("GRID_WINDOW_INTEGER_PHASE".into());
                }
                let component = BlendComponent {
                    src_factor: BlendFactor::SrcAlpha,
                    dst_factor: BlendFactor::OneMinusSrcAlpha,
                    operation: BlendOperation::Add,
                };
                target.blend = Some(BlendState {
                    color: component,
                    alpha: component,
                });
                target.write_mask = ColorWrites::ALL;
            } else {
                if descriptor.multisample.count == 1 {
                    fragment.shader_defs.push("GRID_POD_INTEGER_UV".into());
                }
                target.blend = None;
                target.write_mask = ColorWrites::RED | ColorWrites::GREEN | ColorWrites::BLUE;
            }
        }
        descriptor.multisample.alpha_to_coverage_enabled = false;
        if let Some(depth) = descriptor.depth_stencil.as_mut() {
            depth.depth_compare = Some(CompareFunction::GreaterEqual);
            depth.depth_write_enabled = Some(true);
        }
        Ok(())
    }
}

fn specialize_lamp_basis(
    vertex: &mut bevy::render::render_resource::VertexState,
    layout: &MeshVertexBufferLayoutRef,
) -> Result<bool, SpecializedMeshPipelineError> {
    let has = |name| vertex.shader_defs.iter().any(
        |def| matches!(def, ShaderDefVal::Bool(key, true) if key == name),
    );
    if ["SKINNED", "MORPH_TARGETS", "PREPASS_PIPELINE", "MESHLET_MESH_MATERIAL_PASS"]
        .into_iter().any(has)
        || !["VERTEX_POSITIONS", "VERTEX_NORMALS", "VERTEX_UVS_A", "VERTEX_UVS_B"]
            .into_iter().all(has)
        || ![SOURCE_TANGENT, SOURCE_BINORMAL, SAVED_NORMAL]
            .into_iter().all(|axis| layout.0.contains(axis.id))
    {
        return Ok(false);
    }
    let extra = layout.0.get_layout(&[
        SOURCE_TANGENT.at_shader_location(8),
        SOURCE_BINORMAL.at_shader_location(9),
        SAVED_NORMAL.at_shader_location(10),
    ])?;
    let Some(buffer) = vertex.buffers.first_mut() else {
        return Ok(false);
    };
    if buffer.array_stride != extra.array_stride
        || buffer.attributes.iter().any(|attribute| attribute.shader_location >= 8)
    {
        return Ok(false);
    }
    buffer.attributes.extend(extra.attributes);
    vertex.shader = SHADER;
    vertex.entry_point = Some("lamp_vertex".into());
    vertex.shader_defs.push(LAMP_BASIS.into());
    Ok(true)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DrawKind {
    Pod,
    Cover,
    Window,
    Grill,
    Cabin,
}

impl DrawKind {
    fn is_glass(self) -> bool {
        matches!(self, Self::Window | Self::Grill)
    }
}

#[derive(Component)]
pub(crate) struct Draw {
    kind: DrawKind,
    source: AssetId<StandardMaterial>,
    material: Handle<Material>,
}

impl Draw {
    pub(crate) fn asset_id(&self) -> UntypedAssetId {
        self.material.id().untyped()
    }
}

pub(super) fn install(
    app: &mut App,
    root: &std::path::Path,
    source_windows: bool,
    static_fog: Option<Fog>,
) -> Result<(), Box<dyn std::error::Error>> {
    let diagnostic = crate::dev::var("GRID_ORDINARY_LAMP_LINEAR");
    let mode = match diagnostic.as_deref() {
        Ok("control") => Mode::Control,
        Ok("pod") => Mode::Pod,
        Ok("cover") => Mode::Cover,
        Ok("both") => Mode::Both,
        Err(_) => Mode::Both,
        Ok(_) => return Err("GRID_ORDINARY_LAMP_LINEAR needs control, pod, cover or both".into()),
    };
    let windows = diagnostic.is_err() && source_windows;
    let tuning = match Tuning::read(root) {
        Ok(tuning) => tuning,
        Err(error) if diagnostic.is_err() => {
            warn!("authored vehicle optics unavailable: {error}");
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    let light = app.world().get_resource::<SourceFinishLight>().copied().unwrap_or_default();
    app.world_mut()
        .resource_mut::<Assets<Image>>()
        .insert(SHARED_LIGHT.id(), shared_light_image(&light, static_fog))?;
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        SHADER.id(),
        Shader::from_wgsl(
            include_str!("lamp_linear_trial.wgsl"),
            "grid_lamp_linear_trial.wgsl",
        ),
    )?;
    let cabin_specular = tuning.record("Cabin").and_then(|[power, strength, ..]| {
        (diagnostic.is_err() && power.is_finite() && power > 0.
            && strength.is_finite() && strength >= 0.)
            .then_some(Vec2::new(power, strength))
    });
    app.insert_resource(Settings {
        mode,
        windows,
        cabin_specular,
        static_fog,
        root: root.into(),
        tuning,
    })
    .add_plugins(MaterialPlugin::<Material>::default())
    .add_systems(
        PostUpdate,
        sync.after(super::Systems).after(AssetEventSystems),
    );
    if diagnostic.is_err() || crate::dev::var("GRID_ORDINARY_LAMP_ENCODED").as_deref() == Ok("1") {
        encoded_lamp_owner::install_optics(app)?;
    }
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(
            ExtractSchedule,
            redirect
                .after(MaterialExtractionSystems)
                .after(DirtySpecializationSystems::Clear)
                .after(crate::pane_slab::redirect)
                .before(MeshExtractionSystems),
        );
    }
    Ok(())
}

/// The light every timeline material carries in place of the live one:
/// `back.w` marks it, and the shader then reads [`SHARED_LIGHT`].
fn timeline_marker() -> SourceFinishLight {
    SourceFinishLight { back: Vec4::W, ..Default::default() }
}

/// [`SHARED_LIGHT`]'s bytes: the light's sixteen floats as in the overlay's
/// finish light, then the cabin fog colour (colour x brightness, density cap)
/// and its range (reciprocal distance), zero without fog. One float per
/// `Rgba8Unorm` texel, rebuilt exactly by the shader.
fn shared_light_bytes(light: &SourceFinishLight, fog: Option<Fog>) -> Vec<u8> {
    let colour = fog.map_or(Vec4::ZERO, |fog| {
        (Vec3::from_array(fog.colour) * fog.brightness).extend(fog.density_cap)
    });
    let range = Vec4::new(fog.map_or(0., |fog| fog.distance.recip()), 0., 0., 0.);
    let mut bytes = super::finish_light_bytes(light);
    bytes.extend(colour.to_array().into_iter().chain(range.to_array()).flat_map(f32::to_le_bytes));
    bytes
}

fn shared_light_image(light: &SourceFinishLight, fog: Option<Fog>) -> Image {
    Image::new(
        bevy::render::render_resource::Extent3d { width: SHARED_LIGHT_TEXELS, height: 1, depth_or_array_layers: 1 },
        bevy::render::render_resource::TextureDimension::D2,
        shared_light_bytes(light, fog),
        bevy::render::render_resource::TextureFormat::Rgba8Unorm,
        bevy::asset::RenderAssetUsages::default(),
    )
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync(
    mut commands: Commands,
    config: Res<Settings>,
    light: Res<SourceFinishLight>,
    reflective: Res<Reflective>,
    cube: Option<Res<Environment>>,
    clock: (
        Option<Res<crate::timeline_lighting::TimelineLighting>>,
        Option<Res<crate::le_mans_event::LeMansEvent>>,
    ),
    device: Res<RenderDevice>,
    oit: Query<(), (With<Camera3d>, With<OrderIndependentTransparencySettings>)>,
    parts: Query<
        (
            Entity,
            Option<&Source>,
            Has<ExteriorWindow>,
            Has<ExteriorGrill>,
            Has<Cabin>,
            &MeshMaterial3d<StandardMaterial>,
            Option<&Draw>,
            Option<&crate::damage_parts::Original>,
            Has<crate::car_batch::LodPart>,
            Option<&crate::car_batch::Batch>,
            Has<crate::MovingPart>,
            Option<&crate::OpponentPart>,
            Option<&MeshTag>,
        ),
        Or<(With<Source>, With<ExteriorWindow>, With<ExteriorGrill>, With<Cabin>)>,
    >,
    stock: Res<Assets<StandardMaterial>>,
    mut authored: ResMut<Assets<Material>>,
    mut changed: MessageWriter<AssetEvent<Material>>,
    mut images: ResMut<Assets<Image>>,
    mut image_events: MessageReader<AssetEvent<Image>>,
    (mut window_images, mut cabin_images, mut shared_written): (
        Local<HashMap<AssetId<Image>, Handle<Image>>>,
        Local<HashMap<AssetId<Image>, Handle<Image>>>,
        Local<Vec<u8>>,
    ),
) {
    for event in image_events.read() {
        if let AssetEvent::Modified { id } | AssetEvent::Removed { id } = event {
            window_images.remove(id);
            cabin_images.remove(id);
        }
    }
    // ExtendedMaterial must agree on bindless mode for both halves (F881).
    let supported = oit.is_empty()
        && <StandardMaterial as AsBindGroup>::bindless_supported(&device)
            == <LampOptics as AsBindGroup>::bindless_supported(&device);
    let (timeline, event) = clock;
    let fog = timeline
        .and_then(|timeline| {
            let time = event.as_ref().map_or_else(crate::sky::static_start, |event| event.time_of_day);
            timeline.fog(time)
        })
        .or(config.static_fog);
    // A timeline light (and the cabin fog on the same clock) goes to one shared
    // texture; the materials keep a constant marker. Writing the light into
    // every material would re-prepare all of them and rewrite their bindless
    // slabs each frame while the clock runs (backlog row 181).
    let shared = light.back.w > 0.;
    if shared {
        let bytes = shared_light_bytes(&light, fog);
        if *shared_written != bytes && let Some(mut image) = images.get_mut(&SHARED_LIGHT) {
            image.data = Some(bytes.clone());
            *shared_written = bytes;
        }
    }
    let light = if shared { timeline_marker() } else { *light };
    let fog = if shared { None } else { fog };
    for (entity, source, window, grill, cabin, handle, current, original, loose_low, batch, moving, opponent, tag) in &parts {
        let input = cube.as_ref().zip(stock.get(handle.id())).and_then(|(cube, base)| {
            if !supported || (original.is_some() && !(cabin || window || grill)) {
                return None;
            }
            if let Some(source) = source {
                let kind = match source.kind {
                    Kind::Pod if matches!(base.alpha_mode, AlphaMode::Opaque | AlphaMode::Mask(_)) => {
                        DrawKind::Pod
                    }
                    Kind::Cover if base.alpha_mode == AlphaMode::Blend => DrawKind::Cover,
                    _ => return None,
                };
                let parameters = Parameters {
                    environment: source.environment,
                    fresnel: source.fresnel,
                    specular: source.specular,
                    light,
                    fog: Vec4::ZERO,
                    window: 0,
                    cube_mode: cube.cube_mode(),
                    cabin: 0,
                };
                return config.mode.uses(source.kind).then_some((
                    cube, base, kind, &source.diffuse, &source.packed, source.normal.as_ref(), parameters,
                ));
            }
            if cabin && base.alpha_mode == AlphaMode::Opaque {
                let diffuse = base.base_color_texture.as_ref()?;
                let parameters = Parameters {
                    environment: Vec3::ZERO.extend(fog.map_or(0., |fog| fog.distance.recip())),
                    fresnel: Vec4::ZERO,
                    specular: config.cabin_specular?.extend(0.).extend(0.),
                    light,
                    fog: fog.map_or(Vec4::ZERO, |fog| {
                        (Vec3::from_array(fog.colour) * fog.brightness).extend(fog.density_cap)
                    }),
                    window: 0,
                    cube_mode: cube.cube_mode(),
                    cabin: if moving && opponent.is_none() { 2 } else { 1 },
                };
                return Some((cube, base, DrawKind::Cabin, diffuse, diffuse, None, parameters));
            }
            if !(window || grill) || !config.windows || base.alpha_mode != AlphaMode::Blend {
                return None;
            }
            let source = original.map_or(handle.id(), |part| part.0.id());
            let response = reflective.0.get(&source)?;
            let controls = response.controls;
            let glass_dust = response.glass_dust(loose_low || batch.is_some_and(|batch| batch.level > 0));
            if grill && !controls.glass_dust {
                return None;
            }
            let lighting = controls.lighting?;
            let diffuse = base.base_color_texture.as_ref()?;
            let parameters = Parameters {
                environment: controls.colour.extend(controls.power),
                fresnel: Vec4::new(controls.min, controls.max, controls.floors.x, controls.floors.y),
                specular: lighting.specular.extend(0.).extend(0.),
                light,
                fog: Vec4::ZERO,
                window: if glass_dust.is_some() { 3 } else { 1 },
                cube_mode: cube.cube_mode(),
                cabin: 0,
            };
            let kind = if window { DrawKind::Window } else { DrawKind::Grill };
            Some((cube, base, kind, diffuse, glass_dust.unwrap_or(diffuse), None, parameters))
        });
        let Some((cube, base, kind, diffuse, packed, normal, parameters)) = input else {
            if current.is_some() {
                commands.entity(entity).remove::<Draw>();
            }
            continue;
        };
        let packed_cube = cube.current_packed.as_ref().map(|packed| &packed.cube);
        let packed_validity = cube.current_packed.as_ref().map(|packed| &packed.validity);
        if kind.is_glass() {
            let car = batch.map(|part| part.car).or_else(|| opponent.map(|part| part.car))
                .or_else(|| moving.then_some(0));
            let display_tag = car.filter(|&car| car < DISPLAY_ROWS - 1)
                .map_or(0, |car| (car as u32 + 1) << 3);
            if tag.is_none_or(|tag| tag.0 != display_tag) {
                commands.entity(entity).insert(MeshTag(display_tag));
            }
        }
        let diffuse = if kind.is_glass() {
            if !window_images.contains_key(&diffuse.id())
                && let Some(mut window) = images.get(diffuse).cloned()
                && window.data.is_some()
            {
                // This copy retains the diffuse bytes and format. The authored window
                // writer uses a different sampler than the stock material.
                let mut sampler = ImageSamplerDescriptor::linear();
                sampler.set_address_mode(ImageAddressMode::Repeat);
                window.sampler = ImageSampler::Descriptor(sampler);
                println!("source_window_diffuse sampler={:?}", window.sampler);
                window_images.insert(diffuse.id(), images.add(window));
            }
            window_images.get(&diffuse.id()).unwrap_or(diffuse)
        } else if kind == DrawKind::Cabin {
            if !cabin_images.contains_key(&diffuse.id())
                && let Some(mut encoded) = images.get(diffuse).and_then(crate::texture_upload::encoded_colour_copy)
            {
                // fp_basic filters the encoded diffuse atlas, wrap/trilinear/1×.
                let mut sampler = ImageSamplerDescriptor::linear();
                sampler.set_address_mode(ImageAddressMode::Repeat);
                encoded.sampler = ImageSampler::Descriptor(sampler);
                cabin_images.insert(diffuse.id(), images.add(encoded));
            }
            let Some(encoded) = cabin_images.get(&diffuse.id()) else {
                if current.is_some() {
                    commands.entity(entity).remove::<Draw>();
                }
                continue;
            };
            encoded
        } else {
            diffuse
        };
        if let Some(current) = current.filter(|draw| {
            draw.source == handle.id()
                && draw.kind == kind
                && authored
                    .get(&draw.material)
                    .is_some_and(|material| {
                        material.extension.normal.as_ref() == normal
                            && material.extension.packed == *packed
                            && (!(kind.is_glass() || kind == DrawKind::Cabin)
                                || material.base.base_color_texture.as_ref() == Some(diffuse))
                    })
        }) {
            if authored.get(&current.material).is_some_and(|material| {
                material.extension.parameters == parameters
                    && material.extension.cube == cube.image
                    && material.extension.packed_cube.as_ref() == packed_cube
                    && material.extension.packed_validity.as_ref() == packed_validity
                    && material.base.emissive == base.emissive
                    && material.base.emissive_texture == base.emissive_texture
                    && material.base.emissive_exposure_weight == base.emissive_exposure_weight
            }) {
                continue;
            }
            if let Some(material) = authored.get_mut_untracked(&current.material) {
                material.extension.parameters = parameters;
                material.extension.cube = cube.image.clone();
                material.extension.packed_cube = packed_cube.cloned();
                material.extension.packed_validity = packed_validity.cloned();
                material.base.emissive = base.emissive;
                material.base.emissive_texture = base.emissive_texture.clone();
                material.base.emissive_exposure_weight = base.emissive_exposure_weight;
                // AssetEventSystems already ran. Match pane_slab's same-frame copy.
                changed.write(AssetEvent::Modified {
                    id: current.material.id(),
                });
                continue;
            }
        }
        let mut base = base.clone();
        base.base_color_texture = Some(diffuse.clone());
        base.base_color = Color::WHITE;
        if kind != DrawKind::Cabin {
            base.alpha_mode = if kind == DrawKind::Pod {
                AlphaMode::Mask(CUTOFF)
            } else {
                AlphaMode::Blend
            };
            // The native lamp cover culls like its pod; only exterior windows
            // use the two-sided carglass pass (G537 and G576).
            base.cull_mode = (!kind.is_glass()).then_some(Face::Back);
            base.double_sided = false;
            base.specular_transmission = 0.;
        }
        base.opaque_render_method = bevy::material::OpaqueRendererMethod::Forward;
        let material = authored.add(ExtendedMaterial {
            base,
            extension: LampOptics {
                cube: cube.image.clone(),
                packed: packed.clone(),
                normal: normal.cloned(),
                packed_cube: packed_cube.cloned(),
                packed_validity: packed_validity.cloned(),
                shared_light: SHARED_LIGHT,
                vehicle_display: VEHICLE_DISPLAY,
                cockpit_ownership: crate::cockpit::ownership::MASK,
                cabin_depth: crate::cockpit::ownership::CABIN_DEPTH,
                parameters,
            },
        });
        commands.entity(entity).insert(Draw {
            kind,
            source: handle.id(),
            material,
        });
    }
}

/// `reextract` is missing on a device without GPU preprocessing: there the
/// mesh extraction, which runs next, reads every instance each frame.
fn point(
    entity: MainEntity,
    asset_id: UntypedAssetId,
    instances: &mut RenderMaterialInstances,
    dirty: &mut DirtySpecializations,
    reextract: Option<&mut MeshesToReextractNextFrame>,
) -> bool {
    let Some(instance) = instances.instances.get_mut(&entity) else {
        return false;
    };
    if instance.asset_id != asset_id {
        instance.asset_id = asset_id;
        dirty.changed_renderables.insert(entity);
        if let Some(reextract) = reextract {
            reextract.insert(entity);
        }
    }
    true
}

#[derive(Default)]
struct Routed {
    parents: MainEntityHashMap<UntypedAssetId>,
    overlays: MainEntityHashSet,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn redirect(
    draws: Extract<Query<(Entity, &Draw, Option<&HasOverlay>)>>,
    sources: Extract<Query<&MeshMaterial3d<StandardMaterial>>>,
    stock_overlays: Extract<Query<(&MeshMaterial3d<Overlay>, &ViewVisibility)>>,
    bindings: Res<RenderMaterialBindings>,
    mut instances: ResMut<RenderMaterialInstances>,
    mut dirty: ResMut<DirtySpecializations>,
    mut reextract: Option<ResMut<MeshesToReextractNextFrame>>,
    mut previous: Local<Routed>,
    mut current: Local<Routed>,
    mut reported: Local<Option<(usize, usize, usize, usize, usize)>>,
) {
    current.parents.clear();
    current.overlays.clear();
    let (mut pods, mut covers, mut windows, mut cabins) = (0, 0, 0, 0);
    for (entity, draw, overlay) in &draws {
        let id = draw.asset_id();
        if bindings.contains_key(&id)
            && point(
                entity.into(),
                id,
                &mut instances,
                &mut dirty,
                reextract.as_deref_mut(),
            )
        {
            current.parents.insert(entity.into(), id);
            match draw.kind {
                DrawKind::Pod => pods += 1,
                DrawKind::Cover | DrawKind::Grill => covers += 1,
                DrawKind::Window => windows += 1,
                DrawKind::Cabin => cabins += 1,
            }
            if let Some(HasOverlay(child)) = overlay {
                let child = MainEntity::from(*child);
                // Transparent3d is retained; invalidate the item and its batch,
                // rather than relying on a skipped draw command on an old batch.
                if instances.instances.remove(&child).is_some() {
                    dirty.changed_renderables.insert(child);
                    if let Some(reextract) = reextract.as_mut() {
                        reextract.insert(child);
                    }
                }
                current.overlays.insert(child);
            }
        }
    }
    for (&entity, &id) in &previous.parents {
        if !current.parents.contains_key(&entity)
            && instances.instances.get(&entity).is_some_and(|instance| instance.asset_id == id)
            && let Ok(source) = sources.get(*entity)
        {
            point(
                entity,
                source.id().untyped(),
                &mut instances,
                &mut dirty,
                reextract.as_deref_mut(),
            );
        }
    }
    for &entity in previous.overlays.difference(&current.overlays) {
        if let Ok((source, visibility)) = stock_overlays.get(*entity)
            && visibility.get()
        {
            let last_change_tick = instances.current_change_tick;
            instances.instances.insert(
                entity,
                RenderMaterialInstance {
                    asset_id: source.id().untyped(),
                    last_change_tick,
                },
            );
            dirty.changed_renderables.insert(entity);
            if let Some(reextract) = reextract.as_mut() {
                reextract.insert(entity);
            }
        }
    }
    let counts = (pods, covers, windows, current.overlays.len(), cabins);
    if *reported != Some(counts) {
        println!(
            "lamp_linear_route pods={pods} covers={covers} windows={windows} legacy_overlays_suppressed={} prepared_bindings=true",
            counts.3
        );
        println!("source_cabin_route cabins={cabins} prepared_bindings=true");
        *reported = Some(counts);
    }
    std::mem::swap(&mut *previous, &mut *current);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A device without GPU preprocessing (Mali drivers below 48, Adreno 730
    /// and older) has no `MeshesToReextractNextFrame`. Its mesh extraction
    /// reads the material instance every frame, after the redirect, so the
    /// authored glass still draws there (row 494, GitHub issue 102).
    #[test]
    fn redirect_routes_the_authored_glass_when_meshes_are_built_on_the_cpu() {
        use bevy::ecs::system::RunSystemOnce;
        let mut main = World::new();
        let source = Handle::<StandardMaterial>::default();
        let authored = Handle::<Material>::Uuid(bevy::asset::uuid::Uuid::from_u128(1), std::marker::PhantomData);
        let stock = Handle::<Overlay>::default();
        let overlay = main.spawn((MeshMaterial3d(stock.clone()), ViewVisibility::HIDDEN)).id();
        let window = main
            .spawn((
                Draw { kind: DrawKind::Window, source: source.id(), material: authored.clone() },
                HasOverlay(overlay),
                MeshMaterial3d(source.clone()),
            ))
            .id();
        let mut render = World::new();
        render.insert_resource(bevy::render::MainWorld::default());
        **render.resource_mut::<bevy::render::MainWorld>() = main;
        render.init_resource::<RenderMaterialBindings>();
        render.init_resource::<DirtySpecializations>();
        render.resource_mut::<RenderMaterialBindings>().insert(authored.id().untyped(), default());
        let mut instances = RenderMaterialInstances::default();
        for (entity, asset_id) in [(window, source.id().untyped()), (overlay, stock.id().untyped())] {
            instances
                .instances
                .insert(entity.into(), RenderMaterialInstance { asset_id, last_change_tick: default() });
        }
        render.insert_resource(instances);
        render.run_system_once(redirect).expect("the redirect runs without GPU preprocessing");
        let instances = &render.resource::<RenderMaterialInstances>().instances;
        assert_eq!(instances[&MainEntity::from(window)].asset_id, authored.id().untyped());
        assert!(!instances.contains_key(&MainEntity::from(overlay)));
    }

    fn word(bytes: &[u8], i: usize) -> f32 {
        f32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap())
    }

    #[test]
    fn shared_light_carries_light_and_cabin_fog_exactly() {
        let light = SourceFinishLight {
            sun: Vec4::new(0.71, 0.62, 0.5, 1.),
            back: Vec4::new(0.1, 0.11, 0.13, 1.),
            ambient: Vec4::new(0.031, 0.029, 0.04, 0.),
            direction: Vec4::new(-0.3, 0.8, 0.52, 0.),
        };
        let fog = Fog { colour: [0.4, 0.45, 0.5], brightness: 1.5, density_cap: 0.8, distance: 900., base_height: 0., top_height: 50. };
        let bytes = shared_light_bytes(&light, Some(fog));
        assert_eq!(bytes.len(), 4 * SHARED_LIGHT_TEXELS as usize);
        let rows = [light.sun, light.back, light.ambient, light.direction];
        for (r, row) in rows.iter().enumerate() {
            for (c, value) in row.to_array().into_iter().enumerate() {
                assert_eq!(word(&bytes, 4 * r + c).to_bits(), value.to_bits());
            }
        }
        let colour = Vec3::from_array(fog.colour) * fog.brightness;
        assert_eq!([word(&bytes, 16), word(&bytes, 17), word(&bytes, 18), word(&bytes, 19)],
            [colour.x, colour.y, colour.z, fog.density_cap]);
        assert_eq!(word(&bytes, 20), fog.distance.recip());
        // Without fog the cabin reads no fog, as its per-material parameters did.
        let clear = shared_light_bytes(&light, None);
        assert!(clear[64..].iter().all(|&byte| byte == 0));
        // The shader rebuilds each float from four unorm channels: every byte
        // survives the x/255 load and pack4x8unorm's round(x*255).
        for byte in 0..=255u8 {
            assert_eq!((f32::from(byte) / 255. * 255.).round() as u8, byte);
        }
    }

    #[test]
    fn timeline_materials_carry_a_constant_marker() {
        let marker = timeline_marker();
        assert!(marker.back.w > 0.);
        assert_eq!(marker, timeline_marker());
        assert_eq!(marker.sun, Vec4::ZERO);
    }
}
