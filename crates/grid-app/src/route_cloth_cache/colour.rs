//! Authored display-code lighting for the forward route-cloth faces.
use std::{collections::BTreeMap, error::Error, path::Path};

use bevy::{
    asset::uuid_handle,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin},
    prelude::*,
    render::{render_resource::{AsBindGroup, ShaderType}, storage::ShaderBuffer},
    shader::ShaderRef,
};
use grid_formats::track_lighting::{Fog, Sun};
use grid_tools::{environment::Environment, route::Route, time_of_day::Mode};

use crate::{
    effective_lighting::{EffectiveLighting, PackedLighting},
    material_slabs::Switch,
    texture_upload,
    timeline_lighting::shared_uniform::{self, Shared, SharedSlot},
    track_surface::{InfieldLight, SourcePart},
};

use super::ColourMaterials;

const SHADER: Handle<Shader> = uuid_handle!("448224c3-264b-497e-a7f3-a96b8aa9a16f");
/// The light every cloth material binds (`shared_uniform`): the timeline writes this buffer only.
const LIGHT: Handle<ShaderBuffer> = uuid_handle!("5b0e2f63-1a7d-4c86-9f3e-2d8c41a7e915");

#[derive(Clone, Copy, PartialEq, Resource, ShaderType)]
struct Light {
    sun: Vec4,
    direction: Vec4,
    back: Vec4,
    ambient: Vec4,
    fog: Vec4,
}

impl Light {
    fn new(rgb: EffectiveLighting, sun: Sun, strength: f32, fog: Option<Fog>) -> Self {
        Self {
            sun: Vec3::from_array(rgb.sun).extend(strength),
            direction: Vec3::from_array(sun.direction_to_light())
                .extend(fog.map_or(0., |fog| fog.distance.recip())),
            back: Vec3::from_array(rgb.back).extend(0.),
            ambient: Vec3::from_array(rgb.ambient).extend(0.),
            fog: fog.map_or(Vec4::ZERO, |fog| {
                (Vec3::from_array(fog.colour) * fog.brightness).extend(fog.density_cap)
            }),
        }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
#[data(100, Light, binding_array(121))]
#[bindless(index_table(range(100..103), binding(120)))]
pub(crate) struct SourceColour {
    light: Light,
    #[texture(101, visibility(fragment))]
    #[sampler(102, visibility(fragment))]
    diffuse: Handle<Image>,
}

impl SharedSlot for SourceColour {
    const SLOT: u32 = 100;

    fn slabs() -> Option<&'static Switch> {
        static SWITCH: Switch = Switch::new("GRID_CLOTH_BINDLESS");
        Some(&SWITCH)
    }
}

impl From<&SourceColour> for Light {
    fn from(colour: &SourceColour) -> Self {
        colour.light
    }
}

pub(crate) type Material = ExtendedMaterial<StandardMaterial, Shared<SourceColour>>;

impl MaterialExtension for SourceColour {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

pub(crate) fn install(app: &mut App, root: &Path, route: &Route) -> Result<(), Box<dyn Error>> {
    if app.world().resource::<ColourMaterials>().0.is_empty() {
        return Ok(());
    }
    let environment = Environment::for_route(root, route)?;
    let lighting = &environment.lighting;
    let Some([height_degrees, rotation_degrees]) = lighting.sun() else {
        return Ok(());
    };
    let Ok((_, rgb)) = PackedLighting::from_static(lighting)
        .and_then(|packed| packed.resolve(Mode::None, None, 0.))
    else {
        return Ok(());
    };
    let sun = Sun {
        height_degrees,
        rotation_degrees,
    };
    let strength = lighting.scalar("shadow_strength").unwrap_or(1.).clamp(0., 1.);
    let light = Light::new(rgb, sun, strength, Fog::from_lighting(lighting).ok());
    let shader = crate::night_lights::receiver_shader(
        app, include_str!("colour.wgsl"), "grid_route_cloth_colour.wgsl",
    )?;
    app.world_mut().resource_mut::<Assets<Shader>>().insert(SHADER.id(), shader)?;
    app.world_mut()
        .resource_mut::<Assets<ShaderBuffer>>()
        .insert(LIGHT.id(), shared_uniform::buffer(&light))?;
    app.insert_resource(light)
        .add_plugins(MaterialPlugin::<Material>::default())
        .add_systems(PostStartup, attach);
    Ok(())
}

fn attach(
    mut commands: Commands,
    admitted: Res<ColourMaterials>,
    light: Res<Light>,
    standard: Res<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<Material>>,
    parts: Query<
        (Entity, &SourcePart, &MeshMaterial3d<StandardMaterial>),
        Without<crate::water_probe::SceneryOrnament>,
    >,
) {
    let mut diffuse_handles = BTreeMap::new();
    let mut material_handles = BTreeMap::new();
    let mut sampler = ImageSamplerDescriptor::linear();
    sampler.set_address_mode(ImageAddressMode::Repeat);
    sampler.anisotropy_clamp = 2;
    let sampler = ImageSampler::Descriptor(sampler);
    let mut attached = 0;
    for (entity, source, handle) in &parts {
        if !admitted.0.contains(&source.0) {
            continue;
        }
        let material = material_handles.entry(handle.0.id()).or_insert_with(|| {
            let mut base = standard.get(&handle.0)?.clone();
            let original = base.base_color_texture.as_ref()?;
            let diffuse = diffuse_handles.entry(original.id()).or_insert_with(|| {
                let mut encoded = texture_upload::encoded_colour_copy(images.get(original)?)?;
                encoded.sampler = sampler.clone();
                println!(
                    "route_cloth_diffuse source={:?} format={:?} extent={:?} mips={} sampler={:?}",
                    original.id(),
                    encoded.texture_descriptor.format,
                    encoded.texture_descriptor.size,
                    encoded.texture_descriptor.mip_level_count,
                    encoded.sampler,
                );
                Some(images.add(encoded))
            });
            let diffuse = diffuse.as_ref()?.clone();
            // Use the ordinary masked forward phase, even when the profile
            // leaves material render-method selection to the default.
            base.opaque_render_method = bevy::material::OpaqueRendererMethod::Forward;
            // The depth and shadow prepasses use the base material's alpha.
            // Give them the same image and sampler as the colour pass.
            base.base_color_texture = Some(diffuse.clone());
            Some(materials.add(Material {
                base,
                extension: Shared::new(SourceColour { light: *light, diffuse }, LIGHT),
            }))
        });
        if let Some(material) = material {
            commands
                .entity(entity)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert(MeshMaterial3d(material.clone()));
            attached += 1;
        }
    }
    println!(
        "route_cloth_colour attached={attached} materials={} mask=directional_day",
        material_handles.values().flatten().count(),
    );
}

/// Writes the timeline light into the buffer every cloth material binds; the
/// materials themselves stay unchanged, so none is prepared again.
pub(crate) fn apply_timeline(buffers: &mut Assets<ShaderBuffer>, light: InfieldLight) {
    let source = Light::new(light.rgb, light.sun, light.shadow_strength, light.fog);
    shared_uniform::set(buffers, &LIGHT, &source);
}
