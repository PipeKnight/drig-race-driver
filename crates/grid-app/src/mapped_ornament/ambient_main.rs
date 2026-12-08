//! Main colour pass for the installed `object_simple_ambient` family.
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Once,
};

use bevy::{
    asset::{RenderAssetUsages, uuid_handle},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{
        ExtendedMaterial, MainPassAmbientOrnament, MaterialExtension, MaterialExtensionKey,
        MaterialExtensionPipeline, MeshPipelineKey,
    },
    prelude::*,
    render::{
        extract_component::ExtractComponentPlugin,
        render_resource::{
            AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, ColorWrites,
            CompareFunction, Face, RenderPipelineDescriptor, ShaderType,
            SpecializedMeshPipelineError, TextureFormat,
        },
        renderer::RenderDevice,
        storage::ShaderBuffer,
    },
    shader::ShaderDefVal,
};
use grid_formats::{pssg, texture, track_lighting::Fog};

use super::{Maps, ShadowBase, Terms};
use crate::{
    ViewerCamera,
    timeline_lighting::shared_uniform::{self, Shared, SharedSlot},
    track_surface::{self, SourcePart},
    water_probe::SceneryOrnament,
};

const SHADER: Handle<Shader> = uuid_handle!("35a0de42-f2a2-49e1-9df5-8acf6c42cc57");
const GROUPS: [&str; 2] = ["object_simple_ambient", "object_simple_ambient_instanced"];
pub(crate) type AmbientMaterial = ExtendedMaterial<StandardMaterial, Shared<AmbientMain>>;
/// The fog every ambient ornament shares; the race clock rewrites this one buffer (F1183).
const FOG: Handle<ShaderBuffer> = uuid_handle!("4a7e1c92-d36b-4f05-8e2a-91b5c07d6f38");

#[derive(Clone, Copy, Debug, ShaderType)]
struct Inputs {
    // c24.xyz: encoded fog colour; w: c25.w (density cap).
    fog: Vec4,
    // x: c25.z (inverse fog distance).
    range: Vec4,
}

impl Inputs {
    fn new(fog: Fog) -> Self {
        Self {
            fog: (Vec3::from_array(fog.colour) * fog.brightness).extend(fog.density_cap),
            range: Vec4::new(fog.distance.recip(), 0., 0., 0.),
        }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct AmbientMain {
    /// Shared: see [`FOG`].
    #[uniform(100, visibility(fragment))]
    inputs: Inputs,
    /// c16.xyz: encoded EnvironmentColour of this material.
    #[uniform(103, visibility(fragment))]
    addend: Vec4,
    #[texture(101, visibility(fragment))]
    #[sampler(102, visibility(fragment))]
    encoded_diffuse: Handle<Image>,
}

impl SharedSlot for AmbientMain {
    const SLOT: u32 = 100;
}

impl MaterialExtension for AmbientMain {
    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let flags = key.mesh_key;
        if !flags
            .contains(MeshPipelineKey::MAIN_PASS_AMBIENT_ORNAMENT | MeshPipelineKey::MAY_DISCARD)
            // Ordinary Enhanced SSAO has depth/normal prepasses. A forward
            // view may read them; their own pipelines keep StandardMaterial.
            || flags.intersects(
                MeshPipelineKey::DEFERRED_PREPASS
                    | MeshPipelineKey::TEMPORAL_JITTER
                    | MeshPipelineKey::READS_VIEW_TRANSMISSION_TEXTURE
                    | MeshPipelineKey::STATIC_SCENERY_CHEAP
                    | MeshPipelineKey::INVERT_CULLING
                    | MeshPipelineKey::OIT_ENABLED,
            )
            || flags.intersection(MeshPipelineKey::BLEND_RESERVED_BITS)
                != MeshPipelineKey::BLEND_OPAQUE
            || descriptor.multisample.count != 1
            || descriptor.multisample.alpha_to_coverage_enabled
            || descriptor.primitive.cull_mode != Some(Face::Back)
            || !descriptor.depth_stencil.as_ref().is_some_and(|depth| {
                depth.format == TextureFormat::Depth32Float
                    && depth.depth_write_enabled == Some(true)
                    && depth.depth_compare == Some(CompareFunction::GreaterEqual)
            })
        {
            return Ok(());
        }
        let Some(fragment) = descriptor.fragment.as_mut() else {
            return Ok(());
        };
        let has = |name| {
            fragment
                .shader_defs
                .iter()
                .any(|def| matches!(def, ShaderDefVal::Bool(key, true) if key == name))
        };
        if !has("VERTEX_POSITIONS")
            || !has("VERTEX_UVS_A")
            || [
                "PREPASS_PIPELINE",
                "SKINNED",
                "MORPH_TARGETS",
                "MESHLET_MESH_MATERIAL_PASS",
                "BINDLESS",
                "FORWARD_DECAL",
                "OIT_ENABLED",
                "TONEMAP_IN_SHADER",
                "PREMULTIPLY_ALPHA",
            ]
            .into_iter()
            .any(has)
        {
            return Ok(());
        }
        let [Some(target)] = fragment.targets.as_mut_slice() else {
            return Ok(());
        };
        if target.format != TextureFormat::Rgba16Float
            || target.write_mask != ColorWrites::ALL
            || target.blend.is_some()
        {
            return Ok(());
        }
        // D3D9 CW culling maps to the existing Back cull on converted meshes.
        // The shader's diffuse alpha drives the test, but the blend stores zero.
        target.blend = Some(BlendState {
            color: BlendComponent::REPLACE,
            alpha: BlendComponent {
                src_factor: BlendFactor::Zero,
                dst_factor: BlendFactor::Zero,
                operation: BlendOperation::Add,
            },
        });
        fragment.shader = SHADER.clone();
        descriptor.label = Some("scenery_ambient_main".into());
        static ANNOUNCE: Once = Once::new();
        ANNOUNCE.call_once(|| {
            println!(
                "scenery_ambient_main pipeline=source target=rgba16f samples=1 alpha_test=greater127 alpha_store=zero depth=reverse_ge_write cull=back"
            );
        });
        Ok(())
    }
}

/// Check the exact main technique separately from the already installed mask-16 code.
fn main_passes_match(pack: &pssg::Tree<'_>) -> bool {
    GROUPS.into_iter().all(|group| {
        let mut groups = pack.nodes.iter().enumerate().filter(|(index, _)| {
            pack.name(*index) == b"SHADERGROUP"
                && pack.string(*index, b"id").ok() == Some(group.as_bytes())
        });
        let Some((_, entry)) = groups.next() else {
            return false;
        };
        if groups.next().is_some() {
            return false;
        }
        let mut passes = entry.children.iter().copied().filter(|&pass| {
            pack.name(pass) == b"SHADERGROUPPASS"
                && pack
                    .integer(pass, b"passConfigMask")
                    .is_ok_and(|mask| mask & 1 != 0)
        });
        let Some(pass) = passes.next() else {
            return false;
        };
        let vertex = format!("#{group}.{group}.cg.vp");
        let fragment = format!("#{group}.cg.fp");
        passes.next().is_none()
            && pack.string(pass, b"vertexProgram").ok() == Some(vertex.as_bytes())
            && pack.string(pass, b"fragmentProgram").ok() == Some(fragment.as_bytes())
            && [
                (b"alphaTestFunc".as_slice(), b"GREATER".as_slice()),
                (b"depthTestFunc", b"LEQUAL"),
                (b"cullFaceType", b"CW"),
                (b"blendSource", b"ONE"),
                (b"blendDest", b"ZERO"),
                (b"blendSourceAlpha", b"ZERO"),
                (b"blendDestAlpha", b"ZERO"),
            ]
            .into_iter()
            .all(|(name, value)| pack.string(pass, name).ok() == Some(value))
            && [
                (b"passConfigMask".as_slice(), 1),
                (b"alphaTestEnable", 1),
                (b"alphaTestRef", 0.5f32.to_bits()),
                (b"blendEnable", 1),
                (b"separateAlphaBlendEnable", 1),
                (b"alphaToCoverageEnable", 0),
                (b"depthTestEnable", 1),
                (b"depthMaskEnable", 1),
                (b"colorMaskRed", 1),
                (b"colorMaskGreen", 1),
                (b"colorMaskBlue", 1),
                (b"colorMaskAlpha", 1),
                (b"renderTargetMask", 0),
                (b"clearMask", 0),
            ]
            .into_iter()
            .all(|(name, value)| pack.integer(pass, name).ok() == Some(value))
    })
}

struct Binding {
    extension: Shared<AmbientMain>,
    source_texture: String,
}

#[derive(Resource)]
pub(crate) struct AmbientBindings(BTreeMap<String, Binding>);

pub(super) fn install(
    app: &mut App,
    root: &Path,
    textures: &pssg::Tree<'_>,
    maps: &BTreeMap<String, Maps>,
    terms: &Terms,
) -> Result<(), bevy::asset::InvalidGenerationError> {
    let expected: BTreeSet<_> = maps
        .values()
        .filter_map(|m| m.ambient_diffuse.as_deref())
        .collect();
    if expected.is_empty() {
        return Ok(());
    }
    let pack_verified = crate::scene_load::read(&root.join("shaderpack/shaderpack.pssg"))
        .ok()
        .and_then(|bytes| {
            pssg::read_tree(&bytes)
                .ok()
                .map(|pack| main_passes_match(&pack))
        })
        .unwrap_or(false);
    if !pack_verified {
        println!("scenery_ambient_main fallback=shaderpack");
        return Ok(());
    }
    let Ok(texture_list) = texture::read_textures(textures) else {
        println!("scenery_ambient_main fallback=texture_package");
        return Ok(());
    };
    let trilinear: BTreeSet<_> = textures
        .nodes
        .iter()
        .enumerate()
        .filter(|(index, _)| {
            textures.name(*index) == b"TEXTURE"
                && textures.integer(*index, b"minFilter").ok() == Some(5)
                && textures.integer(*index, b"magFilter").ok() == Some(1)
        })
        .filter_map(|(index, _)| textures.string(index, b"id").ok())
        .collect();
    let mut loaded = BTreeMap::new();
    {
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        for source in texture_list {
            let Ok(id) = std::str::from_utf8(source.id) else {
                continue;
            };
            if !expected.contains(id) {
                continue;
            }
            if !trilinear.contains(source.id) {
                println!("scenery_ambient_main fallback=filter texture={id}");
                continue;
            }
            let Ok(wrap) = texture::wrap(textures, source.id) else {
                println!("scenery_ambient_main fallback=sampler texture={id}");
                continue;
            };
            // UNORM keeps the original stored RGB codes during bilinear/trilinear
            // filtering. The ordinary sRGB base texture is still the fallback.
            let (dds, _) = source.validated_dds();
            let image = crate::texture_upload::image_linear(
                &dds,
                crate::osd_scene::sampler(wrap),
                RenderAssetUsages::default(),
            );
            match image {
                Ok(image) => {
                    loaded.insert(id, images.add(image));
                }
                Err(error) => {
                    println!("scenery_ambient_main fallback=texture texture={id} error={error}")
                }
            }
        }
    }
    let inputs = Inputs { fog: terms.fog, range: Vec4::new(terms.controls.x, 0., 0., 0.) };
    let bindings: BTreeMap<_, _> = maps
        .iter()
        .filter_map(|(name, map)| {
            let id = map.ambient_diffuse.as_ref()?;
            let diffuse = loaded.get(id.as_str())?;
            let addend = map.cheap_ambient?;
            Some((
                name.clone(),
                Binding {
                    extension: Shared::new(
                        AmbientMain {
                            inputs,
                            addend: addend.extend(0.),
                            encoded_diffuse: diffuse.clone(),
                        },
                        FOG,
                    ),
                    source_texture: format!("objectstextures.pssg#{id}"),
                },
            ))
        })
        .collect();
    if bindings.is_empty() {
        return Ok(());
    }
    println!(
        "scenery_ambient_main definitions={} diffuse=encoded_unorm filter=trilinear",
        bindings.len()
    );
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        SHADER.id(),
        Shader::from_wgsl(include_str!("ambient_main.wgsl"), "grid_ambient_main.wgsl"),
    )?;
    // The extension does not override StandardMaterial's shader generally.
    // Only the type-matched forward view can request the fragment replacement.
    app.world_mut()
        .resource_mut::<Assets<ShaderBuffer>>()
        .insert(FOG.id(), shared_uniform::buffer(&inputs))?;
    app.insert_resource(AmbientBindings(bindings))
        .add_plugins((
            MaterialPlugin::<AmbientMaterial>::default(),
            ExtractComponentPlugin::<MainPassAmbientOrnament>::default(),
        ))
        .add_systems(PostStartup, attach.after(super::attach));
    Ok(())
}

type AmbientPart<'a> = (
    Entity,
    &'a SourcePart,
    &'a Mesh3d,
    &'a MeshMaterial3d<StandardMaterial>,
    Option<&'a Name>,
);

#[expect(clippy::too_many_arguments)] // Separate scene ownership, entities and material stores.
pub(crate) fn attach(
    mut commands: Commands,
    bindings: Res<AmbientBindings>,
    device: Res<RenderDevice>,
    meshes: Res<Assets<Mesh>>,
    standard: Res<Assets<StandardMaterial>>,
    mut ambient: ResMut<Assets<AmbientMaterial>>,
    overrides: Option<Res<crate::texture_overrides::Active>>,
    views: Query<Entity, (With<ViewerCamera>, With<Camera3d>)>,
    parts: Query<AmbientPart<'_>, Without<SceneryOrnament>>,
) {
    if !track_surface::normal_layout_supported(&device) {
        println!("scenery_ambient_main fallback=device");
        return;
    }
    let Ok(view) = views.single() else {
        println!("scenery_ambient_main fallback=primary_view");
        return;
    };
    let mut handles = BTreeMap::new();
    let mut draws = BTreeSet::new();
    let mut count = 0;
    for (entity, source, mesh, material, name) in &parts {
        let Some(binding) = bindings.0.get(&source.0) else {
            continue;
        };
        if overrides
            .as_ref()
            .is_some_and(|overrides| overrides.0.contains(&binding.source_texture))
            || !meshes
                .get(&mesh.0)
                .is_some_and(|mesh| mesh.attribute(Mesh::ATTRIBUTE_UV_0).is_some())
        {
            continue;
        }
        let Some(base) = standard.get(&material.0).filter(|base| {
            !base.unlit
                && matches!(base.alpha_mode, AlphaMode::Mask(_))
                && base.cull_mode == Some(Face::Back)
                && base.specular_transmission == 0.
                && base.diffuse_transmission == 0.
                && base.base_color_texture.is_some()
        }) else {
            continue;
        };
        let handle = handles
            .entry((material.0.id(), &source.0))
            .or_insert_with(|| {
                ambient.add(AmbientMaterial {
                    base: base.clone(),
                    extension: binding.extension.clone(),
                })
            });
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert((
                MeshMaterial3d(handle.clone()),
                ShadowBase(material.0.clone()),
            ));
        count += 1;
        draws.insert((
            name.map(Name::as_str),
            source.0.as_str(),
            binding.source_texture.as_str(),
        ));
    }
    for (draw, material, texture) in draws {
        println!("scenery_ambient_main bound draw={draw:?} material={material} texture={texture}");
    }
    if count > 0 {
        commands
            .entity(view)
            .insert(MainPassAmbientOrnament::new::<AmbientMaterial>());
    }
    println!(
        "scenery_ambient_main attached={count} materials={}",
        handles.len()
    );
}

pub(crate) fn apply_fog(buffers: &mut Assets<ShaderBuffer>, fog: Fog) {
    shared_uniform::set(buffers, &FOG, &Inputs::new(fog));
}
