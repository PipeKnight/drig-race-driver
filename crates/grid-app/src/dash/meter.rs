//! Two-state instrument faces. Keep the colour, emission and mask mips
//! independent; only the threshold and backlight change during a race.
use crate::{
    cockpit::{ownership, surface},
    timeline_lighting::shared_uniform::{self, Shared, SharedSlot},
};
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{
        ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
        MaterialPlugin,
    },
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
            TextureFormat,
        },
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};
use grid_formats::{material, osd, pssg, texture};

#[derive(Clone, Copy, Debug, ShaderType)]
struct Inputs {
    environment: Vec4,
    emission: Vec4,
    threshold: f32,
}

#[derive(Asset, AsBindGroup, TypePath, Clone)]
pub(super) struct Extension {
    #[uniform(100)]
    inputs: Inputs,
    #[uniform(101)]
    light: surface::Light,
    #[texture(102, visibility(fragment))]
    #[sampler(103, visibility(fragment))]
    face: Handle<Image>,
    #[texture(104, visibility(fragment))]
    bars: Handle<Image>,
    #[texture(105, visibility(fragment))]
    specular: Handle<Image>,
    #[texture(106, visibility(fragment))]
    levels: Handle<Image>,
    #[texture(107, dimension = "cube", visibility(fragment))]
    #[sampler(108, visibility(fragment))]
    cube: Handle<Image>,
    #[texture(109, sample_type = "depth", visibility(fragment))]
    shell_depth: Handle<Image>,
    #[texture(110, visibility(fragment))]
    glow: Handle<Image>,
    #[texture(111, visibility(fragment))]
    bar_glow: Handle<Image>,
}

// The scene and the individual instrument have different update rates.
// Neither requires rebuilding the material or uploading new images.
impl SharedSlot for Extension {
    const SLOT: u32 = 101;
}

impl SharedSlot for Shared<Extension> {
    const SLOT: u32 = 100;
}

pub(super) type Material = ExtendedMaterial<StandardMaterial, Shared<Shared<Extension>>>;

impl MaterialExtension for Extension {
    fn vertex_shader() -> ShaderRef {
        surface::SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        surface::SHADER.into()
    }

    fn specialize(
        _: &MaterialExtensionPipeline,
        pipeline: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if pipeline.vertex.shader == surface::SHADER {
            pipeline.vertex.buffers = vec![layout.0.get_layout(&[
                Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
                Mesh::ATTRIBUTE_NORMAL.at_shader_location(1),
                Mesh::ATTRIBUTE_UV_0.at_shader_location(2),
            ])?];
            pipeline.vertex.shader_defs.push("GRID_BAR_DISPLAY".into());
            if let Some(fragment) = &mut pipeline.fragment {
                fragment.shader_defs.push("GRID_BAR_DISPLAY".into());
            }
            pipeline.label = Some("grid cockpit bar display".into());
        }
        Ok(())
    }
}

pub(crate) fn install(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Material>::default());
}

#[derive(Clone, Debug)]
pub(super) struct Prepared {
    inputs: Inputs,
    maps: [Vec<u8>; 5],
    cube: Option<Image>,
}

impl Prepared {
    pub(super) fn read(
        tree: &pssg::Tree<'_>,
        shader: &[u8],
        bindings: &[material::TextureBinding<'_>],
        constants: &[material::ShaderConstants<'_>],
    ) -> Option<Self> {
        let saved = constants
            .iter()
            .find(|c| c.shader == shader && c.group == b"motec.fx")?;
        let map = |name: &[u8]| {
            bindings
                .iter()
                .find(|b| b.shader == shader && b.sampler == name && b.container.is_none())
                .map(|b| b.texture)
        };
        let scalar = |name: &[u8]| saved.values.get(name)?.first().copied();
        let rgb = |name: &[u8]| {
            let [r, g, b, ..] = saved.values.get(name)?.as_slice() else {
                return None;
            };
            Some(Vec3::new(*r, *g, *b))
        };
        let inputs = Inputs {
            environment: rgb(b"EnvironmentColour")?.extend(scalar(b"FresnelMax")?),
            emission: rgb(b"EmissiveColour")?.extend(scalar(b"EmissiveMapScale")?),
            threshold: scalar(b"AlphaRef")?,
        };
        let names = [
            map(b"TDiffuseAlphaMap")?,
            map(b"TDiffuseAlphaMap_2")?,
            map(b"TSpecularMap")?,
            map(b"TEmissiveMap")?,
            map(b"TEmissiveMap_2")?,
        ];
        let textures = texture::read_named(tree, &names).ok()?;
        let maps = names.map(|id| {
            textures
                .iter()
                .find(|t| t.id == id)
                .map(crate::texture_upload::packed_display_dds)
        });
        let [
            Some(face),
            Some(bars),
            Some(specular),
            Some(glow),
            Some(bar_glow),
        ] = maps
        else {
            return None;
        };
        let cube = if inputs.environment.w != 0. && inputs.environment.truncate() != Vec3::ZERO {
            let id = map(b"TICEnvironmentMap")?;
            let cubes = osd::read_cubemaps(tree).ok()?;
            let mut image = crate::osd_scene::cube(cubes.iter().find(|c| c.id.as_bytes() == id)?);
            image.texture_descriptor.format = TextureFormat::Rgba8Unorm;
            Some(image)
        } else {
            None
        };
        Some(Self {
            inputs,
            maps: [face, bars, specular, glow, bar_glow],
            cube,
        })
    }

    pub(super) fn upload(
        &self,
        levels: &Image,
        light: surface::Light,
        base: &StandardMaterial,
        images: &mut Assets<Image>,
        buffers: &mut Assets<ShaderBuffer>,
    ) -> Option<(Material, Live)> {
        let maps = self.maps.each_ref().map(|bytes| {
            let mut sampler = ImageSamplerDescriptor::linear();
            sampler.set_address_mode(ImageAddressMode::Repeat);
            crate::texture_upload::image_linear(
                bytes,
                ImageSampler::Descriptor(sampler),
                RenderAssetUsages::RENDER_WORLD,
            )
            .ok()
        });
        let [
            Some(face),
            Some(bars),
            Some(specular),
            Some(glow),
            Some(bar_glow),
        ] = maps
        else {
            return None;
        };
        let extension = Extension {
            inputs: self.inputs,
            light,
            face: images.add(face),
            bars: images.add(bars),
            specular: images.add(specular),
            levels: images.add(levels.clone()),
            glow: images.add(glow),
            bar_glow: images.add(bar_glow),
            cube: images.add(self.cube.clone().unwrap_or_else(surface::black_cube)),
            shell_depth: ownership::SHELL_DEPTH,
        };
        let buffer = buffers.add(shared_uniform::buffer(&self.inputs));
        let material = Material {
            base: StandardMaterial {
                cull_mode: base.cull_mode,
                opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
                ..default()
            },
            extension: Shared::new(Shared::new(extension, surface::LIGHT), buffer.clone()),
        };
        Some((
            material,
            Live {
                inputs: self.inputs,
                buffer,
            },
        ))
    }

    #[cfg(test)]
    pub(super) fn check_upload(&self, mask: &Image, boost: bool, stem: &str) {
        let mut images = Assets::default();
        let mut buffers = Assets::default();
        let (material, mut live) = self
            .upload(
                mask,
                surface::Light::default(),
                &StandardMaterial::default(),
                &mut images,
                &mut buffers,
            )
            .unwrap_or_else(|| panic!("{stem}: display upload failed"));
        let face = &material.extension.inner.inner;
        assert_eq!(self.cube.is_some(), boost, "{stem}");
        for (off, on) in [(&face.face, &face.bars), (&face.glow, &face.bar_glow)] {
            let a = images.get(off).unwrap();
            let b = images.get(on).unwrap();
            assert_eq!(a.size(), b.size(), "{stem}");
            assert_eq!(
                a.texture_descriptor.mip_level_count,
                a.size().max_element().ilog2() + 1,
                "{stem}: incomplete display chain"
            );
            assert_eq!(
                a.texture_descriptor.mip_level_count, b.texture_descriptor.mip_level_count,
                "{stem}"
            );
            assert!(!a.texture_descriptor.format.is_srgb(), "{stem}");
        }
        // A backlight switch must retain the fractional threshold, including
        // when a subsequent feed is invalid. The material stays bound.
        let handle = &material.extension.buffer;
        let stored =
            |buffers: &Assets<ShaderBuffer>| buffers.get(handle).unwrap().data.clone().unwrap();
        let read =
            |bytes: &[u8], at: usize| f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!(read(&stored(&buffers), 28), 0.);
        live.threshold(211.5 / 255., &mut buffers);
        live.backlight(0.3, &mut buffers);
        live.threshold(f32::NAN, &mut buffers);
        let lit = stored(&buffers);
        assert_eq!(read(&lit, 28), 0.3);
        assert_eq!(read(&lit, 32), 211.5 / 255.);
        live.backlight(0., &mut buffers);
        assert_eq!(read(&stored(&buffers), 32), 211.5 / 255.);
    }
}

pub(super) struct Live {
    inputs: Inputs,
    buffer: Handle<ShaderBuffer>,
}

impl Live {
    pub(super) fn threshold(&mut self, value: f32, buffers: &mut Assets<ShaderBuffer>) {
        if value.is_finite() && self.inputs.threshold != value {
            self.inputs.threshold = value;
            shared_uniform::set(buffers, &self.buffer, &self.inputs);
        }
    }

    pub(super) fn backlight(&mut self, scale: f32, buffers: &mut Assets<ShaderBuffer>) {
        self.inputs.emission.w = scale;
        shared_uniform::set(buffers, &self.buffer, &self.inputs);
    }
}
