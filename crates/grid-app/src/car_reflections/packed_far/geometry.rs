//! Candidate ornament writers for the private vehicle passes.
mod admission;
pub(crate) mod timeline;

use self::admission::{FACE_SLOTS, FaceCull, face_slot};
use super::{FAR_NEAR, FORMAT, Face as PackedFace, Projector, Selection, geometry_face};
use crate::{
    mapped_ornament::LoadingLight,
    ornament_lod::{self, Lods, OrnamentLevel, ReflectionPlacement},
    track_surface::SourcePart,
};
use bevy::{
    asset::{AssetId, RenderAssetUsages, uuid_handle},
    camera::{
        primitives::Aabb,
        visibility::{RenderLayers, VisibilitySystems},
    },
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    light::NotShadowCaster,
    mesh::MeshVertexBufferLayoutRef,
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::render_resource::*,
    shader::ShaderRef,
};
use grid_formats::{game_fs, track_visibility};
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};

pub(super) const FAR_LAYER: usize = 23;
pub(super) const NEAR_LAYER: usize = 31;
const NEAR_CULL: f32 = 15.;
const SHADER: Handle<Shader> = uuid_handle!("f383c3c4-e11a-4eab-886b-084dc9d686b2");

pub(super) fn face_layer(near: bool, face: usize) -> usize {
    32 + face_slot(near, face)
}

#[derive(Resource)]
struct RouteVisibility {
    index: Option<track_visibility::Visibility>,
    size: f32,
    far: f32,
}

#[derive(Resource)]
pub(crate) struct OrdinaryReady;

#[derive(Resource)]
struct Admission {
    control: SelectionControl,
    require_ordinary_inputs: bool,
}

#[derive(Resource)]
pub(crate) struct Sources {
    pub(crate) light: LoadingLight,
    pub(crate) ao_by_material: BTreeMap<String, (GeometryKind, Handle<Image>)>,
    pub(crate) ambient_by_material: BTreeMap<String, Vec3>,
    pub(crate) emissive_by_material: BTreeMap<String, CubeEmission>,
}

pub(crate) struct CubeEmission {
    /// `None`: the program emits nothing.
    pub(crate) image: Option<Handle<Image>>,
    pub(crate) ao: Option<Handle<Image>>,
    pub(crate) gain: f32,
    pub(crate) fixed_fill: bool,
    pub(crate) two_sided: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GeometryKind {
    Plain,
    Mapped,
    Ambient,
    Emissive,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct PackedProgram {
    emissive: bool,
    two_sided: bool,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
#[bind_group_data(PackedProgram)]
struct PackedAo {
    #[texture(0)]
    #[sampler(1)]
    diffuse: Handle<Image>,
    #[texture(2)]
    #[sampler(3)]
    ao: Handle<Image>,
    #[uniform(4)]
    light: LoadingLight,
    #[uniform(5)]
    writer_marker: Vec4,
    #[uniform(6)]
    ambient_addend: Vec4,
    #[texture(7)]
    #[sampler(8)]
    emission: Handle<Image>,
    #[uniform(9)]
    emission_controls: Vec4,
}

/// `emission_controls.w` of the one program without face culling.
const TWO_SIDED: f32 = 2.;

impl From<&PackedAo> for PackedProgram {
    fn from(material: &PackedAo) -> Self {
        Self {
            emissive: material.emission_controls.w != 0.,
            two_sided: material.emission_controls.w == TWO_SIDED,
        }
    }
}

impl Material for PackedAo {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        // The sorted phase follows the packed sky. Specialization replaces
        // the phase's usual blend and depth policy.
        AlphaMode::Blend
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
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        specialize_writer(descriptor);
        if key.bind_group_data.two_sided {
            descriptor.primitive.cull_mode = None;
        }
        if key.bind_group_data.emissive && let Some(fragment) = &mut descriptor.fragment {
            fragment.shader_defs.push("GRID_PACKED_EMISSIVE_WRITER".into());
        }
        Ok(())
    }
}

fn specialize_writer(descriptor: &mut RenderPipelineDescriptor) {
    if let Some(fragment) = &mut descriptor.fragment
        && let [Some(target)] = fragment.targets.as_mut_slice()
        && target.format == FORMAT
    {
        target.blend = None;
        target.write_mask = ColorWrites::ALL;
    }
    // D3DCULL_CW discards clockwise triangles in framebuffer space.
    descriptor.primitive.front_face = FrontFace::Ccw;
    descriptor.primitive.cull_mode = Some(Face::Back);
    if let Some(depth) = &mut descriptor.depth_stencil {
        // The camera projection reverses depth; native LEQUAL becomes GEQUAL.
        depth.depth_compare = Some(CompareFunction::GreaterEqual);
        depth.depth_write_enabled = Some(true);
    }
}

pub(super) fn install(
    app: &mut App,
    path: &Path,
    size: f32,
    far: f32,
    control: SelectionControl,
    ordinary: bool,
) {
    if matches!(control, SelectionControl::Combined) {
        let index = game_fs::read(path)
            .map_err(|error| error.to_string())
            .and_then(|bytes| track_visibility::read(&bytes).map_err(|error| error.to_string()))
            .inspect_err(|error| {
                eprintln!(
                    "vehicle_packed_geometry ordinary unavailable: {}: {error}",
                    path.display()
                );
            })
            .ok();
        app.insert_resource(RouteVisibility { index, size, far });
    }

    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wgsl(
                include_str!("geometry.wgsl"),
                "grid_packed_vehicle_geometry.wgsl",
            ),
        )
        .expect("UUID shader asset");
    app.insert_resource(Admission { control, require_ordinary_inputs: ordinary })
        .add_plugins(MaterialPlugin::<PackedAo>::default())
        .add_systems(PostStartup, attach.before(crate::mapped_ornament::attach))
        .add_systems(
            PostUpdate,
            select
                .after(super::follow)
                .after(VisibilitySystems::VisibilityPropagate)
                .before(VisibilitySystems::CheckVisibility),
        );
}

#[derive(Component)]
struct DrawCandidate {
    source: Entity,
    world_centre: Vec3,
    radius: f32,
    layer: usize,
    placement: Option<ReflectionPlacement>,
}

fn packed_image(source: &Image, near: bool) -> Option<Image> {
    packed_image_with_anisotropy(source, near, 1)
}

fn packed_image_with_anisotropy(source: &Image, near: bool, anisotropy: u16) -> Option<Image> {
    let descriptor = &source.texture_descriptor;
    let format = descriptor.format.remove_srgb_suffix();
    if source.data.is_none()
        || descriptor.dimension != TextureDimension::D2
        || descriptor.size.depth_or_array_layers != 1
        || !matches!(
            format,
            TextureFormat::Bc1RgbaUnorm
                | TextureFormat::Bc2RgbaUnorm
                | TextureFormat::Bc3RgbaUnorm
                | TextureFormat::Rgba8Unorm
                | TextureFormat::Bgra8Unorm
        )
    {
        return None;
    }
    let mut image = source.clone();
    // Sample authored code values BEFORE filtering, with no sRGB decode.
    image.texture_descriptor.format = format;
    image.texture_descriptor.view_formats = &[];
    image.texture_view_descriptor = None;
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        address_mode_w: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: if near {
            ImageFilterMode::Nearest
        } else {
            ImageFilterMode::Linear
        },
        anisotropy_clamp: anisotropy,
        ..default()
    });
    Some(image)
}

type SourceParts<'w, 's> = Query<
    'w, 's,
    (
        Entity,
        &'static SourcePart,
        &'static Mesh3d,
        &'static MeshMaterial3d<StandardMaterial>,
        &'static Transform,
        &'static Aabb,
        Option<&'static OrnamentLevel>,
        Option<&'static Name>,
    ),
    (
        Without<ChildOf>,
        Without<crate::dynamic_props::IntactProp>,
        Without<crate::water_probe::SceneryOrnament>,
    ),
>;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn attach(
    mut commands: Commands,
    sources: Option<Res<Sources>>,
    start: Option<Res<crate::StartLights>>,
    lods: Option<Res<Lods>>,
    visibility: Option<Res<RouteVisibility>>,
    admission: Res<Admission>,
    meshes: Res<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    standard: Res<Assets<StandardMaterial>>,
    mut materials: ResMut<Assets<PackedAo>>,
    parts: SourceParts,
) {
    let Some(sources) = sources else {
        eprintln!("vehicle_packed_geometry unavailable: no fixed daytime AO inputs");
        return;
    };
    let namespace_matches = visibility.as_ref().is_some_and(|visibility| {
        visibility.index.as_ref().zip(lods.as_ref()).is_some_and(|(index, lods)| {
            index.ornament_count() == lods.authored_count as usize
        })
    });
    if visibility.as_ref().is_some_and(|visibility| visibility.index.is_some()) && !namespace_matches {
        eprintln!(
            "vehicle_packed_geometry ordinary unavailable: route slot-2 count differs from the loaded ornament ID namespace"
        );
    }
    if admission.require_ordinary_inputs && !namespace_matches {
        return;
    }
    let mut textures = HashMap::<(AssetId<Image>, bool, u16), Handle<Image>>::new();
    let mut handles = HashMap::new();
    let mut count = 0;
    let mut plain_count = 0;
    let mut ambient_count = 0;
    let mut emissive_count = 0;
    let mapped_only = crate::dev::var("GRID_VEHICLE_PACKED_AO_FAMILY").as_deref() == Ok("mapped");
    let ambient_enabled = !mapped_only
        && crate::dev::var("GRID_VEHICLE_PACKED_AMBIENT").as_deref() != Ok("off");
    let attribution = crate::dev::var("GRID_VEHICLE_PACKED_WRITER_ID");
    let identify = matches!(attribution.as_deref(), Ok("plain" | "mark"));
    let mark = attribution.as_deref() == Ok("mark");
    let mut next_writer = 1;
    for (entity, source, mesh, material, transform, bounds, level, name) in &parts {
        let placement = lods.as_deref().zip(level)
            .and_then(|(lods, level)| lods.reflection_placement(level));
        if visibility.is_some() && placement.is_none() {
            continue;
        }
        let emissive = sources.emissive_by_material.get(&source.0);
        let (kind, ao, ambient) = if let Some((kind, ao)) = sources.ao_by_material.get(&source.0) {
            (*kind, Some(ao), None)
        } else if ambient_enabled && let Some(addend) = sources.ambient_by_material.get(&source.0) {
            (GeometryKind::Ambient, None, Some(*addend))
        } else if let Some(emissive) = emissive {
            (GeometryKind::Emissive, emissive.ao.as_ref(), None)
        } else {
            continue;
        };
        if mapped_only && kind != GeometryKind::Mapped {
            continue;
        }
        let Some(base) = standard.get(&material.0) else {
            continue;
        };
        let Some(diffuse) = &base.base_color_texture else {
            continue;
        };
        let Some(mesh_data) = meshes.get(&mesh.0) else {
            continue;
        };
        // Plain AO only gets UV1 from the asset. The mapped path can
        // synthesize UV1 from UV0; retain its existing diagnostic exclusion.
        let uv0 = mesh_data.attribute(Mesh::ATTRIBUTE_UV_0);
        let uv1 = mesh_data.attribute(Mesh::ATTRIBUTE_UV_1);
        if uv0.is_none() || transform.scale.min_element() <= 0.
            || (emissive.is_some() && mesh_data.attribute(Mesh::ATTRIBUTE_NORMAL).is_none())
            || (ao.is_some() && (uv1.is_none()
                || mesh_data.attribute(Mesh::ATTRIBUTE_NORMAL).is_none()
                || (kind == GeometryKind::Mapped && uv0 == uv1)))
        {
            continue;
        }
        let writer = if identify {
            if placement.is_none_or(|part| part.distant.is_none() && visibility.is_none()) {
                continue;
            }
            let writer = u16::try_from(next_writer).expect("packed writer ID exceeds its diagnostic codebook");
            next_writer += 1;
            writer
        } else {
            0
        };
        let [lo, hi] = writer.to_le_bytes();
        let ao = ao.unwrap_or(diffuse);
        let emission = emissive.and_then(|emissive| emissive.image.as_ref()).unwrap_or(diffuse);
        let emission_controls = emissive.map_or(Vec4::ZERO, |emissive| {
            Vec4::new(emissive.gain, f32::from(emissive.ao.is_some()),
                      f32::from(emissive.fixed_fill),
                      if emissive.two_sided { TWO_SIDED } else { 1. })
        });
        let emission_key = emission_controls.to_array().map(f32::to_bits);
        let ambient_key = ambient.map(|addend| addend.to_array().map(f32::to_bits));
        let before = count;
        for (layer, near) in [(FAR_LAYER, false), (NEAR_LAYER, true)] {
            let [diffuse_anisotropy, ao_anisotropy, emission_anisotropy] = match (near, emissive) {
                (false, Some(emissive)) if emissive.fixed_fill => [2, 1, 2],
                (false, Some(emissive)) => [4, if emissive.ao.is_some() { 2 } else { 1 }, 2],
                _ => [1; 3],
            };
            let handle = handles
                .entry((diffuse.id(), ao.id(), near, writer, ambient_key, emission.id(), emission_key))
                .or_insert_with(|| {
                    let mut bind = |source: &Handle<Image>, anisotropy| {
                        let key = (source.id(), near, anisotropy);
                        if let Some(handle) = textures.get(&key) {
                            return Some(handle.clone());
                        }
                        let image = packed_image_with_anisotropy(images.get(source)?, near, anisotropy)?;
                        let handle = images.add(image);
                        textures.insert(key, handle.clone());
                        Some(handle)
                    };
                    let handle = materials.add(PackedAo {
                        diffuse: bind(diffuse, diffuse_anisotropy)?,
                        ao: bind(ao, ao_anisotropy)?,
                        emission: bind(emission, emission_anisotropy)?,
                        emission_controls,
                        light: sources.light,
                        writer_marker: if mark {
                            Vec4::new(f32::from(lo), f32::from(hi), if near { 234. } else { 17. }, 255.) / 255.
                        } else {
                            Vec4::ZERO
                        },
                        ambient_addend: ambient.map_or(Vec4::ZERO, |addend| addend.extend(1.)),
                    });
                    if emissive.is_some() && let Some(lights) = &start
                        && material.0 == lights.material
                    {
                        lights.bind_writer(&mut commands, &mut images, &mut materials, &handle, |writer| {
                            (&mut writer.emission, None)
                        });
                    }
                    Some(handle)
                });
            let Some(handle) = handle else { continue };
            // Do not parent to the ordinary entity: a Children component
            // would exclude it from the ordinary static batching path.
            commands.spawn((
                Mesh3d(mesh.0.clone()),
                MeshMaterial3d(handle.clone()),
                *transform,
                *bounds,
                NotShadowCaster,
                RenderLayers::none(),
                DrawCandidate {
                    source: entity,
                    world_centre: transform.transform_point(bounds.center.into()),
                    radius: (transform.scale * Vec3::from(bounds.half_extents)).length(),
                    layer,
                    placement,
                },
            ));
            count += 1;
            plain_count += usize::from(kind == GeometryKind::Plain);
            ambient_count += usize::from(kind == GeometryKind::Ambient);
            emissive_count += usize::from(kind == GeometryKind::Emissive);
        }
        if identify && count != before && let Some(level) = level {
            println!("vehicle_packed_writer\t{writer}\t{}\t{}\t{}\t{}\t{kind:?}",
                level.instance, level.level, source.0,
                name.map_or("", Name::as_str));
        }
    }
    println!(
        "vehicle_packed_geometry family=ao candidate_draws={count} plain_draws={plain_count} ambient_draws={ambient_count} emissive_draws={emissive_count}"
    );
    if admission.require_ordinary_inputs && count > 0 {
        commands.insert_resource(OrdinaryReady);
    }
}

type Draws<'w, 's> = Query<'w, 's, (&'static DrawCandidate, &'static mut RenderLayers)>;
type Views<'w, 's> =
    Query<'w, 's, (&'static PackedFace, &'static Camera, &'static Transform, &'static Projection)>;

#[derive(Default, Debug, PartialEq, Eq)]
struct FaceCounts {
    ordinary: [usize; FACE_SLOTS],
    groups: [usize; FACE_SLOTS],
}

fn select_combined(
    visibility: &RouteVisibility,
    lods: Option<&Lods>,
    cameras: Option<&crate::camera::Cameras>,
    views: &Views,
    candidates: &mut Draws,
    last_counts: &mut Option<FaceCounts>,
) {
    let index = visibility.index.as_ref().filter(|index| {
        lods.is_some_and(|lods| index.ornament_count() == lods.authored_count as usize)
    });
    let mut ordinary_faces = vec![0u16; index.map_or(0, track_visibility::Visibility::ornament_count)];
    let mut faces = [None; FACE_SLOTS];
    // The fixed reference and orbit views, which have no Cameras resource,
    // are exterior as well. The three source interior/front views keep the route value.
    let size = if cameras.is_none_or(|cameras| {
        !matches!(cameras.ident(), "head-cam" | "dashboard" | "bonnet")
    }) {
        visibility.size.min(0.1)
    } else {
        visibility.size
    };
    for (face, camera, transform, projection) in views {
        if !camera.is_active || !geometry_face(face.near, face.index) {
            continue;
        }
        let Projection::Custom(custom) = projection else {
            continue;
        };
        let Some(projector) = custom.get::<Projector>() else {
            continue;
        };
        let slot = face_slot(face.near, face.index);
        let far = if face.near { NEAR_CULL } else { visibility.far };
        let cull = FaceCull::new(
            transform.translation,
            projector.projection_basis(),
            FAR_NEAR,
            far,
        );
        faces[slot] = Some(cull);
        if let Some(index) = index {
            // Cube faces have a 90° FOV, so tan(FOV/2) is one.
            index.visit_ornaments(
                cull.eye.to_array(),
                true,
                |bounds, item| cull.accepts(bounds, if item { 3. * size } else { 0. }),
                |id| ordinary_faces[id as usize] |= 1 << slot,
            );
        }
    }
    let mut counts = FaceCounts::default();
    for (draw, mut layers) in candidates {
        let mut admitted = RenderLayers::none();
        if let Some(part) = draw.placement {
            let near = draw.layer == NEAR_LAYER;
            let offset = face_slot(near, 0);
            for (face, cull) in faces[offset..offset + 6].iter().enumerate() {
                let Some(cull) = *cull else { continue };
                let slot = offset + face;
                let visible = if let Some(far) = part.distant {
                    // This traversal uses the transformed prototype box, ignores
                    // the PVS and size gate, and can extend its own far plane.
                    cull.extended_to(far).intersects(part.min, part.max)
                } else {
                    ordinary_faces
                        .get(part.id as usize)
                        .is_some_and(|bits| bits & (1 << slot) != 0)
                };
                if visible && in_placement_range(part, cull.eye) {
                    admitted = admitted.with(face_layer(near, face));
                    if part.distant.is_some() {
                        counts.groups[slot] += 1;
                    } else {
                        counts.ordinary[slot] += 1;
                    }
                }
            }
        }
        layers.set_if_neq(admitted);
    }
    if faces.iter().any(Option::is_some) && last_counts.as_ref() != Some(&counts) {
        println!(
            "vehicle_packed_geometry selection=Combined ordinary={:?} groups={:?}",
            counts.ordinary, counts.groups
        );
        *last_counts = Some(counts);
    }
}

fn in_placement_range(part: ReflectionPlacement, eye: Vec3) -> bool {
    // The sign of the native LOD metric is independent of the positive FOV warp.
    part.range > 0. && ornament_lod::metric(part.min, part.max, eye, 1., part.range) > 0.
}

#[allow(clippy::too_many_arguments)]
fn select(
    selection: Res<Selection>,
    visibility: Option<Res<RouteVisibility>>,
    lods: Option<Res<Lods>>,
    cameras: Option<Res<crate::camera::Cameras>>,
    views: Views,
    sources: Query<&InheritedVisibility>,
    mut candidates: Draws,
    admission: Res<Admission>,
    mut counts: Local<SelectionCounts>,
) {
    if let Some(visibility) = visibility {
        select_combined(
            &visibility,
            lods.as_deref(),
            cameras.as_deref(),
            &views,
            &mut candidates,
            &mut counts.combined,
        );
        return;
    }
    let mut bounds_counts = [0; 2];
    let mut visible_counts = [0; 2];
    let mut group_counts = [0; 2];
    for (draw, mut layers) in &mut candidates {
        let near = usize::from(draw.layer == NEAR_LAYER);
        let in_bounds = selection.centre.is_some_and(|centre| {
            let distance = centre.distance(draw.world_centre);
            let cull = if draw.layer == NEAR_LAYER {
                NEAR_CULL
            } else {
                selection.far
            };
            distance - draw.radius <= cull && draw.radius >= selection.min_size * distance
        });
        bounds_counts[near] += usize::from(in_bounds);
        let source_visible = sources.get(draw.source).is_ok_and(|visible| visible.get());
        visible_counts[near] += usize::from(in_bounds && source_visible);
        let in_group_range = selection.centre.zip(draw.placement)
            .is_some_and(|(centre, part)| part.distant.is_some() && in_placement_range(part, centre));
        group_counts[near] += usize::from(in_group_range);
        let admitted = match admission.control {
            SelectionControl::Off | SelectionControl::Combined => false,
            SelectionControl::Prepared => selection.centre.is_some(),
            SelectionControl::Provisional => in_bounds && source_visible,
            SelectionControl::OrnamentGroups => in_group_range,
        };
        layers.set_if_neq(if admitted {
            RenderLayers::layer(draw.layer)
        } else {
            RenderLayers::none()
        });
    }
    let current = (bounds_counts, visible_counts, group_counts);
    if selection.centre.is_some() && counts.legacy != Some(current) {
        counts.legacy = Some(current);
        println!("vehicle_packed_geometry selection={:?} bounds={bounds_counts:?} visible={visible_counts:?} groups={group_counts:?}", admission.control);
    }
}

#[derive(Default)]
struct SelectionCounts {
    legacy: Option<([usize; 2], [usize; 2], [usize; 2])>,
    combined: Option<FaceCounts>,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum SelectionControl {
    Off,
    Prepared,
    Provisional,
    OrnamentGroups,
    Combined,
}

impl SelectionControl {
    pub(super) fn diagnostic() -> Option<Self> {
        Some(match crate::dev::var("GRID_VEHICLE_PACKED_GEOMETRY_CONTROL").as_deref() {
            Ok("off") => Self::Off,
            Ok("prepared") => Self::Prepared,
            Ok("provisional") => Self::Provisional,
            Ok("groups") => Self::OrnamentGroups,
            Ok("combined") => Self::Combined,
            _ => return None,
        })
    }
}
