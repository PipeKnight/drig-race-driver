//! A transparent readout has one live RGBA image. Its alpha covers the
//! instrument face even when the characters emit no light.
use crate::{
    cockpit::surface,
    timeline_lighting::shared_uniform::{Shared, SharedSlot},
};
use bevy::{
    asset::{RenderAssetUsages, uuid_handle},
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType, TextureFormat},
    shader::ShaderRef,
};
use grid_formats::{material, pssg, texture};

const SHADER: Handle<Shader> = uuid_handle!("e5541674-d72e-4e8d-aef4-b7b365aab5ec");

#[derive(Clone, Copy, Debug, ShaderType)]
struct Inputs {
    highlight: Vec4,
    emission: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Clone)]
pub(super) struct Extension {
    #[uniform(100)]
    inputs: Inputs,
    #[uniform(101)]
    light: surface::Light,
    #[texture(102, visibility(fragment))]
    #[sampler(103, visibility(fragment))]
    glyphs: Handle<Image>,
    #[texture(105, visibility(fragment))]
    #[sampler(106, visibility(fragment))]
    specular: Handle<Image>,
}

impl SharedSlot for Extension {
    const SLOT: u32 = 101;
}

pub(super) type Material = ExtendedMaterial<StandardMaterial, Shared<Extension>>;

impl MaterialExtension for Extension {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn enable_shadows() -> bool {
        false
    }
}

pub(crate) fn install(app: &mut App) -> Result<(), bevy::asset::InvalidGenerationError> {
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        SHADER.id(),
        Shader::from_wgsl(include_str!("lcd.wgsl"), "grid_cockpit_lcd.wgsl"),
    )?;
    app.add_plugins(MaterialPlugin::<Material>::default());
    Ok(())
}

#[derive(Clone, Debug)]
pub(super) struct Prepared {
    inputs: Inputs,
    specular: Vec<u8>,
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
            .find(|c| c.shader == shader && c.group == b"lcd_text.fx")?;
        let scalar = |name: &[u8]| saved.values.get(name)?.first().copied();
        let rgb = |name: &[u8]| {
            let [r, g, b, ..] = saved.values.get(name)?.as_slice() else {
                return None;
            };
            Some(Vec3::new(*r, *g, *b))
        };
        let highlight = rgb(b"PhongColour")? * scalar(b"FresnelMax")?;
        let emission = rgb(b"EmissiveColour")? * super::EMISSIVE_FACTOR;
        let inputs = Inputs {
            highlight: highlight.extend(scalar(b"PhongPower")?),
            emission: emission.extend(scalar(b"EmissiveMapScale")?),
        };
        let map = bindings.iter().find(|b| {
            b.shader == shader && b.sampler == b"TSpecularMap" && b.container.is_none()
        })?;
        let textures = texture::read_named(tree, &[map.texture]).ok()?;
        let specular = crate::texture_upload::packed_display_dds(textures.first()?);
        Some(Self { inputs, specular })
    }

    pub(super) fn upload(
        &self,
        glyphs: &Handle<Image>,
        light: surface::Light,
        base: &StandardMaterial,
        images: &mut Assets<Image>,
    ) -> Option<Material> {
        let mut sampler = ImageSamplerDescriptor::linear();
        sampler.set_address_mode(ImageAddressMode::Repeat);
        let specular = crate::texture_upload::image_linear(
            &self.specular,
            ImageSampler::Descriptor(sampler),
            RenderAssetUsages::RENDER_WORLD,
        )
        .ok()?;
        // The shader combines authored RGB values before the transfer to linear.
        {
            let mut text = images.get_mut(glyphs)?;
            text.texture_descriptor.format = TextureFormat::Rgba8Unorm;
            text.sampler = ImageSampler::linear();
        }
        let extension = Extension {
            inputs: self.inputs,
            light,
            glyphs: glyphs.clone(),
            specular: images.add(specular),
        };
        Some(Material {
            base: StandardMaterial {
                alpha_mode: AlphaMode::Blend,
                cull_mode: base.cull_mode,
                ..default()
            },
            extension: Shared::new(extension, surface::LIGHT),
        })
    }

    #[cfg(test)]
    pub(super) fn check_upload(&self, frame: Image, switched: Option<f32>, stem: &str) -> f32 {
        let mut images = Assets::default();
        let original = frame.data.clone();
        let glyphs = images.add(frame);
        let mut material = self
            .upload(
                &glyphs,
                surface::Light::default(),
                &StandardMaterial::default(),
                &mut images,
            )
            .unwrap_or_else(|| panic!("{stem}: LCD upload failed"));
        assert_eq!(material.base.alpha_mode, AlphaMode::Blend);
        let specular = images.get(&material.extension.specular).unwrap();
        assert!(!specular.texture_descriptor.format.is_srgb());
        assert_eq!(specular.texture_descriptor.mip_level_count, 8, "{stem}");
        let saved = material.extension.inputs.emission.w;
        if let Some(scale) = switched {
            assert_eq!(scale, saved, "{stem}");
            backlight(&mut material, 0.3);
            assert_eq!(material.extension.inputs.emission.w, 0.3);
            backlight(&mut material, scale);
            assert_eq!(material.extension.inputs.emission.w, saved);
        }
        assert_eq!(material.extension.glyphs, glyphs);
        let text = images.get(&material.extension.glyphs).unwrap();
        assert_eq!(text.texture_descriptor.format, TextureFormat::Rgba8Unorm);
        assert_eq!(text.data, original);
        saved
    }
}

pub(super) fn backlight(material: &mut Material, scale: f32) {
    material.extension.inputs.emission.w = scale;
}
