//! Authored `character_body_rd4.fx` colour pass for the installed driver body,
//! and `character_head_rd4.fx` ([`Head`]) for the heads of whole-body people.
use crate::{
    car_reflection_overlay::SourceFinishLight,
    effective_lighting::{PackedLighting, SpecularColour},
    track_surface::{SOURCE_BINORMAL, SOURCE_TANGENT},
};
use bevy::{
    asset::{RenderAssetUsages, uuid_handle},
    ecs::system::EntityCommands,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{
        ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
        MaterialPlugin,
    },
    prelude::*,
    render::render_resource::{
        AsBindGroup, ColorWrites, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};
use grid_formats::{track_environment::Lighting, track_lighting::Fog};
use std::collections::BTreeMap;

const SHADER: Handle<Shader> = uuid_handle!("be97972e-4d33-4ffd-b205-7d70efd407d8");
/// The scene inputs every driver material reads, one float per texel.
const INPUTS: Handle<Image> = uuid_handle!("7b1e4c2a-58d3-4f69-9a0e-2c6d81f4b357");
/// Texels of [`INPUTS`]: the light's four rows, specular and AO, fog colour, fog range.
const INPUT_TEXELS: u32 = 28;

#[derive(Clone, Copy, PartialEq)]
struct Inputs {
    light: SourceFinishLight,
    specular_ao: Vec4,
    fog: Vec4,
    fog_range: Vec4,
}

impl Inputs {
    fn new(light: SourceFinishLight, specular: [f32; 3], ao: f32, fog: Option<Fog>) -> Self {
        Self {
            light,
            specular_ao: Vec3::from_array(specular).extend(ao),
            fog: fog.map_or(Vec4::ZERO, |f| {
                (Vec3::from_array(f.colour) * f.brightness).extend(f.density_cap)
            }),
            fog_range: Vec4::X * fog.map_or(0., |f| f.distance.recip()),
        }
    }

    /// [`INPUTS`]'s bytes: each float in little-endian order in one
    /// `Rgba8Unorm` texel, rebuilt exactly by the shader.
    fn bytes(&self) -> Vec<u8> {
        let mut bytes = crate::car_reflection_overlay::finish_light_bytes(&self.light);
        bytes.extend(
            [self.specular_ao, self.fog, self.fog_range]
                .iter()
                .flat_map(|row| row.to_array())
                .flat_map(f32::to_le_bytes),
        );
        bytes
    }
}

fn inputs_image(inputs: &Inputs) -> Image {
    Image::new(
        bevy::render::render_resource::Extent3d { width: INPUT_TEXELS, height: 1, depth_or_array_layers: 1 },
        bevy::render::render_resource::TextureDimension::D2,
        inputs.bytes(),
        bevy::render::render_resource::TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    )
}

#[derive(Resource)]
pub(crate) struct Scene {
    current: Inputs,
    fixed_ao: f32,
    fixed_fog: Option<Fog>,
    /// Also used by the exterior when that source rendering path is active.
    pub(crate) exterior: bool,
}

impl Scene {
    pub(crate) fn new(raw: &Lighting, light: SourceFinishLight, fog: Option<Fog>, exterior: bool) -> Option<Self> {
        let packed = PackedLighting::from_static(raw).ok()?;
        let specular = SpecularColour::from_static(raw)
            .ok()?
            .rgb(packed.families[0]);
        let fixed_ao = raw.scalar("fixedao_scale").unwrap_or(1.);
        Some(Self {
            current: Inputs::new(light, specular, fixed_ao, fog),
            fixed_ao,
            fixed_fog: fog,
            exterior,
        })
    }

    pub(crate) fn follow(
        &mut self,
        light: SourceFinishLight,
        timeline: &crate::timeline_lighting::TimelineLighting,
        time: f64,
    ) {
        let Ok((_, lights)) = timeline.sample(time) else {
            return;
        };
        let ao = timeline
            .packed_writer_controls(time, [1., self.fixed_ao])
            .map_or(self.fixed_ao, |v| v[1]);
        self.current = Inputs::new(
            light,
            lights.material_specular_colour,
            ao,
            timeline.fog(time).or(self.fixed_fog),
        );
    }
}

/// What `character_head_rd4.fx` adds to the body program.
#[derive(Clone)]
pub(crate) struct Head {
    /// `TSubSurfaceFallofMap`; white where the model binds none, with the
    /// scattering colours black.
    pub falloff: Handle<Image>,
    /// `EdgePaleColour` and `EdgeDarkColour`.
    pub edges: [Vec4; 2],
    /// `TEnvironmentMap`: the scene's static map, which 0x73B630 gives every
    /// shader group of the pack.
    pub cube: Option<Handle<Image>>,
    /// `character_visor_rd4`: the same program, blended by the diffuse alpha.
    pub glass: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Program {
    head: bool,
    glass: bool,
}

#[derive(Asset, AsBindGroup, TypePath, Clone)]
#[bind_group_data(Program)]
pub(crate) struct Body {
    /// Always [`INPUTS`]. The scene inputs follow the clock in that one
    /// texture: writing them into every material would mark every driver
    /// mesh changed (Bevy re-extracts it and recomputes its bounds) each
    /// frame while the clock runs (backlog row 173).
    #[texture(100, visibility(fragment))]
    inputs: Handle<Image>,
    #[uniform(101)]
    tints: [Vec4; 3],
    #[texture(102, visibility(fragment))]
    #[sampler(103, visibility(fragment))]
    diffuse: Handle<Image>,
    #[texture(104, visibility(fragment))]
    normal: Handle<Image>,
    #[texture(105, visibility(fragment))]
    specular: Handle<Image>,
    #[texture(106, visibility(fragment))]
    tint_mask: Handle<Image>,
    #[texture(109, sample_type = "depth", visibility(fragment))]
    shell_depth: Handle<Image>,
    /// The head program's edge colours and falloff map; unread by the body.
    #[uniform(110)]
    edges: [Vec4; 2],
    #[texture(111, visibility(fragment))]
    falloff: Handle<Image>,
    /// Read by the head program alone.
    #[texture(112, dimension = "cube", visibility(fragment))]
    cube: Option<Handle<Image>>,
    head: bool,
    glass: bool,
}

impl From<&Body> for Program {
    fn from(body: &Body) -> Self {
        Self { head: body.head, glass: body.glass }
    }
}

pub(crate) type Material = ExtendedMaterial<StandardMaterial, Body>;

impl MaterialExtension for Body {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // Depth and shadow pipelines retain the stock vertex inputs and depth.
        if descriptor.vertex.shader == SHADER {
            if key.bind_group_data.head && let Some(fragment) = &mut descriptor.fragment {
                fragment.shader_defs.push("GRID_CHARACTER_HEAD".into());
            }
            if key.bind_group_data.glass && let Some(fragment) = &mut descriptor.fragment {
                // The image's alpha is not the glass's to change.
                for target in fragment.targets.iter_mut().flatten() {
                    target.write_mask = ColorWrites::COLOR;
                }
            }
            let mut attributes = vec![
                Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
                Mesh::ATTRIBUTE_NORMAL.at_shader_location(1),
                Mesh::ATTRIBUTE_UV_0.at_shader_location(2),
                SOURCE_TANGENT.at_shader_location(8),
                SOURCE_BINORMAL.at_shader_location(9),
            ];
            if layout.0.contains(Mesh::ATTRIBUTE_JOINT_INDEX)
                && layout.0.contains(Mesh::ATTRIBUTE_JOINT_WEIGHT)
            {
                attributes.extend([
                    Mesh::ATTRIBUTE_JOINT_INDEX.at_shader_location(6),
                    Mesh::ATTRIBUTE_JOINT_WEIGHT.at_shader_location(7),
                ]);
            }
            descriptor.vertex.buffers = vec![layout.0.get_layout(&attributes)?];
            descriptor.label = Some("grid exterior driver body".into());
        }
        Ok(())
    }
}

#[derive(Clone)]
pub(super) enum Draw {
    Stock(Handle<StandardMaterial>),
    Authored(Handle<Material>),
}

impl Draw {
    pub(super) fn insert(self, entity: &mut EntityCommands) {
        match self {
            Self::Stock(material) => {
                entity.insert(MeshMaterial3d(material));
            }
            Self::Authored(material) => {
                entity.insert(MeshMaterial3d(material));
            }
        }
    }
}

pub(crate) fn prepare(
    bank: &BTreeMap<String, Vec<u8>>,
    names: &[String; 4],
    suit: Option<crate::suit::Tints>,
    images: &mut Assets<Image>,
    textures: &mut BTreeMap<String, Handle<Image>>,
    materials: &mut Assets<Material>,
) -> Option<Handle<Material>> {
    let tints = suit
        .unwrap_or([[255; 3]; 3])
        .map(|rgb| Vec3::from_array(rgb.map(|value| f32::from(value) / 255.)).extend(0.));
    prepare_character(bank, names, tints, None, images, textures, materials)
}

/// The same with the tints as the program takes them, and the head program
/// where `head` is given.
pub(crate) fn prepare_character(
    bank: &BTreeMap<String, Vec<u8>>,
    names: &[String; 4],
    tints: [Vec4; 3],
    head: Option<Head>,
    images: &mut Assets<Image>,
    textures: &mut BTreeMap<String, Handle<Image>>,
    materials: &mut Assets<Material>,
) -> Option<Handle<Material>> {
    let mut image = |name: &String| -> Option<Handle<Image>> {
        if let Some(handle) = textures.get(name) {
            return Some(handle.clone());
        }
        let mut sampler = ImageSamplerDescriptor::linear();
        sampler.set_address_mode(ImageAddressMode::Repeat);
        // All four original samplers filter encoded texels, including the
        // diffuse map. Convert to the working colour space after lighting.
        let image = crate::texture_upload::image_linear(
            bank.get(name)?,
            ImageSampler::Descriptor(sampler),
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .ok()?;
        println!(
            "exterior_driver_body map={name} format={:?} levels={}",
            image.texture_descriptor.format, image.texture_descriptor.mip_level_count
        );
        let handle = images.add(image);
        textures.insert(name.clone(), handle.clone());
        Some(handle)
    };
    let [diffuse, normal, specular, tint_mask] = [
        image(&names[0])?,
        image(&names[1])?,
        image(&names[2])?,
        image(&names[3])?,
    ];
    let program = head.is_some();
    let Head { falloff, mut edges, cube, glass } = head.unwrap_or(Head {
        falloff: Handle::default(), edges: [Vec4::ZERO; 2], cube: None, glass: false,
    });
    edges[0].w = f32::from(cube.is_some());
    Some(materials.add(Material {
        base: StandardMaterial {
            opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
            alpha_mode: if glass { AlphaMode::Blend } else { AlphaMode::Opaque },
            ..default()
        },
        extension: Body {
            inputs: INPUTS,
            tints,
            diffuse,
            normal,
            specular,
            tint_mask,
            shell_depth: crate::cockpit::ownership::SHELL_DEPTH,
            edges,
            falloff,
            cube,
            head: program,
            glass,
        },
    }))
}

/// Writes the scene inputs into [`INPUTS`] in place when they change.
fn update(scene: Res<Scene>, mut images: ResMut<Assets<Image>>, mut written: Local<Option<Inputs>>) {
    if *written != Some(scene.current) && let Some(mut image) = images.get_mut(&INPUTS) {
        image.data = Some(scene.current.bytes());
        *written = Some(scene.current);
    }
}

pub(crate) fn install(app: &mut App) -> Result<(), bevy::asset::InvalidGenerationError> {
    // The drivers and the crowd's whole-body people both ask for it.
    if app.is_plugin_added::<MaterialPlugin<Material>>() {
        return Ok(());
    }
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        SHADER.id(),
        Shader::from_wgsl(include_str!("body.wgsl"), "grid_exterior_driver_body.wgsl"),
    )?;
    let initial = app.world().get_resource::<Scene>().map(|scene| scene.current);
    let image = inputs_image(&initial.unwrap_or(Inputs::new(SourceFinishLight::default(), [0.; 3], 1., None)));
    app.world_mut().resource_mut::<Assets<Image>>().insert(INPUTS.id(), image)?;
    app.add_plugins(MaterialPlugin::<Material>::default())
        .add_systems(PostUpdate, update.run_if(resource_exists::<Scene>));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inputs_texture_carries_every_float_exactly() {
        let light = SourceFinishLight::default();
        let fog = Fog { base_height: 0., top_height: 10., colour: [0.5, 0.25, 2.], brightness: 1.5, density_cap: 0.75, distance: 300. };
        let inputs = Inputs::new(light, [0.5, 0.25, 3.0e-7], 0.75, Some(fog));
        let bytes = inputs.bytes();
        assert_eq!(bytes.len(), 4 * INPUT_TEXELS as usize);
        let light_bytes = crate::car_reflection_overlay::finish_light_bytes(&light);
        assert_eq!(bytes[..light_bytes.len()], light_bytes[..]);
        let words: Vec<u32> = bytes[light_bytes.len()..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_le_bytes(*b))
            .collect();
        let expected: Vec<u32> = [inputs.specular_ao, inputs.fog, inputs.fog_range]
            .iter()
            .flat_map(|row| row.to_array())
            .map(f32::to_bits)
            .collect();
        assert_eq!(words, expected);
        let image = inputs_image(&inputs);
        assert_eq!(image.texture_descriptor.size.width, INPUT_TEXELS);
        assert_eq!(image.data.as_deref(), Some(bytes.as_slice()));
    }
}
