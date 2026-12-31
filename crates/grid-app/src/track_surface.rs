//! Source surface-layer reconstruction with authored Bevy lighting, on the
//! route's track (docs/SKY.md "Road surface"). The six road/infield shader
//! groups share the examined albedo arithmetic. The nonreflective
//! track_surface program also uses its independently authored normal basis.
#[path = "road_planar.rs"]
mod road_planar;
pub(crate) use road_planar::{Inputs as PlanarInputs, prepare_writers};
#[path = "wet_targets.rs"]
pub(crate) mod wet_targets;

use crate::material_slabs::Switch;
use bevy::{
    asset::{RenderAssetUsages, uuid_handle},
    ecs::system::SystemParamItem,
    image::{CompressedImageFormats, ImageSampler, ImageType},
    mesh::{MeshVertexAttribute, MeshVertexBufferLayoutRef},
    pbr::{
        ExtendedMaterial, MaterialExtension, MaterialExtensionKey,
        MaterialExtensionPipeline, MeshPipelineKey,
    },
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, AsBindGroupError, BindGroupLayout, BindGroupLayoutEntry, BindingType, BufferBindingType, BufferUsages,
            BindlessDescriptor, BindlessSlabResourceLimit, ShaderType,
            BlendComponent, BlendFactor, BlendOperation, BlendState, ColorWrites,
            RenderPipelineDescriptor, ShaderStages, SpecializedMeshPipelineError, TextureFormat,
            UnpreparedBindGroup, VertexFormat,
        },
        renderer::RenderDevice,
        storage::ShaderBuffer,
    },
    shader::{ShaderDefVal, ShaderRef},
};
use grid_formats::track_lighting::{Fog, Sun};
use grid_formats::{material, mesh, pssg, scene, texture};
use grid_tools::{environment::Environment, route::Route, time_of_day::Mode};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use super::{
    effective_lighting::{EffectiveLighting, PackedLighting},
    graphics::Phong,
};

/// Optional authored GGX base-F0 weighting; not the source Phong model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Specular {
    #[default]
    Off,
    SourceBase,
    WhiteControl,
}
impl Specular {
    pub fn parse(value: &str) -> Result<Self, &'static str> {
        match value {
            "off" => Ok(Self::Off),
            "source-base" => Ok(Self::SourceBase),
            "white-control" => Ok(Self::WhiteControl),
            _ => Err("--surface-specular needs off, source-base or white-control"),
        }
    }
    /// Surface-only diagnostic: independent of the enhanced lighting preset.
    /// Off must preserve all previously valid scenes, including car/collision.
    pub fn validate_context(self, layered_track: bool, track_scene: bool, collision: bool) -> Result<(), &'static str> {
        if self != Self::Off && (!layered_track || !track_scene || collision) {
            Err("--surface-specular requires a non-collision track scene with --track-materials source")
        } else {
            Ok(())
        }
    }
    fn control(self) -> f32 {
        match self {
            Self::Off => 0.,
            Self::SourceBase => 1.,
            Self::WhiteControl => 2.,
        }
    }
}

/// Groups whose pixel programs blend TDiffuseAlphaMap/TDiffuseAlphaMap2 by
/// mask red, TMacroColour (UV1) by mask green; `true`: also the skid layers.
/// `track_infield_wsm` takes its diffuse UVs from the world position.
const GROUPS: [(&[u8], bool); 6] = [
    (b"#track_surface_simple.fx", true),
    (b"#track_surface.fx", true),
    (b"#track_surface_reflective.fx", true),
    (b"#track_infield.fx", false),
    (b"#track_infield_dxt5nm.fx", false),
    (b"#track_infield_wsm.fx", false),
];

const SHADER: Handle<Shader> = uuid_handle!("ef412ff6-5acc-4977-bdb9-d5f314970b66");
const BASIS_SHADER: Handle<Shader> = uuid_handle!("81c59e94-1394-4d97-9544-e05baf815837");
const NORMAL_BINDING: u32 = 109;
const NORMAL_SAMPLER: u32 = 110;
const AO_TEXTURE_BINDING: u32 = 111;
const AO_BUFFER_BINDING: u32 = 112;
const AO_DEF: &str = "GRID_TRACK_DYNAMIC_AO";
const AO_UNIFORM_DEF: &str = "GRID_ROAD_AO_UNIFORM";
/// Every road pixel tests all car slots, as before the strips of
/// `ground_ao::Volumes`: `GRID_ROAD_AO_CELLS=off`, for comparisons.
const AO_SLOTS_DEF: &str = "GRID_ROAD_AO_SLOTS";
const INFIELD_BINDING: u32 = 113;
const INFIELD_DEF: &str = "GRID_SHARED_INFIELD";
/// Timeline infield lighting shared by every infield surface material.
const INFIELD_LIGHT: Handle<ShaderBuffer> = uuid_handle!("3f6a2c1e-9b7d-4e58-a1c4-5d2e8f0b7c93");
const NORMAL_DEF: &str = "GRID_TRACK_SOURCE_NORMAL";
const REFLECTION_TEXTURE_BINDING: u32 = 114;
const REFLECTION_SAMPLER_BINDING: u32 = 115;
const SAVED_REFLECTION_DEF: &str = "GRID_TRACK_SAVED_REFLECTION";
const SCREEN_AO_TEXTURE_BINDING: u32 = 116;
const SCREEN_AO_SAMPLER_BINDING: u32 = 117;
const SCREEN_AO_DEF: &str = "GRID_TRACK_SCREEN_AO";

pub(crate) fn fragment_maps_supported(device: &RenderDevice, textures: u32, samplers: u32) -> bool {
    let limits = device.limits();
    let mut standard = [0, 0];
    for entry in StandardMaterial::bind_group_layout_entries(device, true) {
        if !entry.visibility.contains(ShaderStages::FRAGMENT) {
            continue;
        }
        let slot = match entry.ty {
            BindingType::Texture { .. } => 0,
            BindingType::Sampler(_) => 1,
            _ => continue,
        };
        standard[slot] += entry.count.map_or(1, std::num::NonZeroU32::get);
    }
    fragment_maps_fit(&limits, standard, [textures, samplers])
}

fn fragment_maps_fit(
    limits: &bevy::render::settings::WgpuLimits, standard: [u32; 2], extension: [u32; 2],
) -> bool {
    // Account for view bindings as well as StandardMaterial, even when
    // a particular draw doesn't sample all of them.
    const VIEW_TEXTURES: u32 = 10;
    const VIEW_SAMPLERS: u32 = 6;
    limits.max_sampled_textures_per_shader_stage >= standard[0] + VIEW_TEXTURES + extension[0]
        && limits.max_samplers_per_shader_stage >= standard[1] + VIEW_SAMPLERS + extension[1]
}

pub(crate) fn normal_layout_supported(device: &RenderDevice) -> bool {
    let limits = device.limits();
    limits.max_bindings_per_bind_group > NORMAL_BINDING
        && fragment_maps_supported(device, 5, 4)
        && limits.max_vertex_attributes >= 10
        && limits.max_inter_stage_shader_variables >= 12
        && limits.max_vertex_buffer_array_stride >= 80
}

// Preserve the normal and both wet inputs on constrained devices. Only
// the extra sampler is optional; the texture still uses the shared taps.
fn normal_sampler_supported(device: &RenderDevice) -> bool {
    let reflection = u32::from(reflection_sampler_supported(device));
    let screen = u32::from(screen_sampler_supported(device));
    normal_layout_supported(device)
        && device.limits().max_bindings_per_bind_group > NORMAL_SAMPLER
        && fragment_maps_supported(device, 5, 5 + reflection + screen)
}

/// The cars under which the road darkens, as a uniform buffer instead of a
/// storage buffer (without bindless slabs). An Adreno 740 hangs for 0.4 s,
/// about 20 times a minute, while the road's shader reads them from a storage
/// buffer (row 668). Phones only, if the stage has the binding to spare.
/// `GRID_ROAD_AO_READ=uniform` or `storage` chooses for a comparison.
fn ao_uniform(device: &RenderDevice) -> bool {
    static WISH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let wish = *WISH.get_or_init(|| match crate::dev::var("GRID_ROAD_AO_READ").as_deref() {
        Ok("uniform") => true,
        Ok("storage") => false,
        _ => cfg!(target_os = "android"),
    });
    ao_uniform_fits(wish, &device.limits())
}

/// The view, mesh and road bindings use up to 17 uniform buffers.
fn ao_uniform_fits(wish: bool, limits: &bevy::render::settings::WgpuLimits) -> bool {
    wish && limits.max_uniform_buffers_per_shader_stage >= 24
        && limits.max_uniform_buffer_binding_size >= super::ground_ao::BUFFER_BYTES as _
}

fn dynamic_ao_layout_supported(device: &RenderDevice) -> bool {
    let limits = device.limits();
    limits.max_bindings_per_bind_group > AO_BUFFER_BINDING
        && limits.max_storage_buffers_per_shader_stage >= 8
        && fragment_maps_supported(device, 6, 4)
}

// A 16-sampler stage can fit the two single-level screen textures
// without their samplers. Preserve ordinary sampling wherever it fits.
fn saved_reflection_layout_supported(device: &RenderDevice) -> bool {
    device.limits().max_bindings_per_bind_group > REFLECTION_TEXTURE_BINDING
        && fragment_maps_supported(device, 7, 4)
}

fn screen_ao_layout_supported(device: &RenderDevice) -> bool {
    device.limits().max_bindings_per_bind_group > SCREEN_AO_TEXTURE_BINDING
        && fragment_maps_supported(device, 8, 4)
}

fn reflection_sampler_supported(device: &RenderDevice) -> bool {
    let limits = device.limits();
    limits.max_bindings_per_bind_group > REFLECTION_SAMPLER_BINDING
        && fragment_maps_supported(device, 7, 5)
}

fn screen_sampler_supported(device: &RenderDevice) -> bool {
    let limits = device.limits();
    limits.max_bindings_per_bind_group > SCREEN_AO_SAMPLER_BINDING
        && fragment_maps_supported(device, 8, 6)
}

#[derive(Resource)]
pub(crate) struct PlanarReflection {
    pub(crate) image: Handle<Image>,
    pub(crate) scales: Vec2,
    road: bool,
    pub(crate) marking: bool,
}

fn load_saved_reflection(app: &mut App, path: &Path) -> Result<Handle<Image>, Box<dyn std::error::Error>> {
    let image = Image::from_buffer(
        &std::fs::read(path)?,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        false,
        ImageSampler::linear(),
        RenderAssetUsages::RENDER_WORLD,
    )?;
    if image.width() < 2 || image.height() < 2 {
        return Err("invalid saved reflection extent".into());
    }
    println!(
        "track_surface saved_reflection input={}x{}",
        image.width(), image.height()
    );
    Ok(app.world_mut().resource_mut::<Assets<Image>>().add(image))
}

fn shared_infield_limits_supported(limits: &bevy::render::settings::WgpuLimits, dynamic_ao: bool) -> bool {
    // The vehicle AO volumes take one storage slot when bound.
    limits.max_bindings_per_bind_group > INFIELD_BINDING
        && limits.max_storage_buffers_per_shader_stage >= 8 + u32::from(dynamic_ao)
}

fn shared_infield_supported(device: &RenderDevice) -> bool {
    shared_infield_limits_supported(&device.limits(), dynamic_ao_layout_supported(device))
}
pub(crate) type SurfaceMaterial = ExtendedMaterial<StandardMaterial, Surface>;

/// Source track directions are placed in world space before static batching.
/// Use independent raw lanes; Bevy's standard tangent is a signed vec4.
pub(crate) const SOURCE_TANGENT: MeshVertexAttribute =
    MeshVertexAttribute::new("SourceTrackTangent", 0x5354_544e, VertexFormat::Float32x3);
pub(crate) const SOURCE_BINORMAL: MeshVertexAttribute =
    MeshVertexAttribute::new("SourceTrackBinormal", 0x5354_424e, VertexFormat::Float32x3);


/// IDs are package-local; include the material identity when selecting draws.
#[derive(Component)]
#[component(immutable, on_insert = mark_focus_part)]
pub struct SourcePart(pub String);

/// The [`SourcePart`] belongs to the focus car (`car0/`), set with it: a query
/// finds the car's hundred parts without reading the name of every piece of
/// the track.
#[derive(Component)]
pub struct FocusPart;

fn mark_focus_part(mut world: bevy::ecs::world::DeferredWorld, context: bevy::ecs::lifecycle::HookContext) {
    let entity = context.entity;
    let focus = world.get::<SourcePart>(entity).is_some_and(|part| part.0.starts_with("car0/"));
    if focus {
        world.commands().entity(entity).insert(FocusPart);
    } else if world.get::<FocusPart>(entity).is_some() {
        world.commands().entity(entity).remove::<FocusPart>();
    }
}

#[derive(Asset, TypePath, Clone, Debug)]
pub(crate) struct Surface {
    normal_sampler: bool,
    load_reflection: bool,
    load_contact: bool,
    ao_uniform: bool,
    bindings: SurfaceBindings,
    alternate_colour: Option<[Handle<Image>; 3]>,
    /// Binds the shared INFIELD_LIGHT buffer (GRID_SHARED_INFIELD): the
    /// infield terms while its own infield weight is positive, and the
    /// source lobe colour and direction.
    shared: bool,
}

/// The uniform terms of `SurfaceBindings` in the order of SurfaceUniforms in track_surface.wgsl.
#[derive(ShaderType)]
struct SurfaceUniforms {
    scales: Vec4,
    controls: Vec4,
    skid_colour: Vec4,
    skid_colour2: Vec4,
    dry_ground: Vec4,
    sampling: Vec4,
    rgb_filter: Vec4,
    phong: Vec4,
    phong_light: Vec4,
    phong_direction: Vec4,
    infield_sun: Vec4,
    infield_back: Vec4,
    infield_ambient: Vec4,
    infield_direction: Vec4,
    infield_specular: Vec4,
    infield_specular_direction: Vec4,
    infield_fog: Vec4,
    reflection_scales: Vec4,
}

impl From<&SurfaceBindings> for SurfaceUniforms {
    fn from(surface: &SurfaceBindings) -> Self {
        Self {
            scales: surface.scales,
            controls: surface.controls,
            skid_colour: surface.skid_colour,
            skid_colour2: surface.skid_colour2,
            dry_ground: surface.dry_ground,
            sampling: surface.sampling,
            rgb_filter: surface.rgb_filter,
            phong: surface.phong,
            phong_light: surface.phong_light,
            phong_direction: surface.phong_direction,
            infield_sun: surface.infield_sun,
            infield_back: surface.infield_back,
            infield_ambient: surface.infield_ambient,
            infield_direction: surface.infield_direction,
            infield_specular: surface.infield_specular,
            infield_specular_direction: surface.infield_specular_direction,
            infield_fog: surface.infield_fog,
            reflection_scales: surface.reflection_scales,
        }
    }
}

#[derive(AsBindGroup, Clone, Debug)]
#[data(108, SurfaceUniforms, binding_array(121))]
#[bindless(index_table(range(100..118), binding(120)))]
pub(crate) struct SurfaceBindings {
    #[texture(100)]
    #[sampler(101)]
    first: Handle<Image>,
    #[texture(102)]
    #[sampler(103)]
    second: Handle<Image>,
    #[texture(104)]
    #[sampler(105)]
    macro_map: Handle<Image>,
    #[texture(106)]
    #[sampler(107)]
    skids: Handle<Image>,
    #[texture(109, visibility(fragment))]
    #[sampler(110, visibility(fragment))]
    normal: Option<Handle<Image>>,
    #[texture(111, dimension = "2d_array", visibility(fragment))]
    dynamic_ao_atlas: Option<Handle<Image>>,
    #[storage(112, read_only, binding_array(122), visibility(fragment))]
    dynamic_ao_volumes: Handle<ShaderBuffer>,
    #[storage(113, read_only, binding_array(123), visibility(fragment))]
    infield_light: Handle<ShaderBuffer>,
    #[texture(114, visibility(fragment))]
    #[sampler(115, visibility(fragment))]
    saved_reflection: Option<Handle<Image>>,
    #[texture(116, visibility(fragment))]
    #[sampler(117, visibility(fragment))]
    screen_ao: Option<Handle<Image>>,
    // AsBindGroup packs fields at binding 108 in declaration order. Keep
    // SurfaceUniforms in track_surface.wgsl in sync. Separate buffers here can
    // exhaust the Metal vertex-stage slots, even though only the fragment
    // shader reads these values.
    // A scale, B scale, C scale, A offset.
    scales: Vec4,
    // B offset, skid enabled, authored macro AO strength, 1/PScale (wsm) or 0.
    controls: Vec4,
    skid_colour: Vec4,
    skid_colour2: Vec4,
    // Per-layer response codes:0road,1standalone terrain,2optional U-band.
    // Z/W are authored roughness/reflectance, not recovered source values.
    dry_ground: Vec4,
    // Camera mip bias opt-in, specular mode, speed low-pass bias, asphalt layer bits.
    // controls.w remains the source world-projected UV scale.
    sampling: Vec4,
    // X: RGB mixture; Y: standalone-road authored grazing F0 gain or0; ZW reserved.
    // Alpha stays on original taps.
    rgb_filter: Vec4,
    // The source Phong lobe: PhongPower, Fresnel min, max, power (all 0: none).
    phong: Vec4,
    // specularColour as radiance per unit lobe; W 1 replaces Bevy's specular.
    phong_light: Vec4,
    // specularDirection, toward the light.
    phong_direction: Vec4,
    infield_sun: Vec4,
    infield_back: Vec4,
    infield_ambient: Vec4,
    infield_direction: Vec4,
    infield_specular: Vec4,
    infield_specular_direction: Vec4,
    infield_fog: Vec4,
    reflection_scales: Vec4,
}

/// Lighting for the UV-mapped source terrain programs in display colour space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct InfieldLight {
    pub(crate) rgb: EffectiveLighting,
    pub(crate) sun: Sun,
    pub(crate) phong: Option<Phong>,
    pub(crate) shadow_strength: f32,
    pub(crate) fog: Option<Fog>,
    pub(crate) emissive_time: f32,
    pub(crate) weight: f32,
}

#[derive(Resource)]
pub(crate) enum InfieldLighting {
    Fixed(InfieldLight),
    Timeline,
}

impl InfieldLight {
    /// The one light of a day route, or of a forced night whose lamps the
    /// authored programs take (`source_night`).
    fn fixed(environment: &Environment, source_night: bool) -> Option<Self> {
        match environment.mode() {
            Mode::None => {}
            Mode::ForcedNight if source_night => {}
            _ => return None,
        }
        let raw = &environment.lighting;
        let [height_degrees, rotation_degrees] = raw.sun()?;
        let sun = Sun { height_degrees, rotation_degrees };
        let direction = sun.direction_to_light();
        if !direction.iter().all(|axis| axis.is_finite()) || direction[1] <= 0. {
            return None;
        }
        let (_, rgb) = PackedLighting::from_static(raw).ok()?.resolve(Mode::None, None, 0.).ok()?;
        let unit = super::graphics::sun_reference(raw.rgb("backlight_suncolour")?, false);
        let phong = Phong::from_lighting(raw, unit * std::f32::consts::PI, false);
        let shadow_strength = raw.scalar("shadow_strength").unwrap_or(1.).clamp(0., 1.);
        let fog = Fog::from_lighting(raw).ok();
        Some(Self { rgb, sun, phong, shadow_strength, fog, emissive_time: 0., weight: 1. })
    }
}

/// The infield terms of one lighting sample; WGSL `SharedInfield`. Every
/// material writes the same values except its own specular scale
/// (`specular.w`, left 0 here). `flags.x` marks an applied sample. The
/// source lobe colour and direction (`phong_*`, w = 1 once set) serve every
/// sourcePhong material, so a moving sun writes no material.
#[derive(Clone, Copy, Debug, Default, PartialEq, bevy::render::render_resource::ShaderType)]
pub(crate) struct SharedInfieldLight {
    sun: Vec4,
    back: Vec4,
    ambient: Vec4,
    direction: Vec4,
    specular: Vec4,
    specular_direction: Vec4,
    fog: Vec4,
    flags: Vec4,
    phong_light: Vec4,
    phong_direction: Vec4,
}

impl SharedInfieldLight {
    fn new(light: InfieldLight) -> Self {
        let density = light.fog.map_or(0., |fog| fog.density_cap);
        Self {
            sun: Vec3::from_array(light.rgb.sun).extend(light.shadow_strength),
            back: Vec3::from_array(light.rgb.back).extend(0.),
            ambient: Vec3::from_array(light.rgb.ambient).extend(density),
            direction: Vec3::from_array(light.sun.direction_to_light()).extend(light.weight),
            specular: light.phong.map_or(Vec3::ZERO, |p| Vec3::from_array(p.colour)).extend(0.),
            specular_direction:
                light.phong.map_or(Vec4::ZERO, |p| Vec3::from_array(p.direction_to_light).extend(0.)),
            fog: light.fog.map_or(Vec4::ZERO, |fog|
                (Vec3::from_array(fog.colour) * fog.brightness).extend(fog.distance.recip())),
            flags: Vec4::X,
            phong_light: Vec4::ZERO,
            phong_direction: Vec4::ZERO,
        }
    }
}

/// Whether the device binds INFIELD_LIGHT, and the sample it holds.
#[derive(Resource, Default)]
pub(crate) struct SharedInfield {
    supported: bool,
    value: SharedInfieldLight,
}

impl Surface {
    fn encoded_weight(&self, light: InfieldLight) -> f32 {
        if self.bindings.rgb_filter.z > 0. {
            1.
        } else {
            light.weight
        }
    }

    fn set_infield_light(&mut self, light: InfieldLight) {
        let weight = self.encoded_weight(light);
        let Some([first, second, macro_map]) = &mut self.alternate_colour else { return };
        let bindings = &mut self.bindings;
        if (bindings.infield_direction.w > 0.) != (weight > 0.) {
            std::mem::swap(&mut bindings.first, first);
            std::mem::swap(&mut bindings.second, second);
            std::mem::swap(&mut bindings.macro_map, macro_map);
        }
        let terms = SharedInfieldLight::new(light);
        bindings.infield_sun = terms.sun;
        bindings.infield_back = terms.back;
        bindings.infield_ambient = terms.ambient;
        bindings.infield_fog = terms.fog;
        bindings.infield_direction = terms.direction.truncate().extend(weight);
        bindings.infield_specular = terms.specular.truncate().extend(bindings.infield_specular.w);
        bindings.infield_specular_direction = terms.specular_direction;
    }
}

/// Applies a timeline sample. With the shared buffer, a material is written
/// (and so re-prepared) only when its weight crosses zero, which swaps its
/// colour maps; the values in between reach the shader through INFIELD_LIGHT.
pub(crate) fn set_infield_light(
    materials: &mut Assets<SurfaceMaterial>,
    buffers: &mut Assets<ShaderBuffer>,
    shared: Option<&mut SharedInfield>,
    light: InfieldLight,
) {
    let shared = shared.filter(|shared| shared.supported);
    let crossing_only = shared.is_some();
    let eligible: Vec<_> = materials.iter()
        .filter(|(_, material)| material.extension.alternate_colour.is_some())
        .filter(|(_, material)| {
            let active = material.extension.bindings.infield_direction.w > 0.;
            let weight = material.extension.encoded_weight(light);
            if crossing_only && material.extension.shared {
                active != (weight > 0.)
            } else {
                weight > 0. || active
            }
        })
        .map(|(id, _)| id)
        .collect();
    for id in eligible {
        if let Some(mut material) = materials.get_mut(id) {
            material.extension.set_infield_light(light);
        }
    }
    if let Some(shared) = shared {
        let value = SharedInfieldLight {
            phong_light: shared.value.phong_light,
            phong_direction: shared.value.phong_direction,
            ..SharedInfieldLight::new(light)
        };
        if value != shared.value
            && let Some(mut buffer) = buffers.get_mut(&INFIELD_LIGHT)
        {
            buffer.set_data(value);
            shared.value = value;
        }
    }
}

/// Slabs need every optional binding: the shader has one bindless layout.
fn surface_bindless_supported(device: &RenderDevice) -> bool {
    static SWITCH: Switch = Switch::new("GRID_SURFACE_BINDLESS");
    SWITCH.supported::<SurfaceBindings>(device)
        && normal_layout_supported(device)
        && normal_sampler_supported(device)
        && dynamic_ao_layout_supported(device)
        && shared_infield_supported(device)
        && reflection_sampler_supported(device)
        && screen_sampler_supported(device)
}

impl AsBindGroup for Surface {
    type Data = (bool, bool, bool, bool, bool, bool, bool, bool, bool);
    type Param = <SurfaceBindings as AsBindGroup>::Param;

    fn label() -> &'static str { "Surface" }

    fn bindless_slot_count() -> Option<BindlessSlabResourceLimit> {
        SurfaceBindings::bindless_slot_count()
    }

    fn bindless_supported(device: &RenderDevice) -> bool {
        surface_bindless_supported(device)
    }

    fn bindless_descriptor() -> Option<BindlessDescriptor> {
        SurfaceBindings::bindless_descriptor()
    }

    fn bind_group_data(&self) -> Self::Data {
        (self.bindings.normal.is_some(), self.bindings.dynamic_ao_atlas.is_some(),
         self.shared, self.bindings.saved_reflection.is_some(), self.bindings.screen_ao.is_some(), self.normal_sampler, self.load_reflection, self.load_contact, self.ao_uniform)
    }

    fn unprepared_bind_group(
        &self,
        layout: &BindGroupLayout,
        device: &RenderDevice,
        param: &mut SystemParamItem<'_, '_, Self::Param>,
        force_no_bindless: bool,
    ) -> Result<UnpreparedBindGroup, AsBindGroupError> {
        let bindless = !force_no_bindless && surface_bindless_supported(device);
        let mut bindings = self.bindings.unprepared_bind_group(layout, device, param, !bindless)?;
        if bindless {
            return Ok(bindings);
        }
        if !normal_layout_supported(device) {
            bindings.bindings.0.retain(|(slot, _)| *slot != NORMAL_BINDING);
        }
        if !normal_sampler_supported(device) {
            bindings.bindings.0.retain(|(slot, _)| *slot != NORMAL_SAMPLER);
        }
        if !dynamic_ao_layout_supported(device) {
            bindings.bindings.0.retain(|(slot, _)| !matches!(*slot, AO_TEXTURE_BINDING | AO_BUFFER_BINDING));
        }
        if !shared_infield_supported(device) {
            bindings.bindings.0.retain(|(slot, _)| *slot != INFIELD_BINDING);
        }
        if !saved_reflection_layout_supported(device) {
            bindings.bindings.0.retain(|(slot, _)| {
                !matches!(*slot, REFLECTION_TEXTURE_BINDING | REFLECTION_SAMPLER_BINDING)
            });
        } else if !reflection_sampler_supported(device) {
            bindings.bindings.0.retain(|(slot, _)| *slot != REFLECTION_SAMPLER_BINDING);
        }
        if !screen_ao_layout_supported(device) {
            bindings.bindings.0.retain(|(slot, _)| {
                !matches!(*slot, SCREEN_AO_TEXTURE_BINDING | SCREEN_AO_SAMPLER_BINDING)
            });
        } else if !screen_sampler_supported(device) {
            bindings.bindings.0.retain(|(slot, _)| *slot != SCREEN_AO_SAMPLER_BINDING);
        }
        Ok(bindings)
    }

    fn bind_group_layout_entries(
        device: &RenderDevice,
        force_no_bindless: bool,
    ) -> Vec<BindGroupLayoutEntry> {
        let bindless = !force_no_bindless && surface_bindless_supported(device);
        let mut entries = SurfaceBindings::bind_group_layout_entries(device, !bindless);
        if bindless {
            return entries;
        }
        if !normal_layout_supported(device) {
            entries.retain(|entry| entry.binding != NORMAL_BINDING);
        }
        if !normal_sampler_supported(device) {
            entries.retain(|entry| entry.binding != NORMAL_SAMPLER);
        }
        if !dynamic_ao_layout_supported(device) {
            entries.retain(|entry| !matches!(entry.binding, AO_TEXTURE_BINDING | AO_BUFFER_BINDING));
        }
        if ao_uniform(device) {
            for entry in entries.iter_mut().filter(|entry| entry.binding == AO_BUFFER_BINDING) {
                if let BindingType::Buffer { ty, .. } = &mut entry.ty {
                    *ty = BufferBindingType::Uniform;
                }
            }
        }
        if !shared_infield_supported(device) {
            entries.retain(|entry| entry.binding != INFIELD_BINDING);
        }
        if !saved_reflection_layout_supported(device) {
            entries.retain(|entry| {
                !matches!(entry.binding, REFLECTION_TEXTURE_BINDING | REFLECTION_SAMPLER_BINDING)
            });
        } else if !reflection_sampler_supported(device) {
            entries.retain(|entry| entry.binding != REFLECTION_SAMPLER_BINDING);
        }
        if !screen_ao_layout_supported(device) {
            entries.retain(|entry| {
                !matches!(entry.binding, SCREEN_AO_TEXTURE_BINDING | SCREEN_AO_SAMPLER_BINDING)
            });
        } else if !screen_sampler_supported(device) {
            entries.retain(|entry| entry.binding != SCREEN_AO_SAMPLER_BINDING);
        }
        entries
    }
}

/// Bounded shared-lighting diagnostic only. Existing sourcePhong semantics,
/// weights, source directions, textures and material controls are preserved.
pub(crate) fn set_trial_phong_colour(materials: &mut Assets<SurfaceMaterial>, colour: [f32; 3]) -> usize {
    set_phong_lighting(materials, None, colour, None).0
}

/// Set a sampled source lobe, counting participating and actually changed
/// assets. Materials that bind the shared buffer read it from INFIELD_LIGHT
/// and are not written (a material write re-prepares its bind group and
/// re-marks its meshes for bounds and extraction); the others are written.
pub(crate) fn set_phong_lighting(
    materials: &mut Assets<SurfaceMaterial>,
    shared: Option<(&mut Assets<ShaderBuffer>, &mut SharedInfield)>,
    colour: [f32; 3],
    direction: Option<[f32; 3]>,
) -> (usize, usize) {
    let colour = Vec3::from_array(colour);
    let direction = direction.map(|value| Vec3::from_array(value).normalize());
    let shared = shared.filter(|(_, shared)| shared.supported);
    let mut participating = 0;
    let mut shared_participating = 0;
    let updates: Vec<_> = materials.iter().filter_map(|(id, material)| {
        let surface = &material.extension.bindings;
        if surface.phong_light.w <= 0. {
            return None;
        }
        participating += 1;
        if shared.is_some() && material.extension.shared {
            shared_participating += 1;
            return None;
        }
        let light = colour.extend(surface.phong_light.w);
        let direction = direction.map_or(surface.phong_direction, |value| {
            value.extend(surface.phong_direction.w)
        });
        (light != surface.phong_light || direction != surface.phong_direction)
            .then_some((id, light, direction))
    }).collect();
    for &(id, light, direction) in &updates {
        // AssetMut emits Modified only after an actual mutable dereference.
        if let Some(mut material) = materials.get_mut(id) {
            material.extension.bindings.phong_light = light;
            material.extension.bindings.phong_direction = direction;
        }
    }
    let mut changed = updates.len();
    if let Some((buffers, shared)) = shared {
        let value = SharedInfieldLight {
            phong_light: colour.extend(1.),
            phong_direction: direction.map_or(shared.value.phong_direction, |value| value.extend(1.)),
            ..shared.value
        };
        if value != shared.value
            && let Some(mut buffer) = buffers.get_mut(&INFIELD_LIGHT)
        {
            buffer.set_data(value);
            shared.value = value;
            changed += shared_participating;
        }
    }
    (participating, changed)
}
#[cfg(test)]
pub(crate) fn trial_fixture() -> SurfaceMaterial {
    trial_fixture_with_strength(1.)
}

#[cfg(test)]
pub(crate) fn trial_fixture_with_strength(strength: f32) -> SurfaceMaterial {
    SurfaceMaterial {base: StandardMaterial::default(),extension: Surface { normal_sampler: false, load_reflection: false, load_contact: false, ao_uniform: false, alternate_colour: None, shared: false, bindings: SurfaceBindings {
        first: default(),second: default(),macro_map: default(),skids:default(),normal:None,
        dynamic_ao_atlas:None,dynamic_ao_volumes:default(),infield_light:default(),saved_reflection:None,
        screen_ao:None,
        scales:Vec4::ZERO,controls:Vec4::ZERO,skid_colour:Vec4::ZERO,skid_colour2:Vec4::ZERO,
        dry_ground:Vec4::ZERO,sampling:Vec4::ZERO,rgb_filter:Vec4::ZERO,phong:Vec4::ZERO,
        phong_light:Vec4::new(3.,2.,1.,strength),phong_direction:Vec4::new(0.2,0.8,0.1,0.),
        infield_sun: Vec4::ZERO, infield_back: Vec4::ZERO, infield_ambient: Vec4::ZERO,
        infield_direction: Vec4::ZERO, infield_specular: Vec4::ZERO, infield_specular_direction: Vec4::ZERO,
        infield_fog: Vec4::ZERO, reflection_scales: Vec4::ZERO,
    }}}
}
#[cfg(test)]
pub(crate) fn trial_snapshot(material:&SurfaceMaterial)->(Vec4,Vec4) {
    (material.extension.bindings.phong_light,material.extension.bindings.phong_direction)
}

impl MaterialExtension for Surface {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn deferred_fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let Some(fragment) = descriptor.fragment.as_mut() else {
            return Ok(());
        };
        let def = |name: &str| {
            descriptor.vertex.shader_defs.iter()
                .any(|value| matches!(value, ShaderDefVal::Bool(key, true) if key == name))
        };
        let mesh_key = key.mesh_key;
        if mesh_key.contains(MeshPipelineKey::MAIN_PASS_ZERO_ALPHA)
            && !mesh_key.intersects(
                MeshPipelineKey::DEFERRED_PREPASS
                    | MeshPipelineKey::TEMPORAL_JITTER
                    | MeshPipelineKey::READS_VIEW_TRANSMISSION_TEXTURE,
            )
            && matches!(
                mesh_key.intersection(MeshPipelineKey::BLEND_RESERVED_BITS),
                MeshPipelineKey::BLEND_OPAQUE | MeshPipelineKey::BLEND_ALPHA_TO_COVERAGE
            )
            && fragment.shader == SHADER
            && !def("PREPASS_PIPELINE")
            && let [Some(target)] = fragment.targets.as_mut_slice()
            && target.format == TextureFormat::Rgba16Float
            && target.write_mask.contains(ColorWrites::ALPHA)
        {
            // The authored MainColour pass clears destination alpha with
            // separate ZERO/ZERO blending. The shader's alpha still feeds A2C.
            let mut blend = target.blend.unwrap_or(BlendState::REPLACE);
            blend.alpha = BlendComponent {
                src_factor: BlendFactor::Zero,
                dst_factor: BlendFactor::Zero,
                operation: BlendOperation::Add,
            };
            target.blend = Some(blend);
        }
        if fragment.shader == SHADER && key.bind_group_data.1 && !def("PREPASS_PIPELINE") {
            fragment.shader_defs.push(AO_DEF.into());
            static SLOTS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            if *SLOTS.get_or_init(|| crate::dev::var("GRID_ROAD_AO_CELLS").as_deref() == Ok("off")) {
                fragment.shader_defs.push(AO_SLOTS_DEF.into());
            }
            if key.bind_group_data.8 {
                fragment.shader_defs.push(AO_UNIFORM_DEF.into());
            }
        }
        if fragment.shader == SHADER && key.bind_group_data.2 {
            fragment.shader_defs.push(INFIELD_DEF.into());
        }
        if fragment.shader == SHADER && key.bind_group_data.3 && !def("PREPASS_PIPELINE") {
            fragment.shader_defs.push(SAVED_REFLECTION_DEF.into());
            if key.bind_group_data.6 {
                fragment.shader_defs.push("GRID_LOAD_REFLECTION".into());
            }
        }
        if fragment.shader == SHADER && key.bind_group_data.4 && !def("PREPASS_PIPELINE") {
            fragment.shader_defs.push(SCREEN_AO_DEF.into());
            if key.bind_group_data.7 {
                fragment.shader_defs.push("GRID_LOAD_CONTACT".into());
            }
        }
        // Default depth, shadow, normal and motion prepasses use their stock
        // fragment handle. The deferred color pass keeps its prepass IO.
        if !key.bind_group_data.0
            || fragment.shader != SHADER
            || (def("PREPASS_PIPELINE") && !def("DEFERRED_PREPASS"))
            || ["SKINNED", "MORPH_TARGETS", "VERTEX_TANGENTS", "MESHLET_MESH_MATERIAL_PASS"]
                .into_iter().any(def)
            || !["VERTEX_POSITIONS", "VERTEX_NORMALS", "VERTEX_UVS_A", "VERTEX_UVS_B", "VERTEX_COLORS"]
                .into_iter().all(|name| {
                    // Bevy prepass Position is unconditional, unlike forward.
                    (name == "VERTEX_POSITIONS" && def("PREPASS_PIPELINE")) || def(name)
                })
            || !layout.0.contains(SOURCE_TANGENT.id)
            || !layout.0.contains(SOURCE_BINORMAL.id)
        {
            return Ok(());
        }
        if specialize_basis(&mut descriptor.vertex, layout)? {
            fragment.shader_defs.push(NORMAL_DEF.into());
            if key.bind_group_data.5 {
                fragment.shader_defs.push("GRID_TRACK_NORMAL_SAMPLER".into());
            }
        }
        Ok(())
    }
}

pub(crate) fn specialize_basis(
    vertex: &mut bevy::render::render_resource::VertexState,
    layout: &MeshVertexBufferLayoutRef,
) -> Result<bool, SpecializedMeshPipelineError> {
    let extra = layout.0.get_layout(&[
        SOURCE_TANGENT.at_shader_location(8),
        SOURCE_BINORMAL.at_shader_location(9),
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
    vertex.shader = BASIS_SHADER;
    Ok(true)
}

pub(crate) fn register_basis(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
    if shaders.get(BASIS_SHADER.id()).is_none() {
        shaders.insert(
            BASIS_SHADER.id(),
            Shader::from_wgsl(include_str!("track_surface_basis.wgsl"), "grid_track_surface_basis.wgsl"),
        )?;
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EncodedLighting {
    Infield,
    Road,
    ReflectiveRoad,
}

struct Definition {
    encoded_lighting: Option<EncodedLighting>,
    dry_ground: Vec4,
    phong: Vec4,
    textures: [String; 4],
    normal_map: Option<String>,
    scales: Vec4,
    controls: Vec4,
    colours: [Vec4; 2],
}

impl Definition {
    /// A reflective road without its reflection: the ordinary road's program has the same light, and
    /// with no lobe saved nothing takes the reflection's place. Bevy's own lighting is no substitute:
    /// it draws Shibuya's road at night nearly white (backlog row 663).
    fn drop_reflection(&mut self) {
        if self.encoded_lighting == Some(EncodedLighting::ReflectiveRoad) {
            self.encoded_lighting = source_road_light().then_some(EncodedLighting::Road);
            self.phong = Vec4::ZERO;
        }
    }
}

/// Roads take the original's light sum; `GRID_SOURCE_ROAD_LIGHT=off` leaves them to Bevy's.
fn source_road_light() -> bool {
    crate::dev::var("GRID_SOURCE_ROAD_LIGHT").as_deref() != Ok("off")
}

struct Draw {
    material: String,
    uv: Vec<[f32; 2]>,
    masks: Vec<[f32; 4]>,
    normal_basis: Option<NormalBasis>,
}

/// The nonreflective track_surface VS exports both authored vectors as-is.
/// Do not reconstruct either via a cross product or infer handedness.
pub(crate) struct NormalBasis {
    tangent: Vec<[f32; 3]>,
    binormal: Vec<[f32; 3]>,
}

impl NormalBasis {
    pub(crate) fn from_draw(
        source: &mesh::Mesh<'_>,
        vertices: std::ops::Range<usize>,
        transform: &[f32; 16],
    ) -> Option<Self> {
        let normal = source.normals.get(vertices.clone())?;
        let linear = Mat3::from_mat4(Mat4::from_cols_array(transform));
        let to_world = |values: &[[f32; 3]]| {
            let mut values = crate::vertex_basis::directions(values);
            if linear != Mat3::IDENTITY {
                values.iter_mut().for_each(|v| *v = (linear * Vec3::from_array(*v)).to_array());
            }
            values
        };
        let tangent = to_world(source.tangents.get(vertices.clone())?);
        let binormal = to_world(source.binormals.get(vertices)?);
        (!normal.is_empty()).then_some(Self { tangent, binormal })
    }

    pub(crate) fn insert(self, mesh: &mut Mesh) {
        mesh.insert_attribute(SOURCE_TANGENT, self.tangent);
        mesh.insert_attribute(SOURCE_BINORMAL, self.binormal);
    }
}
/// Filtering belongs to the source texture in its owning package. The
/// optional anisotropy field stores a big-endian float, not an integer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TrackFilter {
    pub(crate) anisotropy: u16,
    pub(crate) wrap: [texture::Wrap; 2],
}

impl TrackFilter {
    pub(crate) fn read<'a>(tree: &pssg::Tree<'a>) -> grid_formats::Result<BTreeMap<&'a [u8], Self>> {
        let mut filters = BTreeMap::new();
        for i in 0..tree.nodes.len() {
            if tree.name(i) == b"TEXTURE" {
                let anisotropy = tree.integer(i, b"maxAnisotropy").ok()
                    .map(f32::from_bits)
                    .filter(|v| (1.0..=16.0).contains(v) && v.fract() == 0.)
                    .unwrap_or(1.) as u16;
                filters.insert(tree.string(i, b"id")?, Self {
                    anisotropy,
                    wrap: texture::wrap_at(tree, i),
                });
            }
        }
        Ok(filters)
    }

    pub(crate) fn sampler(self) -> ImageSampler {
        use bevy::image::{ImageAddressMode, ImageSamplerDescriptor};
        let [address_mode_u, address_mode_v] = self.wrap.map(|mode| match mode {
            texture::Wrap::Clamp => ImageAddressMode::ClampToEdge,
            texture::Wrap::Repeat => ImageAddressMode::Repeat,
        });
        ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u,
            address_mode_v,
            anisotropy_clamp: self.anisotropy,
            ..ImageSamplerDescriptor::linear()
        })
    }
}

#[derive(Resource)]
pub(crate) struct Source {
    definitions: BTreeMap<String, Definition>,
    draws: BTreeMap<String, Draw>,
    textures: BTreeMap<String, Vec<u8>>,
    normal_maps: BTreeMap<String, Vec<u8>>,
    filters: BTreeMap<String, TrackFilter>,
}

/// The track's tracksplit plus the route's routesplit (main.rs
/// `append_route_split`), whose materials name the tracksplit's textures.
fn read_source(root: &Path, route: &Route) -> Result<Source, Box<dyn std::error::Error>> {
    let file = route.track_file("tracksplit.pssg");
    let bytes = super::read(&root.join(&file))?;
    let tree = pssg::read_tree(&bytes)?;
    let mut source = read_surfaces(&tree, &tree).map_err(|e| format!("{file}: {e}"))?;
    let split = route.file("routesplit.pssg");
    if grid_formats::game_fs::is_file(root.join(&split)) {
        let bytes = super::read(&root.join(&split))?;
        let split_tree = pssg::read_tree(&bytes)?;
        let part = read_surfaces(&split_tree, &tree).map_err(|e| format!("{split}: {e}"))?;
        merge(&mut source, part, "route", false);
    }
    Ok(source)
}

fn read_optional_package(
    root: &Path,
    route: &Route,
    package: &str,
) -> Result<Source, Box<dyn std::error::Error>> {
    let file = route.track_file(package);
    read_optional_bytes(&super::read(&root.join(&file))?)
        .map_err(|e| format!("{file}: {e}").into())
}

/// Adds `other`'s materials and draws under `namespace/`, as main.rs names
/// them; its textures too when they are its own.
fn merge(source: &mut Source, other: Source, namespace: &str, own_textures: bool) {
    let texture = |name: String| {
        if own_textures {
            format!("{namespace}/{name}")
        } else {
            name
        }
    };
    for (name, mut definition) in other.definitions {
        for t in &mut definition.textures {
            *t = texture(std::mem::take(t));
        }
        definition.normal_map = definition.normal_map.map(texture);
        source
            .definitions
            .insert(format!("{namespace}/{name}"), definition);
    }
    for (name, mut draw) in other.draws {
        draw.material = format!("{namespace}/{}", draw.material);
        source.draws.insert(format!("{namespace}/{name}"), draw);
    }
    for (name, dds) in other.textures {
        source.textures.insert(texture(name), dds);
    }
    for (name, filter) in other.filters {
        source.filters.insert(texture(name), filter);
    }
    for (name, dds) in other.normal_maps {
        source.normal_maps.insert(texture(name), dds);
    }
}

fn read_optional_bytes(bytes: &[u8]) -> Result<Source, Box<dyn std::error::Error>> {
    let tree = pssg::read_tree(bytes)?;
    if scene::is_empty_optional_static_package(&tree)? {
        return Ok(Source {
            definitions: BTreeMap::new(),
            draws: BTreeMap::new(),
            textures: BTreeMap::new(),
            normal_maps: BTreeMap::new(),
            filters: BTreeMap::new(),
        });
    }
    read_surfaces(&tree, &tree)
}

/// Surfaces of `tree` with their textures taken from `textures`.
fn read_surfaces(
    tree: &pssg::Tree,
    textures_from: &pssg::Tree,
) -> Result<Source, Box<dyn std::error::Error>> {
    let bindings = material::read_texture_bindings(tree)?;
    let mut definitions = BTreeMap::new();
    for i in 0..tree.nodes.len() {
        if tree.name(i) != b"SHADERINSTANCE" {
            continue;
        }
        let group_ref = tree.string(i, b"shaderGroup")?;
        let Some(&(_, skidded)) = GROUPS.iter().find(|(g, _)| *g == group_ref) else {
            continue;
        };
        let world_mapped = group_ref == b"#track_infield_wsm.fx";
        let reflective = group_ref == b"#track_surface_reflective.fx";
        let id = tree.string(i, b"id")?;
        let group = (0..tree.nodes.len())
            .find(|&j| {
                tree.name(j) == b"SHADERGROUP"
                    && tree.string(j, b"id").is_ok_and(|s| s == &group_ref[1..])
            })
            .ok_or("surface shader group absent")?;
        let inputs: Vec<_> = tree.nodes[group]
            .children
            .iter()
            .copied()
            .filter(|&j| tree.name(j) == b"SHADERINPUTDEFINITION")
            .collect();
        let mut constants = BTreeMap::new();
        for &j in &tree.nodes[i].children {
            if tree.string(j, b"type")? != b"constant" {
                continue;
            }
            let definition = *inputs
                .get(tree.integer(j, b"parameterID")? as usize)
                .ok_or("surface constant index invalid")?;
            let data = tree.nodes[j]
                .data
                .ok_or("surface constant payload absent")?;
            if data.is_empty() || !data.len().is_multiple_of(4) || data.len() > 16 {
                return Err("unsupported surface constant size".into());
            }
            let values: Vec<_> = data
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| f32::from_be_bytes(*c))
                .collect();
            if values.iter().any(|f| !f.is_finite()) {
                return Err("nonfinite surface constant".into());
            }
            constants.insert(tree.string(definition, b"name")?, values);
        }
        let scalar = |name: &[u8]| -> Result<f32, &'static str> {
            match constants.get(name).map(Vec::as_slice) {
                Some([value]) => Ok(*value),
                _ => Err("surface scalar missing or wrong size"),
            }
        };
        let colour = |name: &[u8]| -> Result<Vec4, &'static str> {
            match constants.get(name).map(Vec::as_slice) {
                Some([r, g, b]) => Ok(Vec4::new(*r, *g, *b, 1.)),
                Some([r, g, b, a]) => Ok(Vec4::new(*r, *g, *b, *a)),
                _ => Err("surface colour missing or wrong size"),
            }
        };
        let texture_name = |sampler: &[u8]| -> Option<String> {
            bindings
                .iter()
                .find(|b| b.shader == id && b.sampler == sampler)
                .map(|b| String::from_utf8_lossy(b.texture).into_owned())
        };
        let first = texture_name(b"TDiffuseAlphaMap").ok_or("surface diffuse absent")?;
        // Some materials leave inputs unsaved (Jarama's edge strips have no
        // TMacroColour). AUTHORED [I: the runtime binding of an unsaved
        // sampler is untraced]: no second layer, or no macro blend and AO.
        let second = texture_name(b"TDiffuseAlphaMap2").unwrap_or_else(|| first.clone());
        let macro_map = texture_name(b"TMacroColour");
        let has_macro = macro_map.is_some();
        let macro_map = macro_map.unwrap_or_else(|| first.clone());
        let skids = texture_name(b"TSkidsMap");
        let normal_map = if matches!(
            group_ref,
            b"#track_surface.fx"
                | b"#track_infield_dxt5nm.fx"
                | b"#track_infield_wsm.fx"
                | b"#track_surface_reflective.fx"
        ) {
            texture_name(b"TNormalMap")
        } else {
            None
        };
        // The pixel programs' direct specular: pow(sat(dot(reflect(I, N),
        // specularDirection)), PhongPower) * lerp(FresnelMin, FresnelMax,
        // pow_sat(1 + dot(I, N), FresnelPower)). track_infield_wsm.cg.fp
        // takes FresnelMax alone; the reflective variant uses the Fresnel
        // parameters to weight the planar sample rather than a Phong lobe.
        let phong = if reflective {
            Vec4::new(0., scalar(b"FresnelMin")?, scalar(b"FresnelMax")?, scalar(b"FresnelPower")?)
        } else if world_mapped {
            let max = scalar(b"FresnelMax")?;
            Vec4::new(scalar(b"PhongPower")?, max, max, 1.)
        } else {
            Vec4::new(
                scalar(b"PhongPower")?,
                scalar(b"FresnelMin")?,
                scalar(b"FresnelMax")?,
                scalar(b"FresnelPower")?,
            )
        };
        let definition = Definition {
            encoded_lighting: match group_ref {
                // The three infield programs share one light sum; they differ
                // in their diffuse coordinates and the normal map only.
                b"#track_infield.fx" | b"#track_infield_dxt5nm.fx" | b"#track_infield_wsm.fx" => {
                    Some(EncodedLighting::Infield)
                }
                b"#track_surface_simple.fx" | b"#track_surface.fx"
                    if source_road_light() => Some(EncodedLighting::Road),
                b"#track_surface_reflective.fx" => Some(EncodedLighting::ReflectiveRoad),
                _ => None,
            },
            phong,
            dry_ground: Vec4::new(
                dry_ground_layer(&first, !skidded),
                dry_ground_layer(&second, !skidded),
                1.,   // authored dry-ground perceptual roughness
                0.25, // dielectric normal-incidence F0 = 0.16 * 0.25^2 = 1%
            ),
            textures: [
                first,
                second,
                macro_map.clone(),
                skids.clone().unwrap_or(macro_map),
            ],
            normal_map,
            scales: if skidded {
                Vec4::new(
                    scalar(b"Skid_A_Scale")?,
                    scalar(b"Skid_B_Scale")?,
                    scalar(b"Skid_C_Scale")?,
                    scalar(b"A_Offset")?,
                )
            } else {
                Vec4::ZERO
            },
            controls: Vec4::new(
                if skidded { scalar(b"B_Offset")? } else { 0. },
                if skidded && skids.is_some() { 1. } else { 0. },
                // Macro AO strength; -1 marks a material without a macro map.
                if has_macro { 1. } else { -1. },
                if world_mapped {
                    let scale = scalar(b"PScale")?;
                    if !scale.is_finite() || scale <= 0. {
                        return Err("surface PScale not positive".into());
                    }
                    1. / scale
                } else {
                    0.
                },
            ),
            colours: if skidded {
                [colour(b"SkidColour")?, colour(b"SkidColour2")?]
            } else {
                [Vec4::ZERO; 2]
            },
        };
        definitions.insert(String::from_utf8(id.to_vec())?, definition);
    }
    let sources = mesh::read_meshes(tree)?;
    let mut draws = BTreeMap::new();
    for draw in scene::read_static_draws(tree, &sources)? {
        let material = String::from_utf8(draw.material.to_vec())?;
        let Some(definition) = definitions.get(&material) else {
            continue;
        };
        let source = &sources[draw.source];
        let uv = source
            .additional_texcoords
            .first()
            .ok_or("surface UV1 absent")?;
        if uv.len() != source.positions.len() || source.colors_argb.len() != source.positions.len()
        {
            return Err("surface UV/mask count mismatch".into());
        }
        let uv = uv[draw.vertices.clone()].to_vec();
        if uv.iter().flatten().any(|v| !v.is_finite()) {
            return Err("surface UV1 nonfinite".into());
        }
        let normal_basis = definition
            .normal_map
            .as_ref()
            .and_then(|_| NormalBasis::from_draw(source, draw.vertices.clone(), &draw.transform));
        let masks = source.colors_argb[draw.vertices]
            .iter()
            .map(|&argb| mask(argb))
            .collect();
        if draws
            .insert(
                String::from_utf8(draw.id.to_vec())?,
                Draw {
                    material,
                    uv,
                    masks,
                    normal_basis,
                },
            )
            .is_some()
        {
            return Err("duplicate surface draw name".into());
        }
    }
    let mut textures = BTreeMap::new();
    let mut normal_maps = BTreeMap::new();
    let table = TrackFilter::read(textures_from)?;
    let mut filters = BTreeMap::new();
    for t in texture::read_textures(textures_from)? {
        let name = String::from_utf8(t.id.to_vec())?;
        if definitions.values().any(|d| d.textures.contains(&name)) {
            filters.insert(name.clone(), table[t.id]);
            textures.insert(name.clone(), t.validated_dds().0);
        }
        if t.format == texture::Format::Bc3
            && definitions.values().any(|d| d.normal_map.as_ref() == Some(&name))
        {
            filters.insert(name.clone(), table[t.id]);
            normal_maps.insert(name, t.validated_dds().0);
        }
    }
    for d in definitions.values() {
        if d.textures.iter().any(|name| !textures.contains_key(name)) {
            return Err("surface texture unresolved".into());
        }
    }
    println!(
        "track_surface prepared materials={} draws={} textures={} lighting=authored macro_ao_scale=sao_scale",
        definitions.len(),
        draws.len(),
        textures.len()
    );
    Ok(Source {
        definitions,
        draws,
        textures,
        normal_maps,
        filters,
    })
}

pub(crate) fn reflective_enabled(settings: &super::graphics::Settings) -> bool {
    settings.enhanced() && settings.track_grade && !matches!(settings.reflection_mode, 1 | 2)
        && crate::dev::var("GRID_DIAGNOSTIC_REFLECTIVE_ROAD_BASE").as_deref() != Ok("legacy")
}

/// Both families can occur in track and route packages. Whichever is found
/// first creates the one camera and mask shared by all their materials.
pub(crate) fn install_reflection(
    app: &mut App, root: &Path, route: &Route, settings: &super::graphics::Settings,
) -> Result<(), Box<dyn std::error::Error>> {
    // A simulation-only run can still load the layered surfaces. Neither
    // the screen mask nor the reflection filter exists without a render app.
    if !reflective_enabled(settings) || app.get_sub_app(bevy::render::RenderApp).is_none()
        || app.world().contains_resource::<PlanarReflection>()
    {
        return Ok(());
    }
    super::ground_ao::install_mask(app)?;
    let saved = crate::dev::var("GRID_DIAGNOSTIC_SAVED_ROAD_REFLECTION").ok();
    let mode = crate::dev::var("GRID_DIAGNOSTIC_ROAD_PLANAR");
    if matches!(mode.as_deref(), Ok("black" | "off")) {
        return Ok(());
    }
    let environment = Environment::for_route(root, route)?;
    let scale = |name| environment.lighting.scalar(name)
        .filter(|value| value.is_finite() && *value >= 0.)
        .ok_or("missing or invalid source road reflection scale");
    let scales = Vec2::new(scale("track_reflection_scale")?, scale("track_reflection_normal_scale")?);
    let (road, marking) = match crate::dev::var("GRID_DIAGNOSTIC_ROAD_PLANAR_RECEIVER").as_deref() {
        Ok("asphalt") => (true, false),
        Ok("marking") => (false, true),
        Ok("both") | Err(_) => (true, true),
        Ok(_) => return Err("planar receiver control must be asphalt, marking or both".into()),
    };
    let image = if let Some(path) = saved {
        load_saved_reflection(app, Path::new(&path))?
    } else {
        road_planar::install(app, root, route, &environment, UVec2::new(settings.width, settings.height))?
    };
    app.insert_resource(PlanarReflection { image, scales, road, marking });
    Ok(())
}

/// Issue 102: the road hands its one sun-shadow fetch to Bevy's directional
/// loop (`GRID_SUN_SHADOW_GIVEN`), which then gives any other shadow-mapped
/// directional light no shadow on the road. A race has one, the sun
/// (scene_setup.rs); a second one is logged once.
fn second_shadowed_light(lights: Query<&DirectionalLight>, mut warned: Local<bool>) {
    if *warned {
        return;
    }
    let count = lights.iter().filter(|light| light.shadow_maps_enabled).count();
    if count > 1 {
        error!("track_surface version=1 event=second_shadowed_light count={count}");
        *warned = true;
    }
}

pub fn install(
    app: &mut App,
    root: &Path,
    route: &Route,
    settings: &super::graphics::Settings,
    land: bool,
    rgb_overrides: Option<&Path>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut source = read_source(root, route)?;
    if land {
        let land = read_optional_package(root, route, "land.pssg")?;
        merge(&mut source, land, "land", true);
    }
    if let Some(manifest) = rgb_overrides {
        let used = source
            .draws
            .values()
            .flat_map(|draw| {
                source.definitions[&draw.material].textures[..2]
                    .iter()
                    .cloned()
            })
            .collect();
        super::surface_rgb::apply(manifest, &mut source.textures, &used)?;
    }
    let forward = !matches!(settings.reflection_mode, 1 | 2);
    if !reflective_enabled(settings) {
        source.definitions.values_mut().for_each(Definition::drop_reflection);
    }
    let encoded_road_definitions = source.definitions.values()
        .filter(|definition| definition.encoded_lighting == Some(EncodedLighting::Road)).count();
    let reflective_base_definitions = source.definitions.values()
        .filter(|definition| definition.encoded_lighting == Some(EncodedLighting::ReflectiveRoad)).count();
    println!("track_surface source_road enabled={} definitions={encoded_road_definitions}",
        forward && encoded_road_definitions != 0);
    if reflective_base_definitions != 0 {
        install_reflection(app, root, route, settings)?;
        let reflection_mode = if !app.world().contains_resource::<PlanarReflection>() { "black" }
            else if crate::dev::var("GRID_DIAGNOSTIC_SAVED_ROAD_REFLECTION").is_ok() { "saved" }
            else { "live" };
        println!("track_surface reflective_base_control enabled={forward} definitions={reflective_base_definitions} reflection={reflection_mode}");
    }
    // Even a disabled define leaves the shader's import to be resolved.
    super::night_lights::install_vehicle_receiver(app)?;
    let source_night = app.world().contains_resource::<super::night_lights::SourceNight>();
    let mut defs = Vec::new();
    if forward && source.definitions.values().any(|definition| definition.encoded_lighting.is_some()) {
        // The ordinary road and infield use the same contact target as
        // reflective roads. A dry route does not need a mirror camera.
        if reflective_enabled(settings) && app.get_sub_app(bevy::render::RenderApp).is_some() {
            super::ground_ao::install_mask(app)?;
        }
        if app.world().contains_resource::<super::timeline_lighting::TimelineLighting>() {
            app.insert_resource(InfieldLighting::Timeline);
        } else if let Ok(environment) = Environment::for_route(root, route)
            && let Some(light) = InfieldLight::fixed(&environment, source_night)
        {
            app.insert_resource(InfieldLighting::Fixed(light));
        }
    }
    if source_night
        && let Ok(environment) = Environment::for_route(root, route)
        && environment.mode() == Mode::ForcedNight
        && let Some(light) = InfieldLight::fixed(&environment, true)
    {
        app.world_mut().resource_mut::<super::night_lights::SourceNight>().light = Some((light, 1.));
    }
    if source_night {
        defs.push(super::night_lights::SOURCE_NIGHT_DEF.into());
    }
    // Fully replaced ordinary lighting is skipped on every platform (G465 on
    // macOS, issue 102 elsewhere); `GRID_ROAD_REPLACED_LIGHT=1` (or the older
    // `GRID_METAL_ROAD_LIGHT=0`) computes it as the reference.
    let skip_replaced = !crate::dev::var("GRID_ROAD_REPLACED_LIGHT").is_ok_and(|v| v == "1")
        && !crate::dev::var("GRID_METAL_ROAD_LIGHT").is_ok_and(|v| v == "0");
    // Without reflective roads no material takes the reflective path: compile
    // it out (`GRID_ROAD_KEEP_REFLECTIVE=1` keeps it, as the reference).
    let no_reflective = !reflective_enabled(settings)
        && !crate::dev::var("GRID_ROAD_KEEP_REFLECTIVE").is_ok_and(|v| v == "1");
    if skip_replaced {
        defs.push("GRID_SKIP_REPLACED_ROAD_LIGHT".into());
    }
    if no_reflective {
        defs.push("GRID_ROAD_NO_REFLECTIVE".into());
    }
    // Issue 102: one sun-shadow fetch per road fragment, handed to Bevy's
    // directional loop (third_party/README.md). `GRID_ROAD_SHADOW_EACH=1`
    // fetches it in each of the three places, as before.
    let shadow_once = !crate::dev::var("GRID_ROAD_SHADOW_EACH").is_ok_and(|v| v == "1");
    if shadow_once {
        defs.push("GRID_ROAD_SUN_SHADOW_ONCE".into());
        defs.push("GRID_SUN_SHADOW_GIVEN".into());
        app.add_systems(PostUpdate, second_shadowed_light);
    }
    // Issue 102 research: `GRID_ROAD_DROP=lowpass,normal,second,macro,skids,
    // specular,contact,ordinary` compiles those features out of the road shader
    // to measure their cost and their effect on the picture. Never a default.
    let drop: Vec<String> = crate::dev::var("GRID_ROAD_DROP")
        .map(|v| v.split(',').map(|s| s.trim().to_ascii_uppercase()).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    for feature in &drop {
        defs.push(format!("GRID_ROAD_DROP_{feature}").into());
    }
    println!(
        "track_surface skip_replaced_light={skip_replaced} no_reflective={no_reflective} sun_shadow_once={shadow_once} drop={}",
        drop.join(",").to_ascii_lowercase()
    );
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        SHADER.id(),
        Shader::from_wgsl_with_defs(
            concat!(include_str!("track_surface.wgsl"), "\n", include_str!("road_day.wgsl")),
            "grid_track_surface.wgsl",
            defs,
        ),
    )?;
    if !source.normal_maps.is_empty() {
        register_basis(app)?;
    }
    app.world_mut().resource_mut::<Assets<ShaderBuffer>>().insert(
        INFIELD_LIGHT.id(),
        ShaderBuffer::from(SharedInfieldLight::default()),
    )?;
    app.insert_resource(source)
        .init_resource::<SharedInfield>()
        .add_plugins(MaterialPlugin::<SurfaceMaterial>::default())
        .add_systems(PostStartup, attach)
        .add_systems(FixedUpdate, update_asphalt_softness.after(super::drive_tick));
    Ok(())
}

// Select only known standalone terrain layers. Mixed road-edge atlases are not
// classified wholesale: that would also dull their asphalt/paint texels.
fn dry_ground_layer(texture: &str, infield_shader: bool) -> f32 {
    let texture = texture.strip_prefix("land/").unwrap_or(texture);
    f32::from(
        infield_shader
            || matches!(
                texture,
                "don_infield1_d.tga"
                    | "don_infield2_d.tga"
                    | "don_infield2_varb_d.tga"
                    | "don_infield3_d.tga"
                    | "don_infield4_d.tga"
                    | "don_infield5_d.tga"
                    | "don_outfield_terrain_01_d.tga"
                    | "don_outfield_terrain_02_d.tga"
            ),
    )
}

// Code2 requests an authored U-band, not a whole-atlas terrain classification.
// Native source atlas review puts ground/gravel left of the white road line.
fn edge_ground_layer(texture: &str, standalone: f32, enabled: bool) -> f32 {
    let texture = texture.strip_prefix("land/").unwrap_or(texture);
    if enabled
        && standalone < 0.5
        && matches!(
            texture,
            "don_edge1to1_d.tga"
                | "don_edge1to1varb_d.tga"
                | "don_edge2to2_d.tga"
                | "don_edge3to1_d.tga"
        )
    {
        2.
    } else {
        standalone
    }
}

// Exact audited standalone layers only; edge/paint atlases must never be blurred.
fn asphalt_layer(name: &str) -> bool {
    matches!(name, "don_track1_d.tga" | "don_track2_d.tga" | "don_track3_d.tga" | "don_track4_d.tga")
}

// Narrow host-only lighting experiment: both layers must be audited pure road.
// Keep mixed atlases and every infield-family definition on their existing response.
fn standalone_asphalt(definition: &Definition) -> bool {
    definition.dry_ground.x == 0.
        && definition.dry_ground.y == 0.
        && asphalt_layer(&definition.textures[0])
        && asphalt_layer(&definition.textures[1])
}

// A direct function of physical speed, not render delta or displacement per frame.
// Fade in between 18 and108 km/h; reverse gets the same filtering at equal speed.
fn asphalt_bias(velocity: [f32; 4], maximum: f32) -> f32 {
    let speed = velocity[..3].iter().map(|v| v * v).sum::<f32>().sqrt();
    if !speed.is_finite() { return 0.; }
    let t = ((speed - 5.) / 25.).clamp(0., 1.);
    maximum * t * t * (3. - 2. * t)
}

fn update_asphalt_softness(
    driving: Option<Res<super::Driving>>,
    settings: Res<super::graphics::Settings>,
    mut materials: ResMut<Assets<SurfaceMaterial>>,
) {
    if settings.asphalt_soften == 0. { return; }
    let bias = driving.as_ref().map_or(0., |d| asphalt_bias(d.runtime.velocity(), settings.asphalt_soften));
    for (_, material) in materials.iter_mut() {
        if material.extension.bindings.sampling.w > 0. {
            material.extension.bindings.sampling.z = bias;
        }
    }
}

// uint_color_argb is stored A,R,G,B. It is a linear control, not sRGB albedo.
fn mask([a, r, g, b]: [u8; 4]) -> [f32; 4] {
    let mut controls = [r, g, b, a].map(|v| f32::from(v) / 255.);
    controls[1] = controls[1].min(0.5);
    controls
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn attach(
    mut commands: Commands,
    source: Res<Source>,
    settings: Res<super::graphics::Settings>,
    dynamic_ao: Option<Res<super::ground_ao::GroundAo>>,
    mut ao_buffers: ResMut<Assets<ShaderBuffer>>,
    query: Query<(
        Entity,
        &Name,
        &SourcePart,
        &Mesh3d,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    mut meshes: ResMut<Assets<Mesh>>,
    standard: Res<Assets<StandardMaterial>>,
    render_device: Option<Res<RenderDevice>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<SurfaceMaterial>>,
    infield_lighting: Option<Res<InfieldLighting>>,
    mut shared_infield: Option<ResMut<SharedInfield>>,
    saved_reflection: Option<Res<PlanarReflection>>,
    screen_ao: Option<Res<super::ground_ao::ScreenMask>>,
) {
    let shared_supported = render_device.as_deref().is_some_and(shared_infield_supported)
        && matches!(infield_lighting.as_deref(), Some(InfieldLighting::Timeline));
    if let Some(shared) = shared_infield.as_deref_mut() {
        shared.supported = shared_supported;
    }
    let shared_supported = shared_infield.as_deref().is_some_and(|shared| shared.supported);
    let screen_ao = screen_ao.filter(|_| render_device.as_deref().is_some_and(screen_ao_layout_supported));
    // Refuse a no-target comparison before mutating meshes, images or materials.
    if settings.asphalt_roughness.is_some() || settings.asphalt_grazing_gain.is_some() {
        let eligible = query.iter().any(|(_, name, identity, mesh, _)| {
            let Some(draw) = source.draws.get(name.as_str()) else { return false; };
            draw.material == identity.0
                && standalone_asphalt(&source.definitions[&draw.material])
                && meshes.get(&mesh.0).is_some_and(|mesh| mesh.count_vertices() == draw.uv.len())
        });
        assert!(eligible, "asphalt material pilot has no eligible attached standalone road draw");
    }
    let textures: BTreeMap<_, _> = source
        .textures
        .iter()
        .map(|(name, dds)| {
            let image = super::texture_upload::image(
                dds,
                settings.sampler(true),
                RenderAssetUsages::default(),
            )
            .expect("validated surface DDS");
            (name.clone(), images.add(image))
        })
        .collect();
    let mut encoded_infield = BTreeMap::new();
    if infield_lighting.is_some() {
        let names: BTreeSet<_> = source.definitions.values()
            .filter(|definition| definition.encoded_lighting.is_some())
            .flat_map(|definition| definition.textures[..3].iter().map(String::as_str))
            .collect();
        for name in names {
            let image = super::texture_upload::image_linear(
                &source.textures[name], source.filters[name].sampler(), RenderAssetUsages::default(),
            ).expect("validated encoded infield DDS");
            encoded_infield.insert(name, images.add(image));
        }
        println!("track_surface infield_source_light textures={} shared_infield={shared_supported}", encoded_infield.len());
    }
    // Skid red is a weight, not a color. Alpha in the macro map stays linear
    // even though its RGB color is decoded from sRGB by the GPU.
    let reflective_base_enabled = |kind| kind == Some(EncodedLighting::ReflectiveRoad)
        && infield_lighting.is_some();
    let authored = |kind: Option<EncodedLighting>| kind.is_some() && infield_lighting.is_some();
    let skid_textures: BTreeMap<_, _> = source
        .definitions
        .values()
        .map(|d| (d.textures[3].as_str(), authored(d.encoded_lighting)))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|(name, use_source)| {
            let sampler = if use_source { source.filters[name].sampler() } else { settings.sampler(true) };
            let image = super::texture_upload::image_linear(
                &source.textures[name],
                sampler,
                RenderAssetUsages::default(),
            )
            .expect("validated linear skid DDS");
            ((name, use_source), images.add(image))
        })
        .collect();
    let normal_supported = render_device.as_deref().is_some_and(normal_layout_supported);
    let saved_reflection = saved_reflection.filter(|_| {
        normal_supported && render_device.as_deref().is_some_and(saved_reflection_layout_supported)
    });
    let separate_sampler = render_device.as_deref().is_some_and(normal_sampler_supported);
    let load_reflection = saved_reflection.is_some() && !render_device.as_deref().is_some_and(reflection_sampler_supported);
    let ao_uniform = render_device.as_deref().is_some_and(ao_uniform);
    let load_contact = screen_ao.is_some() && !render_device.as_deref().is_some_and(screen_sampler_supported);
    println!("track_surface road_cars={}", if ao_uniform { "uniform" } else { "storage" });
    println!("track_surface wet reflection={} contact={} load_reflection={load_reflection} load_contact={load_contact}",
        saved_reflection.is_some(), screen_ao.is_some());
    let mut normal_maps = BTreeMap::new();
    if normal_supported {
        for (name, dds) in &source.normal_maps {
            match super::texture_upload::image_linear(
                dds, source.filters[name].sampler(), RenderAssetUsages::default(),
            ) {
                Ok(image) => { normal_maps.insert(name.as_str(), images.add(image)); }
                Err(error) => { warn!("track surface normal {name} unavailable: {error}"); }
            }
        }
    }
    let mut basis_draws = 0;
    let mut basis_fallbacks = 0;
    let dynamic_ao = dynamic_ao.as_deref()
        .filter(|_| render_device.as_deref().is_some_and(dynamic_ao_layout_supported));
    let ao_buffer = dynamic_ao.map_or_else(
        || {
            let mut buffer = ShaderBuffer::with_size(super::ground_ao::BUFFER_BYTES, RenderAssetUsages::RENDER_WORLD);
            buffer.buffer_description.usage |= BufferUsages::UNIFORM;
            ao_buffers.add(buffer)
        },
        |ao| ao.buffer.clone(),
    );
    let mut handles = BTreeMap::new();
    let mut attached = 0;
    let mut mismatched = 0;
    let mut roughness_draws = 0;
    let mut roughness_materials = 0;
    let mut grazing_draws = 0;
    let mut grazing_materials = 0;
    for (entity, name, identity, mesh, base) in &query {
        let Some(draw) = source.draws.get(name.as_str()) else {
            continue;
        };
        if draw.material != identity.0 {
            continue;
        }
        let mut target = meshes.get_mut(&mesh.0).expect("surface mesh ready");
        // IDs are package-local: a same-named part of another package with
        // another vertex count keeps its plain material.
        if target.count_vertices() != draw.uv.len() {
            mismatched += 1;
            continue;
        }
        target.insert_attribute(Mesh::ATTRIBUTE_UV_1, draw.uv.clone());
        target.insert_attribute(Mesh::ATTRIBUTE_COLOR, draw.masks.clone());
        let d = &source.definitions[&draw.material];
        let normal_map = d.normal_map.as_deref().and_then(|name| normal_maps.get(name));
        if normal_map.is_some() {
            let (tangent, binormal) = if let Some(basis) = &draw.normal_basis {
                basis_draws += 1;
                (basis.tangent.clone(), basis.binormal.clone())
            } else {
                basis_fallbacks += 1;
                // Match all draws sharing the material's batch layout.
                let zero = vec![[0.; 3]; draw.uv.len()];
                (zero.clone(), zero)
            };
            target.insert_attribute(SOURCE_TANGENT, tangent);
            target.insert_attribute(SOURCE_BINORMAL, binormal);
        }
        let roughness = settings.asphalt_roughness.filter(|_| standalone_asphalt(d));
        let grazing_gain = settings.asphalt_grazing_gain.filter(|_| standalone_asphalt(d));
        if grazing_gain.is_some() { grazing_draws += 1; }
        if roughness.is_some() { roughness_draws += 1; }
        let handle = handles
            .entry(draw.material.clone())
            .or_insert_with(|| {
                let mut base = standard
                    .get(&base.0)
                    .expect("source base material ready")
                    .clone();
                // The extension composes albedo explicitly; never tint by mask colors.
                base.base_color_texture = None;
                let reflective_base = reflective_base_enabled(d.encoded_lighting);
                let reflection = saved_reflection.as_deref().filter(|map| reflective_base && map.road);
                if dynamic_ao.is_some() || reflective_base {
                    base.opaque_render_method = bevy::material::OpaqueRendererMethod::Forward;
                }
                if let Some(roughness) = roughness {
                    base.perceptual_roughness = roughness;
                    roughness_materials += 1;
                }
                if grazing_gain.is_some() { grazing_materials += 1; }
                let alternate_colour = authored(d.encoded_lighting)
                    .then(|| std::array::from_fn(|i| encoded_infield[d.textures[i].as_str()].clone()));
                // Prefer screen-space contact for authored passes. Keep the
                // direct volume fallback only if this receiver has no mask.
                let contact = screen_ao.as_deref().filter(|_| alternate_colour.is_some());
                let normal_sampler = separate_sampler && normal_map.is_some() && authored(d.encoded_lighting);
                let mut extension = Surface { normal_sampler, load_reflection, load_contact, ao_uniform, alternate_colour, shared: shared_supported, bindings: SurfaceBindings {
                        normal: normal_map.cloned(),
                        dynamic_ao_atlas: dynamic_ao.filter(|_| contact.is_none()).map(|ao| ao.atlas.clone()),
                        dynamic_ao_volumes: ao_buffer.clone(),
                        infield_light: INFIELD_LIGHT,
                        saved_reflection: reflection.map(|reflection| reflection.image.clone()),
                        screen_ao: contact.filter(|mask| mask.road).map(|mask| mask.image.clone()),
                        first: textures[&d.textures[0]].clone(),
                        second: textures[&d.textures[1]].clone(),
                        macro_map: textures[&d.textures[2]].clone(),
                        skids: skid_textures[&(d.textures[3].as_str(), authored(d.encoded_lighting))].clone(),
                        scales: d.scales,
                        sampling: Vec4::new(
                            if settings.surface_view_mip_bias { 1. } else { 0. },
                            settings.surface_specular.control(),
                            0.,
                            if settings.asphalt_soften > 0. {
                                f32::from(asphalt_layer(&d.textures[0]))
                                    + 2. * f32::from(asphalt_layer(&d.textures[1]))
                            } else { 0. },
                        ),
                        rgb_filter: Vec4::new(settings.asphalt_filter_strength, grazing_gain.unwrap_or(0.), f32::from(reflective_base), 0.),
                        phong: d.phong,
                        phong_light: settings.baseline_specular.map_or(Vec4::ZERO, |p| {
                            Vec4::new(p.colour[0], p.colour[1], p.colour[2], 1.)
                        }),
                        phong_direction: settings.baseline_specular.map_or(Vec4::ZERO, |p| {
                            Vec3::from_array(p.direction_to_light).normalize().extend(0.)
                        }),
                        // Macro AO strength from the route's lighting (`controls.z` > 0).
                        controls: if d.controls.z > 0. {
                            Vec4::new(d.controls.x, d.controls.y, settings.surface_ao_scale, d.controls.w)
                        } else {
                            d.controls
                        },
                        skid_colour: d.colours[0],
                        skid_colour2: d.colours[1],
                        dry_ground: Vec4::new(
                            edge_ground_layer(
                                &d.textures[0],
                                d.dry_ground.x,
                                settings.ground_edge_pilot,
                            ),
                            edge_ground_layer(
                                &d.textures[1],
                                d.dry_ground.y,
                                settings.ground_edge_pilot,
                            ),
                            d.dry_ground.z,
                            d.dry_ground.w,
                        ),
                        infield_sun: Vec4::ZERO,
                        infield_back: Vec4::ZERO,
                        infield_ambient: Vec4::ZERO,
                        infield_direction: Vec4::ZERO,
                        // The authored road and infield programs share this specular gain.
                        infield_specular: Vec4::W * d.encoded_lighting.map_or(0., |_| 4.),
                        infield_specular_direction: Vec4::ZERO,
                        infield_fog: Vec4::ZERO,
                        reflection_scales: reflection.map_or(Vec4::ZERO, |reflection| reflection.scales.extend(0.).extend(0.)),
                }};
                if let Some(InfieldLighting::Fixed(light)) = infield_lighting.as_deref() {
                    extension.set_infield_light(*light);
                }
                materials.add(ExtendedMaterial { base, extension })
            })
            .clone();
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(handle));
        attached += 1;
    }
    if !source.normal_maps.is_empty() {
        println!(
            "track_surface_normal layout_supported={normal_supported} maps={} basis_draws={basis_draws} basis_fallbacks={basis_fallbacks}",
            normal_maps.len(),
        );
    }
    println!("asphalt_soften maximum={} scope=don_track1-4-rgb-only speed_mps=5..30 default=off alpha_macro_skids=preserved", settings.asphalt_soften);
    println!("asphalt_filter_strength value={} scope=rgb-only alpha_macro_skids=preserved", settings.asphalt_filter_strength);
    if let Some(value) = settings.asphalt_roughness {
        println!("asphalt_roughness value={value} source_materials={roughness_materials} source_draws={roughness_draws} before_static_batch=true scope=standalone-don-track1-4-both-layers authored=true default=off masks_rgb_ground_motion=unchanged");
    }
    if let Some(gain) = settings.asphalt_grazing_gain {
        println!("asphalt_grazing gain={gain} ndotv_full=0.10 ndotv_off=0.35 source_materials={grazing_materials} source_draws={grazing_draws} before_static_batch=true scope=standalone-don-track1-4-both-layers-source-base authored_view_dependent_F0=true independent_physical_F90=false default=off alpha_rgb_macro_skids_ground_roughness_motion=unchanged");
    }
    println!("track_surface_sampling view_mip_bias={} default=false scope=source-layer-macro-skid-samples", settings.surface_view_mip_bias);
    println!(
        "track_surface attached draws={attached} of={} mismatched={mismatched} materials={} specular={:?} source_phong={} uv1=true masks=linear-ARGB-to-RGBA",
        source.draws.len(),
        handles.len(),
        settings.surface_specular,
        settings.baseline_specular.is_some()
    );
    if attached != source.draws.len() {
        warn!(
            "track surface: {} of {} source draws attached",
            attached,
            source.draws.len()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_focus_car_part_carries_its_marker() {
        let mut world = World::new();
        let car = world.spawn(SourcePart("car0/Car Body Paint".into())).id();
        let others = ["car1/Car Body Paint", "don_road", "car0"].map(|name| world.spawn(SourcePart(name.into())).id());
        let marked = |world: &mut World| world.query_filtered::<Entity, With<FocusPart>>().iter(world).collect::<Vec<_>>();
        assert_eq!(marked(&mut world), [car]);
        // A part that gets another name follows it, both ways.
        world.entity_mut(others[1]).insert(SourcePart("car0/Cabin".into()));
        world.entity_mut(car).insert(SourcePart("don_road".into()));
        assert_eq!(marked(&mut world), [others[1]]);
    }

    #[test]
    fn wet_bindings_fit_both_fragment_limits() {
        let mut limits = bevy::render::settings::WgpuLimits {
            max_samplers_per_shader_stage: 16,
            max_sampled_textures_per_shader_stage: 24,
            ..default()
        };
        let desktop = [6, 6];
        assert!(!fragment_maps_fit(&limits, desktop, [7, 5]));
        assert!(!fragment_maps_fit(&limits, desktop, [8, 6]));
        assert!(fragment_maps_fit(&limits, desktop, [8, 4]));
        assert!(fragment_maps_fit(&limits, desktop, [5, 4]));
        limits.max_sampled_textures_per_shader_stage = 23;
        assert!(!fragment_maps_fit(&limits, desktop, [8, 4]));
        assert!(fragment_maps_fit(&limits, desktop, [7, 4]));
        limits.max_sampled_textures_per_shader_stage = 24;
        let standard = [5, 5];
        assert!(fragment_maps_fit(&limits, standard, [7, 5]));
        assert!(!fragment_maps_fit(&limits, standard, [8, 6]));
        limits.max_samplers_per_shader_stage = 17;
        assert!(fragment_maps_fit(&limits, standard, [8, 6]));
        limits.max_sampled_textures_per_shader_stage = 19;
        assert!(!fragment_maps_fit(&limits, standard, [5, 5]));
        assert!(fragment_maps_fit(&limits, standard, [3, 3]));
    }

    #[test]
    fn headless_reflective_surfaces_do_not_install_gpu_passes() {
        let mut app = App::new();
        let settings = crate::graphics::Settings {
            preset: crate::graphics::Preset::Enhanced,
            track_grade: true,
            reflection_mode: 0,
            ..default()
        };
        let route = Route::new("tracks/example/test/route_0").unwrap();
        install_reflection(&mut app, Path::new("no-assets-required"), &route, &settings).unwrap();
        assert!(!app.world().contains_resource::<PlanarReflection>());
        assert!(!app.world().contains_resource::<crate::ground_ao::ScreenMask>());
    }

    #[test]
    fn specular_diagnostic_eligibility_preserves_off_and_requires_source_track() {
        for layered in [false, true] {
            for track_scene in [false, true] {
                for collision in [false, true] {
                    assert!(Specular::Off.validate_context(layered, track_scene, collision).is_ok());
                    for mode in [Specular::SourceBase, Specular::WhiteControl] {
                        assert_eq!(mode.validate_context(layered, track_scene, collision).is_ok(),
                                   layered && track_scene && !collision);
                    }
                }
            }
        }
    }
    #[test]
    fn specular_parser_accepts_only_explicit_modes_and_keeps_off_default() {
        assert_eq!(Specular::default(), Specular::Off);
        assert_eq!(Specular::parse("off"), Ok(Specular::Off));
        assert_eq!(Specular::parse("source-base"), Ok(Specular::SourceBase));
        assert_eq!(Specular::parse("white-control"), Ok(Specular::WhiteControl));
        for invalid in ["", "source", "on", "SourceBase", "source-base "] {
            assert!(Specular::parse(invalid).is_err());
        }
    }

    #[test]
    fn asphalt_softness_protects_mixed_atlases_and_unrelated_routes() {
        for name in ["don_track1_d.tga", "don_track2_d.tga", "don_track3_d.tga", "don_track4_d.tga"] {
            assert!(asphalt_layer(name));
        }
        for name in ["don_edge1to1_d.tga", "don_decals_01_d.tga", "don_rumble_strip_03_d.tga", "don_infield1_d.tga", "land/don_track1_d.tga", "other_track1_d.tga"] {
            assert!(!asphalt_layer(name));
        }
        assert_eq!(asphalt_bias([0.; 4], 4.), 0.);
        assert_eq!(asphalt_bias([5., 0., 0., 0.], 4.), 0.);
        assert_eq!(asphalt_bias([60., 0., 0., 0.], 4.), 4.);
        assert_eq!(asphalt_bias([-60., 0., 0., 0.], 4.), 4.);
        assert_eq!(asphalt_bias([f32::NAN, 0., 0., 0.], 4.), 0.);
        let samples: Vec<_> = (0..=120).map(|v| asphalt_bias([v as f32, 0., 0., 0.], 4.)).collect();
        assert!(samples.windows(2).all(|p| p[0] <= p[1]));
        assert!(samples.iter().all(|v| (0.0..=4.0).contains(v)));
    }

    fn purchased_root() -> std::path::PathBuf {
        std::env::var_os("GRID_GAME_ROOT")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| r"C:\Program Files (x86)\Steam\steamapps\common\Grid".into())
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT or the default Windows Steam installation"]
    fn purchased_surfaces_resolve_both_uv_sets_and_all_layers() {
        let source = read_source(&purchased_root(), &Route::default()).unwrap();
        assert_eq!(source.definitions.len(), 94);
        assert!(!source.draws.is_empty());
        assert!(source.draws.values().all(|d| d.uv.len() == d.masks.len()));
        assert!(
            source
                .draws
                .values()
                .flat_map(|d| &d.masks)
                .any(|m| m[0] > 0. && m[0] < 1.)
        );
        println!(
            "surface_asset_validation draws={} materials={} textures={}",
            source.draws.len(),
            source.definitions.len(),
            source.textures.len()
        );
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT or the default Windows Steam installation"]
    fn purchased_surfaces_resolve_on_every_track() {
        let root = &purchased_root();
        for track in [
            "europe/istanbul_park",
            "europe/jarama",
            "europe/le_mans",
            "europe/milan",
            "europe/nurburgring",
            "europe/spa_francorchamps",
            "japan/haruna",
            "japan/okutama",
            "japan/shibuya",
            "japan/yokohama_docks",
            "usa/detroit",
            "usa/long_beach",
            "usa/san_fran",
            "usa/washington",
        ] {
            let route = Route::new(&format!("tracks/{track}/route_0")).unwrap();
            let source = read_source(root, &route).unwrap();
            // land.pssg is layered in enhanced only (Donington); Milan's has no
            // static draws at all.
            let land = read_optional_package(root, &route, "land.pssg");
            let world_mapped = source.definitions.values().filter(|d| d.controls.w > 0.).count();
            let without_macro = source.definitions.values().filter(|d| d.controls.z < 0.).count();
            // Every road and infield material saves its Phong constants.
            let phong = source.definitions.values().filter(|d| d.phong.x > 0.).count();
            println!(
                "surface {track} materials={} draws={} textures={} wsm={world_mapped} no_macro={without_macro} phong={phong} land={}",
                source.definitions.len(),
                source.draws.len(),
                source.textures.len(),
                land.map_or_else(|e| e.to_string(), |l| format!("{}/{}", l.definitions.len(), l.draws.len()))
            );
            assert!(!source.draws.is_empty(), "{track}");
            assert!(source.draws.values().all(|d| d.uv.len() == d.masks.len()));
            // No material falls back to the engine's own light: Haruna's rock
            // walls did, two to three times too bright at night.
            for (name, d) in &source.definitions {
                assert!(d.encoded_lighting.is_some(), "{track} {name}");
            }
            if track == "japan/haruna" {
                assert_eq!(world_mapped, 36);
                assert!(source.definitions.values().all(|d| d.controls.w <= 0. || d.normal_map.is_some()));
            }
            // Every route's own road (routesplit.pssg, docs/SKY.md section 8) on the track's
            // textures.
            for r in 1..10 {
                let route = Route::new(&format!("tracks/{track}/route_{r}")).unwrap();
                if !grid_formats::game_fs::is_file(root.join(route.file("routesplit.pssg"))) {
                    continue;
                }
                let source = read_source(root, &route).unwrap();
                let split = source.draws.keys().filter(|k| k.starts_with("route/")).count();
                println!("surface {} route_draws={split}", route.path());
            }
            let split = source.draws.keys().filter(|k| k.starts_with("route/")).count();
            println!("surface {track}/route_0 route_draws={split}");
            if track == "usa/washington" {
                assert_eq!(split, 180);
            }
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn purchased_road_filters_follow_track_route_and_land_owners() {
        use bevy::image::{ImageAddressMode, ImageSampler};
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        // Entries are diffuse 1, diffuse 2, macro, skid, then optional normal.
        // An absent skid uses the macro; an absent macro uses the first layer.
        for (track, material, anisotropy, clamp_u) in [
            ("japan/shibuya", "track4/5_varb!0", [4, 4, 2, 6, 2], 0),
            ("europe/milan", "route/old_tc1", [6, 6, 4, 6, 8], 0),
            ("usa/detroit", "track4/5_varb!0", [6, 6, 8, 8, 4], 0),
            ("europe/donington", "land/sideroads", [6, 6, 4, 4, 0], 0),
            ("europe/donington", "ID8 to 1", [6, 6, 6, 1, 0], 2),
            ("europe/jarama", "ID5 to 1", [6, 6, 6, 6, 0], 4),
        ] {
            let route = Route::new(&format!("tracks/{track}/route_0")).unwrap();
            let mut source = read_source(&root, &route).unwrap();
            let land = material.starts_with("land/");
            if land {
                let part = read_optional_package(&root, &route, "land.pssg").unwrap();
                merge(&mut source, part, "land", true);
            }
            let d = &source.definitions[material];
            assert!(d.encoded_lighting.is_some(), "{track} {material}");
            assert_eq!(d.normal_map.is_some(), anisotropy[4] != 0);
            for (slot, name) in d.textures.iter().chain(&d.normal_map).enumerate() {
                assert_eq!(name.starts_with("land/"), land);
                assert!(!name.starts_with("route/"));
                let ImageSampler::Descriptor(s) = source.filters[name].sampler() else {
                    panic!("{track} {name} has no explicit sampler");
                };
                assert_eq!(s.anisotropy_clamp, anisotropy[slot], "{track} {name}");
                let u = if slot < clamp_u {
                    ImageAddressMode::ClampToEdge
                } else {
                    ImageAddressMode::Repeat
                };
                assert_eq!(s.address_mode_u, u, "{track} {name}");
                assert_eq!(s.address_mode_v, ImageAddressMode::Repeat, "{track} {name}");
            }
        }
    }


    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn purchased_surface_normals_resolve_route_and_track_bases() {
        let root = std::path::PathBuf::from(
            std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"),
        );
        for (path, track_positive, route_positive) in [
            ("tracks/europe/donington/route_0", false, false),
            ("tracks/usa/detroit/route_8", true, true),
            ("tracks/usa/washington/route_0", true, true),
            ("tracks/europe/le_mans/route_0", true, false),
            ("tracks/europe/milan/route_0", false, true),
            ("tracks/japan/shibuya/route_0", true, false),
            ("tracks/japan/shibuya/route_7", true, false),
        ] {
            let route = Route::new(path).unwrap();
            let source = read_source(&root, &route).unwrap();
            let mut accepted = [0; 2];
            for (id, draw) in &source.draws {
                let Some(name) = &source.definitions[&draw.material].normal_map else {
                    continue;
                };
                assert_eq!(&source.normal_maps[name][84..88], b"DXT5", "{path} {name}");
                let Some(basis) = &draw.normal_basis else {
                    continue;
                };
                assert_eq!(basis.tangent.len(), draw.uv.len(), "{path} {id}");
                assert_eq!(basis.binormal.len(), draw.uv.len(), "{path} {id}");
                accepted[usize::from(id.starts_with("route/"))] += 1;
            }
            assert_eq!(accepted.map(|count| count > 0), [track_positive, route_positive], "{path}");
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn purchased_infield_normals_keep_their_source_bases() {
        let root = std::path::PathBuf::from(
            std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"),
        );
        for (path, draw_id, map) in [
            ("tracks/europe/le_mans/route_0", "!Wp", "lem_edge_n.tga"),
            (
                "tracks/usa/washington/route_0",
                "route/!cK",
                "was_feature1_n.tga",
            ),
            // This one has invalid vectors in a few vertices.
            (
                "tracks/usa/washington/route_2",
                "route/!Q",
                "was_feature1_n.tga",
            ),
        ] {
            let route = Route::new(path).unwrap();
            let source = read_source(&root, &route).unwrap();
            let draw = &source.draws[draw_id];
            assert_eq!(
                source.definitions[&draw.material].normal_map.as_deref(),
                Some(map)
            );
            assert_eq!(&source.normal_maps[map][84..88], b"DXT5");
            let basis = draw.normal_basis.as_ref().unwrap_or_else(|| panic!("{path} {draw_id}"));
            assert!(basis.tangent.iter().chain(&basis.binormal).flatten().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn mask_channels_are_linear_controls() {
        assert_eq!(mask([255, 0, 255, 128]), [0., 0.5, 128. / 255., 1.]);
        // Clamping after interpolation differs: midpoint of 0 and 255 must be
        // 0.25, not 0.5. The source clamps in the vertex program.
        let midpoint = (mask([255, 0, 0, 0])[1] + mask([255, 0, 255, 0])[1]) / 2.;
        assert_eq!(midpoint, 0.25);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn purchased_empty_land_surface_adapter_returns_no_resources() {
        let root = std::path::PathBuf::from(
            std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"),
        );
        let bytes = grid_formats::game_fs::read(root.join("tracks/japan/shibuya/land.pssg")).unwrap();
        let surface = read_optional_bytes(&bytes).unwrap();
        assert!(surface.definitions.is_empty());
        assert!(surface.draws.is_empty());
        assert!(surface.textures.is_empty());
    }
}

#[cfg(test)]
mod shared_infield_tests {
    use bevy::{math::Vec4, render::settings::WgpuLimits};
    use grid_formats::track_lighting::{Fog, Sun};

    use super::{InfieldLight, SharedInfieldLight, shared_infield_limits_supported, trial_fixture};
    use crate::{effective_lighting::EffectiveLighting, graphics::Phong};

    fn sample(scale: f32, weight: f32) -> InfieldLight {
        InfieldLight {
            rgb: EffectiveLighting { sun: [0.9 * scale, 0.8, 0.7], back: [0.1, 0.2 * scale, 0.3],
                ambient: [0.2, 0.25, 0.3 * scale] },
            sun: Sun { height_degrees: 30. * scale, rotation_degrees: 40. },
            phong: Some(Phong { colour: [scale, 0.5, 0.25], direction_to_light: [0., 1., 0.] }),
            shadow_strength: 0.6,
            fog: Some(Fog { base_height: 0., top_height: 10., distance: 900., density_cap: 0.4,
                colour: [0.5, 0.6, 0.7], brightness: scale }),
            emissive_time: 0.,
            weight,
        }
    }

    /// CPU copy of `infield_terms` in track_surface.wgsl.
    fn merged(own: [Vec4; 7], shared: &SharedInfieldLight) -> [Vec4; 7] {
        if shared.flags.x > 0.5 && own[3].w > 0. {
            [shared.sun, shared.back, shared.ambient, shared.direction,
             shared.specular.truncate().extend(own[4].w), shared.specular_direction, shared.fog]
        } else {
            own
        }
    }

    fn terms(material: &super::Surface) -> [Vec4; 7] {
        let b = &material.bindings;
        [b.infield_sun, b.infield_back, b.infield_ambient, b.infield_direction,
         b.infield_specular, b.infield_specular_direction, b.infield_fog]
    }

    #[test]
    fn reflective_surface_keeps_encoded_maps_at_zero_day_weight() {
        let mut wet = trial_fixture().extension;
        wet.alternate_colour = Some(Default::default());
        let mut dry = wet.clone();
        wet.bindings.rgb_filter.z = 1.;
        for weight in [0., 0.5, 1., 0.] {
            wet.set_infield_light(sample(1., weight));
            dry.set_infield_light(sample(1., weight));
            assert_eq!(wet.bindings.infield_direction.w, 1.);
            assert_eq!(dry.bindings.infield_direction.w, weight);
        }
    }

    /// Every reflective road keeps the original's light when the picture mode has no road reflections.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn a_road_without_its_reflection_keeps_the_source_light() {
        use super::{Definition, EncodedLighting, read_source};
        use grid_tools::route::Route;
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let mut source = read_source(&root, &Route::new("tracks/japan/shibuya/route_0").unwrap()).unwrap();
        let reflective: Vec<String> = source.definitions.iter()
            .filter(|(_, d)| d.encoded_lighting == Some(EncodedLighting::ReflectiveRoad))
            .map(|(name, _)| name.clone()).collect();
        assert_eq!(reflective.len(), 59);
        source.definitions.values_mut().for_each(Definition::drop_reflection);
        for name in reflective {
            let d = &source.definitions[&name];
            assert!(d.encoded_lighting == Some(EncodedLighting::Road) && d.phong == Vec4::ZERO, "{name}");
        }
    }

    /// A forced night has the authored light only where its lamps can reach
    /// the authored programs; a day route keeps its light either way.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn forced_night_light_needs_the_lamps() {
        use grid_tools::{environment::Environment, route::Route};
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for (route, by_day) in [
            ("tracks/japan/haruna/route_0", true),
            ("tracks/japan/haruna/route_1", false),
            ("tracks/japan/haruna/route_9", false),
        ] {
            let route = Route::new(route).unwrap();
            let environment = Environment::for_route(&root, &route).unwrap();
            assert_eq!(InfieldLight::fixed(&environment, false).is_some(), by_day);
            let light = InfieldLight::fixed(&environment, true).unwrap();
            assert_eq!(light.weight, 1.);
            assert!(light.rgb.sun.iter().chain(&light.rgb.ambient).all(|c| c.is_finite()));
        }
    }

    #[test]
    fn shared_merge_matches_per_material_write() {
        let mut material = trial_fixture().extension;
        material.alternate_colour = Some(Default::default());
        material.bindings.infield_specular.w = 4.;
        // The crossing write the shared path still performs per material.
        material.set_infield_light(sample(1., 0.3));
        let after_crossing = terms(&material);
        let next = sample(1.7, 0.8);
        let mut expected = material.clone();
        expected.set_infield_light(next);
        assert_eq!(merged(after_crossing, &SharedInfieldLight::new(next)), terms(&expected));
        // Unapplied buffer and inactive materials keep their own values.
        assert_eq!(merged(after_crossing, &SharedInfieldLight::default()), after_crossing);
        let mut off = after_crossing;
        off[3].w = 0.;
        assert_eq!(merged(off, &SharedInfieldLight::new(next)), off);
    }

    /// A material that binds the shared buffer is not written for a new
    /// lobe; the buffer holds it, and infield samples keep it.
    #[test]
    fn shared_phong_writes_only_the_buffer() {
        use bevy::{asset::Assets, render::storage::ShaderBuffer};
        let mut materials = Assets::<super::SurfaceMaterial>::default();
        let mut fixture = trial_fixture();
        fixture.extension.shared = true;
        let before = (fixture.extension.bindings.phong_light, fixture.extension.bindings.phong_direction);
        let id = materials.add(fixture).id();
        let mut buffers = Assets::<ShaderBuffer>::default();
        buffers.insert(super::INFIELD_LIGHT.id(), ShaderBuffer::from(SharedInfieldLight::default())).unwrap();
        let mut shared = super::SharedInfield { supported: true, value: SharedInfieldLight::default() };
        let mut set = |shared: &mut super::SharedInfield, direction| super::set_phong_lighting(
            &mut materials, Some((&mut buffers, shared)), [1., 2., 3.], direction);
        assert_eq!(set(&mut shared, Some([0., 2., 0.])), (1, 1));
        assert_eq!(set(&mut shared, Some([0., 2., 0.])), (1, 0));
        // No direction keeps the last one, as the per-material path does.
        assert_eq!(set(&mut shared, None), (1, 0));
        assert_eq!(shared.value.phong_light, Vec4::new(1., 2., 3., 1.));
        assert_eq!(shared.value.phong_direction, Vec4::new(0., 1., 0., 1.));
        let material = &materials.get(id).unwrap().extension.bindings;
        assert_eq!((material.phong_light, material.phong_direction), before);
        // The per-material path writes what the shader reads from the buffer.
        let mut own = trial_fixture();
        own.extension.bindings.phong_light.w = 1.;
        let mut own_assets = Assets::<super::SurfaceMaterial>::default();
        let own_id = own_assets.add(own).id();
        assert_eq!(super::set_phong_lighting(&mut own_assets, None, [1., 2., 3.], Some([0., 2., 0.])), (1, 1));
        let own = &own_assets.get(own_id).unwrap().extension.bindings;
        assert_eq!(own.phong_light.truncate(), shared.value.phong_light.truncate());
        assert_eq!(own.phong_direction.truncate(), shared.value.phong_direction.truncate());
        super::set_infield_light(&mut materials, &mut buffers, Some(&mut shared), sample(1., 0.5));
        assert_eq!(shared.value.flags.x, 1.);
        assert_eq!(shared.value.phong_light, Vec4::new(1., 2., 3., 1.));
    }

    #[test]
    fn shared_infield_needs_a_free_storage_slot() {
        let mut limits = WgpuLimits {
            max_bindings_per_bind_group: 1000,
            max_storage_buffers_per_shader_stage: 8,
            ..WgpuLimits::default()
        };
        assert!(shared_infield_limits_supported(&limits, false));
        assert!(!shared_infield_limits_supported(&limits, true));
        limits.max_storage_buffers_per_shader_stage = 9;
        assert!(shared_infield_limits_supported(&limits, true));
        limits.max_bindings_per_bind_group = 113;
        assert!(!shared_infield_limits_supported(&limits, false));
    }

    #[test]
    fn the_roads_cars_are_a_uniform_buffer_only_where_the_stage_has_room() {
        let mut limits = WgpuLimits { max_uniform_buffers_per_shader_stage: 24, ..WgpuLimits::default() };
        assert!(super::ao_uniform_fits(true, &limits) && !super::ao_uniform_fits(false, &limits));
        limits.max_uniform_buffers_per_shader_stage = 12;
        assert!(!super::ao_uniform_fits(true, &limits));
    }
}
