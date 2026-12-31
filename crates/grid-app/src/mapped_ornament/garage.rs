//! The garages' own surfaces: `fe_garage*.fx` (rooms, clutter and floor) and the
//! `object_projected.fx` props that stand in them (backlog row 165).
//!
//! The room is not lit by a sun or an ambient term. `TOcclusionMap` holds its
//! baked light, which the program doubles and, where the shadow mask is dark,
//! exchanges for `interior_ambient_shadow`. All terms are display values, so
//! the generic lit material made every garage pale and flat.
use std::{collections::{BTreeMap, BTreeSet}, path::Path};

use bevy::{
    asset::{RenderAssetUsages, uuid_handle},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, Extent3d, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
            TextureDimension, TextureFormat,
        },
        renderer::RenderDevice,
    },
    shader::{ShaderDefVal, ShaderRef},
};
use grid_formats::{material, mesh, pssg, texture, track_environment::Lighting};
use grid_tools::{environment::Environment, route::Route};

use super::{ShadowBase, Terms};
use crate::track_surface::{self, NormalBasis, SOURCE_BINORMAL, SOURCE_TANGENT, SourcePart};

const SHADER: Handle<Shader> = uuid_handle!("7f0f6c55-8d0e-4b6e-9a55-3c1f5d0b1e65");
const CONTAINER: &[u8] = b"objectstextures.pssg";
/// `alphaTestRef` of the main pass, compared with GREATER.
const ALPHA_REF: f32 = 0.25;
pub(crate) type GarageMaterial = ExtendedMaterial<StandardMaterial, GarageSurface>;

/// The maps one garage shader instance names.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Source {
    /// `fe_garage*.fx`; otherwise `object_projected.fx`.
    baked: bool,
    /// `fe_garage_floor.fx`: takes the parked car's contact shadow.
    floor: bool,
    environment: [f32; 3],
    normal: Option<String>,
    specular: Option<String>,
    light: Option<String>,
}

impl Source {
    fn complete(&self) -> bool {
        !self.baked || (self.specular.is_some() && self.light.is_some())
    }

    /// The baked light lies on the second UV set; the normal map uses the
    /// saved tangent and binormal.
    pub(crate) fn prepare_mesh(&self, source: &mesh::Mesh<'_>, mesh: &mut Mesh) {
        if !self.baked {
            return;
        }
        // A few draws save one UV set, which then serves both maps.
        let uv = source.additional_texcoords.first().unwrap_or(&source.texcoords);
        let Some(basis) = NormalBasis::from_draw(
            source, 0..source.positions.len(), &Mat4::IDENTITY.to_cols_array(),
        ) else {
            return;
        };
        basis.insert(mesh);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, uv.clone());
        // The shared basis vertex stage passes a colour through.
        if mesh.attribute(Mesh::ATTRIBUTE_COLOR).is_none() {
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.; 4]; source.positions.len()]);
        }
    }
}

/// The garage materials of one object package. Empty for every package
/// without a `fe_garage` surface, so race tracks keep their own materials.
pub(crate) fn read(tree: &pssg::Tree<'_>) -> grid_formats::Result<BTreeMap<String, Source>> {
    let mut sources: BTreeMap<&[u8], Source> = BTreeMap::new();
    for record in material::read_constants(tree)? {
        let baked = record.group.starts_with(b"fe_garage");
        if !baked && record.group != b"object_projected.fx" {
            continue;
        }
        let environment = match record.values.get(b"EnvironmentColour".as_slice()).map(Vec::as_slice) {
            Some([r, g, b, ..]) if [r, g, b].iter().all(|v| v.is_finite()) => [*r, *g, *b],
            _ => [0.; 3],
        };
        sources.insert(record.shader, Source { baked, floor: record.group.starts_with(b"fe_garage_floor"), environment, ..default() });
    }
    if !sources.values().any(|source| source.baked) {
        return Ok(BTreeMap::new());
    }
    for binding in material::read_texture_bindings(tree)? {
        let Some(source) = sources.get_mut(binding.shader).filter(|source| source.baked) else {
            continue;
        };
        if binding.container.unwrap_or(CONTAINER) != CONTAINER {
            continue;
        }
        let slot = match binding.sampler {
            b"TNormalMap" => &mut source.normal,
            b"TSpecularMap" => &mut source.specular,
            b"TOcclusionMap" => &mut source.light,
            _ => continue,
        };
        *slot = Some(String::from_utf8_lossy(binding.texture).into_owned());
    }
    Ok(sources
        .into_iter()
        .filter(|(_, source)| source.complete())
        .map(|(shader, source)| (format!("objects/{}", String::from_utf8_lossy(shader)), source))
        .collect())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub(crate) struct Inputs {
    /// xyz: direction to the light (c22); w: shadow strength (c50.w).
    sun: Vec4,
    /// c50.xyz, c51 and c52: only `object_projected` uses them.
    sun_colour: Vec4,
    back: Vec4,
    /// w: `ambientOcclusionScales.w`.
    ambient: Vec4,
    /// c48; w: `ambientOcclusionScales.z`, the strength of the baked light.
    specular: Vec4,
    /// c19, the highlight of the light mirrored below the floor.
    back_specular: Vec4,
    /// c17.
    ambient_shadow: Vec4,
    /// xyz: c18; w: 1 with a cube.
    environment: Vec4,
    /// xyz: c24; w: c25.w, the cap.
    fog: Vec4,
    /// x: c25.z, 1 / distance; y: 1 for the baked family; z and w: layer and
    /// strength of the contact shadow.
    controls: Vec4,
    /// The parked car's contact volume (`ground_ao`).
    contact: [Vec4; 3],
}

impl Inputs {
    fn new(lighting: &Lighting, terms: &Terms) -> Self {
        let rgb = |name| Vec3::from_array(lighting.rgb(name).unwrap_or([0.; 3]));
        Self {
            sun: terms.direction.truncate().extend(terms.sun.w),
            sun_colour: terms.sun,
            back: terms.back,
            ambient: terms.ambient.truncate().extend(terms.controls.z),
            specular: terms.specular.truncate().extend(terms.controls.y),
            back_specular: rgb("fe_backlight_specularcolour").extend(0.),
            ambient_shadow: rgb("interior_ambient_shadow").extend(0.),
            environment: Vec4::ZERO,
            fog: terms.fog,
            controls: Vec4::new(terms.controls.x, 0., 0., 0.),
            contact: [Vec4::ZERO; 3],
        }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct GarageSurface {
    #[uniform(100, visibility(fragment))]
    inputs: Inputs,
    #[texture(101, visibility(fragment))]
    #[sampler(102, visibility(fragment))]
    normal: Option<Handle<Image>>,
    #[texture(103, visibility(fragment))]
    specular: Option<Handle<Image>>,
    #[texture(104, visibility(fragment))]
    light: Option<Handle<Image>>,
    #[texture(105, dimension = "cube", visibility(fragment))]
    #[sampler(106, visibility(fragment))]
    cube: Option<Handle<Image>>,
    #[texture(107, dimension = "2d_array", visibility(fragment))]
    contact: Option<Handle<Image>>,
}

impl MaterialExtension for GarageSurface {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let Some(fragment) = descriptor.fragment.as_mut().filter(|fragment| fragment.shader == SHADER) else {
            return Ok(());
        };
        crate::track_grade::clear_main_colour_alpha(key.mesh_key, fragment);
        let prepass = descriptor.vertex.shader_defs.iter()
            .any(|def| matches!(def, ShaderDefVal::Bool(name, true) if name == "PREPASS_PIPELINE"));
        if !prepass
            && layout.0.contains(SOURCE_TANGENT.id)
            && layout.0.contains(SOURCE_BINORMAL.id)
            && track_surface::specialize_basis(&mut descriptor.vertex, layout)?
        {
            fragment.shader_defs.push("GRID_GARAGE_BASIS".into());
        }
        Ok(())
    }
}

#[derive(Resource)]
pub(crate) struct Bindings(BTreeMap<String, GarageSurface>);

/// Reads the garage's texture package and lighting, then [`install`]s.
pub(crate) fn load(
    app: &mut App,
    root: &Path,
    route: &Route,
    sources: &BTreeMap<String, Source>,
) -> Result<(), Box<dyn std::error::Error>> {
    let environment = Environment::for_route(root, route)?;
    let bytes = grid_formats::game_fs::read(root.join(route.track_file("patchup_ot.pssg")))?;
    let cube = app.world()
        .get_resource::<crate::car_reflections::SceneryEnvironment>()
        .map(|environment| environment.0.clone());
    install(app, &pssg::read_tree(&bytes)?, sources, &environment.lighting, cube)
}

/// `textures` is the garage's `patchup_ot.pssg`; `cube` the static scene map
/// the original binds as `TEnvironmentMap`.
fn install(
    app: &mut App,
    textures: &pssg::Tree<'_>,
    sources: &BTreeMap<String, Source>,
    lighting: &Lighting,
    cube: Option<Handle<Image>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let Some(terms) = Terms::from_lighting(lighting) else {
        println!("garage_surface skipped=lighting");
        return Ok(());
    };
    let inputs = Inputs::new(lighting, &terms);
    let expected: BTreeSet<_> = sources.values()
        .flat_map(|source| [&source.normal, &source.specular, &source.light])
        .filter_map(Option::as_deref)
        .collect();
    let mut loaded = BTreeMap::new();
    {
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        for tex in texture::read_textures(textures)? {
            let id = String::from_utf8_lossy(tex.id);
            if expected.contains(id.as_ref()) {
                let image = crate::texture_upload::image_linear(
                    &tex.validated_dds().0,
                    crate::osd_scene::sampler(texture::wrap(textures, tex.id)?),
                    RenderAssetUsages::default(),
                )?;
                loaded.insert(id.into_owned(), images.add(image));
            }
        }
    }
    // One material of garage 2 names no normal map: a flat one, no relief.
    let flat = app.world_mut().resource_mut::<Assets<Image>>().add(Image::new_fill(
        Extent3d::default(), TextureDimension::D2, &[128; 4], TextureFormat::Rgba8Unorm, RenderAssetUsages::default(),
    ));
    let parked = app.world().get_resource::<crate::ground_ao::GroundAo>().and_then(crate::ground_ao::GroundAo::parked);
    let find = |id: &Option<String>| loaded.get(id.as_deref()?).cloned();
    let bindings: BTreeMap<_, _> = sources.iter().filter_map(|(name, source)| {
        let [mut normal, specular, light] = [&source.normal, &source.specular, &source.light].map(find);
        if source.baked && source.normal.is_none() {
            normal = Some(flat.clone());
        }
        if source.baked && (normal.is_none() || specular.is_none() || light.is_none()) {
            return None;
        }
        let cube = cube.clone().filter(|_| source.environment != [0.; 3]);
        let mut inputs = inputs;
        inputs.environment = Vec3::from_array(source.environment).extend(f32::from(cube.is_some()));
        inputs.controls.y = f32::from(source.baked);
        let contact = parked.clone().filter(|_| source.floor).map(|(atlas, volume, [layer, strength])| {
            inputs.contact = volume;
            inputs.controls = inputs.controls.xy().extend(layer).extend(strength);
            atlas
        });
        Some((name.clone(), GarageSurface { inputs, normal, specular, light, cube, contact }))
    }).collect();
    println!("garage_surface materials={} of={} textures={} inputs={inputs:?}", bindings.len(), sources.len(), loaded.len());
    if bindings.is_empty() {
        return Ok(());
    }
    track_surface::register_basis(app)?;
    app.world_mut().resource_mut::<Assets<Shader>>()
        .insert(SHADER.id(), Shader::from_wgsl(include_str!("garage.wgsl"), "grid_garage.wgsl"))?;
    app.insert_resource(Bindings(bindings))
        .add_plugins(MaterialPlugin::<GarageMaterial>::default())
        .add_systems(PostStartup, attach);
    Ok(())
}

/// Another car stands on the first slot: its contact shadow on the floor.
pub(crate) fn set_contact(world: &mut World, (atlas, volume, [layer, strength]): (Handle<Image>, [Vec4; 3], [f32; 2])) {
    let Some(mut materials) = world.get_resource_mut::<Assets<GarageMaterial>>() else { return };
    let floors: Vec<_> = materials.iter().filter(|(_, material)| material.extension.contact.is_some()).map(|(id, _)| id).collect();
    for id in floors {
        let Some(mut material) = materials.get_mut(id) else { continue };
        let surface = &mut material.extension;
        surface.contact = Some(atlas.clone());
        surface.inputs.contact = volume;
        surface.inputs.controls = surface.inputs.controls.xy().extend(layer).extend(strength);
    }
}

pub(crate) fn attach(
    mut commands: Commands,
    bindings: Res<Bindings>,
    device: Res<RenderDevice>,
    meshes: Res<Assets<Mesh>>,
    standard: Res<Assets<StandardMaterial>>,
    mut garage: ResMut<Assets<GarageMaterial>>,
    parts: Query<(Entity, &SourcePart, &Mesh3d, &MeshMaterial3d<StandardMaterial>)>,
) {
    if !track_surface::normal_layout_supported(&device) {
        println!("garage_surface skipped=device");
        return;
    }
    let mut handles = BTreeMap::new();
    let (mut count, mut without_basis) = (0, 0);
    for (entity, source, mesh, material) in &parts {
        let Some(surface) = bindings.0.get(&source.0) else {
            continue;
        };
        if surface.light.is_some()
            && !meshes.get(&mesh.0).is_some_and(|mesh| mesh.attribute(SOURCE_TANGENT).is_some())
        {
            println!("garage_surface without_basis material={}", source.0);
            without_basis += 1;
            continue;
        }
        let Some(base) = standard.get(&material.0).filter(|base| !base.unlit) else {
            continue;
        };
        let handle = handles.entry((material.0.id(), source.0.as_str())).or_insert_with(|| {
            let mut base = base.clone();
            if surface.light.is_some() && matches!(base.alpha_mode, AlphaMode::Mask(_)) {
                base.alpha_mode = AlphaMode::Mask(ALPHA_REF.next_up());
            }
            garage.add(GarageMaterial { base, extension: surface.clone() })
        });
        commands.entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert((MeshMaterial3d(handle.clone()), ShadowBase(material.0.clone())));
        count += 1;
    }
    println!("garage_surface attached={count} materials={} without_basis={without_basis}", handles.len());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> std::path::PathBuf {
        std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap())
    }

    fn sources(track: &str) -> BTreeMap<String, Source> {
        let bytes = grid_formats::game_fs::read(root().join("tracks").join(track).join("objects.pssg")).unwrap();
        read(&pssg::read_tree(&bytes).unwrap()).unwrap()
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_garage_resolves_its_baked_surfaces_and_races_have_none() {
        for (garage, baked) in [("garage_01", 115), ("garage_02", 135), ("garage_03", 149)] {
            let found = sources(&format!("frontend/{garage}"));
            assert_eq!(found.values().filter(|s| s.baked).count(), baked, "{garage}");
            assert_eq!(found.values().filter(|s| !s.baked).count(), 6, "{garage}");
        }
        // This track uses object_projected.fx, but is no garage.
        assert!(sources("usa/san_fran").is_empty());
    }
}
