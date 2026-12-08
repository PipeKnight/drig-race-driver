//! Authored road-decal lighting with the renderer's transparent blend.
use crate::{
    effective_lighting, sky, texture_upload,
    timeline_lighting::{
        self,
        shared_uniform::{self, Shared, SharedSlot},
    },
    track_surface,
};
use bevy::{
    asset::{RenderAssetUsages, uuid_handle},
    image::{ImageSampler, ImageSamplerDescriptor},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
        },
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};
use grid_formats::{material, mesh, pssg, texture, track_lighting};
use grid_tools::{environment::Environment, route::Route, time_of_day::Mode};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    ops::Range,
    path::Path,
};

pub(crate) const SHADER: Handle<Shader> = uuid_handle!("61b8f705-df43-4d48-95bd-b1ea53b63533");
/// The light every decal shares; the race clock rewrites this one buffer (F1183).
const LIGHT: Handle<ShaderBuffer> = uuid_handle!("d24f6b8e-93a1-4c07-b5e2-6f81c3a9d470");
pub(crate) type DecalMaterial = ExtendedMaterial<StandardMaterial, Shared<DecalLight>>;

#[derive(Clone, Copy, Debug, ShaderType)]
struct Light {
    sun: Vec4,
    back: Vec4,
    ambient: Vec4,
    direction: Vec4,
    fog_scale: Vec4,
    specular: Vec4,
    specular_direction: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct DecalLight {
    #[uniform(100)]
    light: Light,
    /// Per-material Fresnel terms; the light at 100 is shared.
    #[uniform(107)]
    fresnel: Vec4,
    #[texture(101, visibility(fragment))]
    #[sampler(102, visibility(fragment))]
    diffuse: Handle<Image>,
    #[texture(103, visibility(fragment))]
    #[sampler(104, visibility(fragment))]
    normal: Handle<Image>,
    #[texture(105, visibility(fragment))]
    #[sampler(106, visibility(fragment))]
    specular: Handle<Image>,
}

impl SharedSlot for DecalLight {
    const SLOT: u32 = 100;
}

impl MaterialExtension for DecalLight {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let Some(fragment) = descriptor
            .fragment
            .as_mut()
            .filter(|fragment| fragment.shader == SHADER)
        else {
            return Ok(());
        };
        crate::track_grade::clear_main_colour_alpha(key.mesh_key, fragment);
        if track_surface::specialize_basis(&mut descriptor.vertex, layout)? {
            fragment.shader_defs.push("GRID_DECAL_SOURCE_BASIS".into());
        }
        Ok(())
    }
}

type TextureKey = (String, String);

struct Definition {
    maps: [TextureKey; 3],
    fresnel: Vec4,
}

#[derive(Resource)]
struct Prepared {
    common: Light,
    default_fog: track_lighting::Fog,
    shadow_strength: f32,
    materials: BTreeMap<String, Definition>,
    diffuse: BTreeMap<TextureKey, Handle<Image>>,
    auxiliary: BTreeMap<TextureKey, Handle<Image>>,
}

/// Keep the original green lane and both authored tangent vectors. The
/// standard vertex colour still carries the coverage used by the base path.
/// The normal comes from the mesh loader, including its geometric fallback.
pub(crate) fn add_basis(
    mesh: &mut Mesh,
    source: &mesh::Mesh<'_>,
    range: Range<usize>,
    transform: &[f32; 16],
) {
    let Some(basis) = track_surface::NormalBasis::from_draw(source, range.clone(), transform)
    else {
        return;
    };
    if let Some(colors) = source.colors_argb.get(range) {
        let green: Vec<_> = colors
            .iter()
            .map(|argb| [f32::from(argb[2]) / 255., 0.])
            .collect();
        basis.insert(mesh);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, green);
    }
}

type DecalInputs = (BTreeMap<String, Definition>, BTreeMap<TextureKey, Vec<u8>>);

fn prepare_inputs(
    root: &Path,
    route: &Route,
    land: bool,
) -> Result<DecalInputs, Box<dyn Error>> {
    let mut packages = Vec::new();
    for (scope, file) in [
        ("", route.track_file("tracksplit.pssg")),
        ("route/", route.file("routesplit.pssg")),
        ("land/", route.track_file("land.pssg")),
    ] {
        if scope == "land/" && !land {
            continue;
        }
        let path = root.join(&file);
        if grid_formats::game_fs::is_file(&path) {
            let name = path
                .file_name()
                .and_then(|v| v.to_str())
                .ok_or("invalid decal package name")?;
            packages.push((scope, name.to_owned(), crate::read(&path)?));
        }
    }

    let mut definitions = BTreeMap::new();
    let mut required = BTreeSet::new();
    for (scope, name, bytes) in &packages {
        let tree = pssg::read_tree(bytes)?;
        let bindings = material::read_texture_bindings(&tree)?;
        for instance in material::read_constants(&tree)? {
            if instance.group != b"decal.fx" {
                continue;
            }
            let resolve = |sampler: &[u8]| -> Result<TextureKey, Box<dyn Error>> {
                let entry = bindings
                    .iter()
                    .find(|b| b.shader == instance.shader && b.sampler == sampler)
                    .ok_or("ordinary decal texture binding missing")?;
                let container = entry
                    .container
                    .map(std::str::from_utf8)
                    .transpose()?
                    .unwrap_or(name);
                Ok((
                    container.to_owned(),
                    std::str::from_utf8(entry.texture)?.to_owned(),
                ))
            };
            let keys = [
                resolve(b"TDiffuseAlphaMap")?,
                resolve(b"TNormalMap")?,
                resolve(b"TSpecularMap")?,
            ];
            let scalar = |key: &[u8]| match instance.values.get(key).map(Vec::as_slice) {
                Some([value]) => Ok(*value),
                _ => Err("ordinary decal Fresnel constant missing"),
            };
            let fresnel = Vec4::new(
                scalar(b"FresnelMin")?,
                scalar(b"FresnelMax")?,
                scalar(b"FresnelPower")?,
                0.,
            );
            required.extend(keys.iter().cloned());
            definitions.insert(
                format!("{scope}{}", std::str::from_utf8(instance.shader)?),
                Definition {
                    maps: keys,
                    fresnel,
                },
            );
        }
    }

    let mut textures = BTreeMap::new();
    for (_, name, bytes) in &packages {
        let tree = pssg::read_tree(bytes)?;
        for tex in texture::read_textures(&tree)? {
            let key = (name.clone(), std::str::from_utf8(tex.id)?.to_owned());
            if required.contains(&key) {
                textures.insert(key, tex.validated_dds().0);
            }
        }
    }
    for (name, definition) in &definitions {
        if let Some(missing) = definition
            .maps
            .iter()
            .find(|key| !textures.contains_key(*key))
        {
            return Err(format!("decal texture {missing:?} unavailable for {name}").into());
        }
    }
    Ok((definitions, textures))
}

pub(crate) fn install(
    app: &mut App,
    root: &Path,
    route: &Route,
    sampler: ImageSampler,
    land: bool,
) -> Result<(), Box<dyn Error>> {
    let (materials, decoded) = prepare_inputs(root, route, land)?;
    if materials.is_empty() {
        println!("source_decal_light prepared_materials=0");
        return Ok(());
    }
    let env = Environment::for_route(root, route)?;
    let terms = &env.lighting;
    let defaults = terms.scalar("shadow_strength").unwrap_or(1.);
    let time = sky::static_start();
    let default_fog = track_lighting::Fog {
        base_height: terms.scalar("fogBaseLevel").unwrap_or(0.),
        top_height: terms.scalar("fogTopLevel").unwrap_or(0.),
        distance: terms.scalar("fogDistance").unwrap_or(0.),
        density_cap: terms.scalar("fogDensityCap").unwrap_or(0.),
        colour: terms.rgb("fogColour").unwrap_or([0.; 3]),
        brightness: terms.scalar("fogColourBrightness").unwrap_or(1.),
    };
    let (rgb, direction, specular, specular_direction, fog) = if env.mode() == Mode::Timeline {
        let clock = app
            .world()
            .get_resource::<timeline_lighting::TimelineLighting>()
            .ok_or("source decal requires the authored route clock")?;
        let (rgb, lighting) = clock.sample(time)?;
        let direction = lighting
            .sun_direction
            .ok_or("source decal sun missing")?
            .direction_to_light();
        (
            rgb,
            direction,
            lighting.material_specular_colour,
            lighting
                .phong_direction
                .map_or(direction, |sun| sun.direction_to_light()),
            clock.fog(time).unwrap_or(default_fog),
        )
    } else {
        let packed = effective_lighting::PackedLighting::from_static(terms)?;
        let (_, rgb) = packed.resolve(Mode::None, None, 0.)?;
        let authored = effective_lighting::SpecularColour::from_static(terms)?;
        let angle = |height, azimuth| {
            Some(
                track_lighting::Sun {
                    height_degrees: terms.scalar(height)?,
                    rotation_degrees: terms.scalar(azimuth)?,
                }
                .direction_to_light(),
            )
        };
        let direction = angle("heightangle", "rotationangle").ok_or("source decal sun missing")?;
        let specular_direction = if authored.linked() {
            direction
        } else {
            angle("spec_heightangle", "spec_rotationangle").unwrap_or(direction)
        };
        (
            rgb,
            direction,
            authored.rgb(packed.families[0]),
            specular_direction,
            default_fog,
        )
    };
    let common = Light {
        sun: Vec3::from_array(rgb.sun).extend(defaults),
        back: Vec3::from_array(rgb.back).extend(0.),
        ambient: Vec3::from_array(rgb.ambient).extend(terms.scalar("sao_scale").unwrap_or(0.9)),
        direction: Vec3::from_array(direction).extend(fog.density_cap),
        fog_scale: (Vec3::from_array(fog.colour) * fog.brightness).extend(fog.distance),
        specular: Vec3::from_array(specular).extend(0.),
        specular_direction: Vec3::from_array(specular_direction).extend(0.),
    };
    // The source colour map uses 2x anisotropy and the auxiliary maps are trilinear.
    let filter = |anisotropy| {
        let mut descriptor = match &sampler {
            ImageSampler::Descriptor(value) => value.clone(),
            ImageSampler::Default => ImageSamplerDescriptor::linear(),
        };
        descriptor.anisotropy_clamp = anisotropy;
        ImageSampler::Descriptor(descriptor)
    };
    let diffuse_sampler = filter(2);
    let auxiliary_sampler = filter(1);
    let diffuse_keys: BTreeSet<_> = materials
        .values()
        .map(|definition| &definition.maps[0])
        .collect();
    let auxiliary_keys: BTreeSet<_> = materials
        .values()
        .flat_map(|definition| &definition.maps[1..])
        .collect();
    let mut diffuse = BTreeMap::new();
    let mut auxiliary = BTreeMap::new();
    {
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        for (key, bytes) in decoded {
            let mut upload = |sampler: &ImageSampler| -> Result<_, Box<dyn Error>> {
                Ok(images.add(texture_upload::image_linear(
                    &bytes,
                    sampler.clone(),
                    RenderAssetUsages::default(),
                )?))
            };
            let diffuse_handle = if diffuse_keys.contains(&key) {
                Some(upload(&diffuse_sampler)?)
            } else {
                None
            };
            if auxiliary_keys.contains(&key) {
                auxiliary.insert(key.clone(), upload(&auxiliary_sampler)?);
            }
            if let Some(handle) = diffuse_handle {
                diffuse.insert(key, handle);
            }
        }
    }
    track_surface::register_basis(app)?;
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        SHADER.id(),
        Shader::from_wgsl(
            include_str!("source_light.wgsl"),
            "grid_source_decal_light.wgsl",
        ),
    )?;
    println!(
        "source_decal_light prepared_materials={} textures={}",
        materials.len(),
        diffuse.len() + auxiliary.len()
    );
    app.world_mut()
        .resource_mut::<Assets<ShaderBuffer>>()
        .insert(LIGHT.id(), shared_uniform::buffer(&common))?;
    app.insert_resource(Prepared {
        common,
        default_fog,
        shadow_strength: defaults,
        materials,
        diffuse,
        auxiliary,
    })
    .add_plugins(MaterialPlugin::<DecalMaterial>::default())
    .add_systems(PostStartup, attach)
    .add_systems(Update, follow_clock.after(crate::le_mans_event::tick));
    crate::car_reflection_overlay::lamp_linear_trial::encoded_lamp_owner::install_decals(app)?;
    Ok(())
}

fn follow_clock(
    prepared: Res<Prepared>,
    clock: Option<Res<timeline_lighting::TimelineLighting>>,
    event: Option<Res<crate::le_mans_event::LeMansEvent>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut last_time: Local<Option<f64>>,
) {
    let (Some(clock), Some(event)) = (clock, event) else {
        return;
    };
    let time = event.time_of_day;
    if *last_time == Some(time) {
        return;
    }
    let Ok((rgb, sample)) = clock.sample(time) else {
        return;
    };
    let Some(sun) = sample.sun_direction else {
        return;
    };
    *last_time = Some(time);
    let direction = sun.direction_to_light();
    let specular_direction = sample
        .phong_direction
        .map_or(direction, |specular| specular.direction_to_light());
    let fog = clock.fog(time).unwrap_or(prepared.default_fog);
    let shadow_strength = clock.decal_shadow_strength(time, prepared.shadow_strength);
    let light = Light {
        sun: Vec3::from_array(rgb.sun).extend(shadow_strength),
        back: Vec3::from_array(rgb.back).extend(0.),
        ambient: Vec3::from_array(rgb.ambient).extend(prepared.common.ambient.w),
        direction: Vec3::from_array(direction).extend(fog.density_cap),
        specular: Vec3::from_array(sample.material_specular_colour).extend(0.),
        specular_direction: Vec3::from_array(specular_direction).extend(0.),
        fog_scale: (Vec3::from_array(fog.colour) * fog.brightness).extend(fog.distance),
    };
    shared_uniform::set(&mut buffers, &LIGHT, &light);
}

fn attach(
    mut commands: Commands,
    prepared: Res<Prepared>,
    parts: Query<(
        Entity,
        &track_surface::SourcePart,
        &Mesh3d,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    meshes: Res<Assets<Mesh>>,
    standards: Res<Assets<StandardMaterial>>,
    mut output: ResMut<Assets<DecalMaterial>>,
) {
    let mut count = 0;
    let mut absent_basis = 0;
    let mut handles = BTreeMap::new();
    for (entity, part, mesh, base) in &parts {
        let Some(definition) = prepared.materials.get(&part.0) else {
            continue;
        };
        let Some(base_material) = standards.get(base.id()) else {
            continue;
        };
        if base_material.alpha_mode != AlphaMode::Blend {
            continue;
        }
        if !meshes.get(mesh.id()).is_some_and(|mesh| {
            mesh.contains_attribute(track_surface::SOURCE_TANGENT.id)
                && mesh.contains_attribute(track_surface::SOURCE_BINORMAL.id)
                && mesh.contains_attribute(Mesh::ATTRIBUTE_UV_1)
        }) {
            absent_basis += 1;
            continue;
        }
        let handle = handles.entry((base.id(), &part.0)).or_insert_with(|| {
            let [diffuse_key, normal_key, specular_key] = definition.maps.each_ref();
            let diffuse = prepared.diffuse[diffuse_key].clone();
            let normal = prepared.auxiliary[normal_key].clone();
            let specular = prepared.auxiliary[specular_key].clone();
            let fresnel = definition.fresnel;
            output.add(DecalMaterial {
                base: base_material.clone(),
                extension: Shared::new(
                    DecalLight {
                        light: prepared.common,
                        fresnel,
                        diffuse,
                        normal,
                        specular,
                    },
                    LIGHT,
                ),
            })
        });
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(handle.clone()));
        count += 1;
    }
    println!("source_decal_light attached_draws={count} missing_basis={absent_basis}");
}
