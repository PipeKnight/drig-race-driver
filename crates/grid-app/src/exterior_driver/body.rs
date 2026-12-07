//! Authored `character_body_rd4.fx` colour pass for the installed driver body.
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
        AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};
use grid_formats::{track_environment::Lighting, track_lighting::Fog};
use std::collections::BTreeMap;

const SHADER: Handle<Shader> = uuid_handle!("be97972e-4d33-4ffd-b205-7d70efd407d8");

#[derive(Clone, Copy, PartialEq, ShaderType)]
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
}

#[derive(Resource)]
pub(crate) struct Scene {
    current: Inputs,
    fixed_ao: f32,
    fixed_fog: Option<Fog>,
}

impl Scene {
    pub(crate) fn new(raw: &Lighting, light: SourceFinishLight, fog: Option<Fog>) -> Option<Self> {
        let packed = PackedLighting::from_static(raw).ok()?;
        let specular = SpecularColour::from_static(raw)
            .ok()?
            .rgb(packed.families[0]);
        let fixed_ao = raw.scalar("fixedao_scale").unwrap_or(1.);
        Some(Self {
            current: Inputs::new(light, specular, fixed_ao, fog),
            fixed_ao,
            fixed_fog: fog,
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

#[derive(Asset, AsBindGroup, TypePath, Clone)]
pub(super) struct Body {
    #[uniform(100)]
    inputs: Inputs,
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
}

pub(super) type Material = ExtendedMaterial<StandardMaterial, Body>;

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
        _: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // Depth and shadow pipelines retain the stock vertex inputs and depth.
        if descriptor.vertex.shader == SHADER {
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

pub(super) fn prepare(
    model: &crate::driver::Model,
    instance: &crate::driver::Instance,
    suit: Option<crate::suit::Tints>,
    scene: &Scene,
    images: &mut Assets<Image>,
    textures: &mut BTreeMap<String, Handle<Image>>,
    materials: &mut Assets<Material>,
) -> Option<Draw> {
    let names = instance.body_textures.as_ref()?;
    let mut image = |name: &String| -> Option<Handle<Image>> {
        if let Some(handle) = textures.get(name) {
            return Some(handle.clone());
        }
        let mut sampler = ImageSamplerDescriptor::linear();
        sampler.set_address_mode(ImageAddressMode::Repeat);
        // All four original samplers filter encoded texels, including the
        // diffuse map. Convert to the working colour space after lighting.
        let image = crate::texture_upload::image_linear(
            model.textures.get(name)?,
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
    let tints = suit
        .unwrap_or([[255; 3]; 3])
        .map(|rgb| Vec3::from_array(rgb.map(|value| f32::from(value) / 255.)).extend(0.));
    println!(
        "exterior_driver_body material=authored shader={}",
        instance.shader
    );
    Some(Draw::Authored(materials.add(Material {
        base: StandardMaterial {
            opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
            ..default()
        },
        extension: Body {
            inputs: scene.current,
            tints,
            diffuse,
            normal,
            specular,
            tint_mask,
        },
    })))
}

fn update(scene: Res<Scene>, mut current: ResMut<Assets<Material>>) {
    if scene.is_changed() {
        let stale: Vec<_> = current
            .iter()
            .filter_map(|(id, m)| (m.extension.inputs != scene.current).then_some(id))
            .collect();
        for id in stale {
            if let Some(mut material) = current.get_mut(id) {
                material.extension.inputs = scene.current;
            }
        }
    }
}

pub(super) fn install(app: &mut App) -> Result<(), bevy::asset::InvalidGenerationError> {
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        SHADER.id(),
        Shader::from_wgsl(include_str!("body.wgsl"), "grid_exterior_driver_body.wgsl"),
    )?;
    app.add_plugins(MaterialPlugin::<Material>::default())
        .add_systems(PostUpdate, update.run_if(resource_exists::<Scene>));
    Ok(())
}
