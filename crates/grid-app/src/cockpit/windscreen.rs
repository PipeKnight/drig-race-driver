//! Cockpit panes use the shared encoded transparent span where available.
use bevy::{
    asset::{RenderAssetUsages, uuid_handle},
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin},
    prelude::*,
    render::{render_resource::{AsBindGroup, ShaderType, TextureFormat}, storage::ShaderBuffer},
    shader::ShaderRef,
};
use grid_formats::{material, osd, pssg, texture};
use std::collections::{BTreeMap, BTreeSet};
use crate::car_reflection_overlay::Tuning;
use crate::timeline_lighting::shared_uniform::{self, Shared, SharedSlot};

const MAPS: [&[u8]; 4] = [b"TDiffuseAlphaMap", b"TDiffuseCrackMap", b"TSpecularMap", b"TDustMap"];

#[derive(Clone, Debug)]
struct Inputs {
    maps: [Vec<u8>; 4],
    cube: Option<Vec<u8>>,
    controls: Controls,
}

#[derive(Clone, Copy, Debug, Default, ShaderType)]
struct Controls {
    phong: Vec4,
    environment: Vec4,
    scroll: Vec2,
    authored: u32,
    cracked: u32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Prepared {
    panes: BTreeMap<String, Inputs>,
    maps: BTreeMap<Vec<u8>, Vec<u8>>,
    cubes: BTreeMap<Vec<u8>, Image>,
}

impl Prepared {
    pub(super) fn read(tree: &pssg::Tree<'_>, root: &std::path::Path) -> Result<Self, Box<dyn std::error::Error>> {
        let tuning = Tuning::read(root)?;
        let mut bindings = BTreeMap::<_, BTreeMap<_, _>>::new();
        for binding in material::read_texture_bindings(tree)? {
            if binding.container.is_none() {
                bindings.entry(binding.shader).or_default().insert(binding.sampler, binding.texture);
            }
        }
        let mut panes = BTreeMap::new();
        let mut needed = BTreeSet::new();
        let mut needed_cubes = BTreeSet::new();
        for saved in material::read_constants(tree)? {
            if saved.group != b"interior_windscreen.fx" {
                continue;
            }
            let Some(bindings) = bindings.get(saved.shader) else { continue };
            let map = |name: &[u8]| bindings.get(name).copied();
            let [Some(clean), Some(cracked), Some(specular), Some(dust)] = MAPS.map(map) else { continue };
            let scalar = |name: &[u8]| saved.values.get(name)
                .and_then(|v| v.first().copied()).filter(|v| v.is_finite());
            let rgb = |name: &[u8]| {
                let [r, g, b, ..] = saved.values.get(name)?.as_slice() else { return None };
                let value = Vec3::new(*r, *g, *b);
                value.is_finite().then_some(value)
            };
            let (Some(environment), Some(phong), Some(fresnel), Some(power)) = (
                rgb(b"EnvironmentColour"), rgb(b"PhongColour"), scalar(b"FresnelMax"), scalar(b"PhongPower"),
            ) else { continue };
            // `materials.xml` replaces the saved highlight of the panes too:
            // power 25.1 where most cars save 10 (CAR_REFLECTIONS.md section 1.6).
            let name = String::from_utf8_lossy(saved.shader);
            let (power, fresnel) = tuning.record(&name).map_or((power, fresnel), |r| (r[0], r[8]));
            let cube = map(b"TICEnvironmentMap");
            if cube.is_none() && environment != Vec3::ZERO {
                continue;
            }
            let maps = [clean, cracked, specular, dust];
            needed.extend(maps);
            needed_cubes.extend(cube);
            panes.insert(format!("car0/interior/glass/{name}"), Inputs {
                maps: maps.map(<[u8]>::to_vec),
                cube: cube.map(<[u8]>::to_vec),
                controls: Controls {
                    phong: phong.extend(power),
                    environment: environment.extend(fresnel),
                    scroll: Vec2::new(scalar(b"ScrollU").unwrap_or(0.), scalar(b"ScrollV").unwrap_or(0.)),
                    authored: 1,
                    cracked: 0,
                },
            });
        }
        let names = needed.into_iter().collect::<Vec<_>>();
        let maps = texture::read_named(tree, &names)?
            .into_iter().map(|map| (map.id.to_vec(), map.validated_dds().0)).collect();
        let cubes = osd::read_cubemaps(tree)?.iter()
            .filter(|cube| needed_cubes.contains(cube.id.as_bytes()))
            .map(|cube| {
                let mut image = crate::osd_scene::cube(cube);
                image.texture_descriptor.format = TextureFormat::Rgba8Unorm;
                (cube.id.as_bytes().to_vec(), image)
            }).collect();
        Ok(Self { panes, maps, cubes })
    }

    fn upload(&self, role: &str, images: &mut Assets<Image>) -> Option<Pane> {
        images.get(&crate::car_reflection_overlay::VEHICLE_DISPLAY)?;
        let source = self.panes.get(role)?;
        let mut sampler = ImageSamplerDescriptor::linear();
        sampler.set_address_mode(ImageAddressMode::Repeat);
        let sampler = ImageSampler::Descriptor(sampler);
        let mut uploaded = BTreeMap::new();
        let [clean, cracked, specular, dust] = source.maps.each_ref().map(|id| {
            if let Some(handle) = uploaded.get(id) {
                return Some(Handle::clone(handle));
            }
            let texture = self.maps.get(id)?;
            let image = crate::texture_upload::image_linear(texture, sampler.clone(), RenderAssetUsages::RENDER_WORLD).ok()?;
            let handle = images.add(image);
            uploaded.insert(id.clone(), handle.clone());
            Some(handle)
        });
        let cube = source.cube.as_ref().and_then(|id| self.cubes.get(id))
            .cloned().map(|image| images.add(image));
        if source.cube.is_some() && cube.is_none() {
            return None;
        }
        Some(Pane {
            controls: source.controls, clean: Some(clean?), cracked: Some(cracked?),
            specular: Some(specular?), dust: Some(dust?), cube,
            display: Some(crate::car_reflection_overlay::VEHICLE_DISPLAY),
            light: super::surface::Light::default(),
        })
    }
}

pub(crate) const SHADER: Handle<Shader> = uuid_handle!("e19e49f8-290e-426b-b8cb-eca9ba215020");

#[derive(Asset, AsBindGroup, Clone, Default, TypePath)]
pub(crate) struct Pane {
    #[uniform(100)]
    controls: Controls,
    #[uniform(101)]
    light: super::surface::Light,
    #[texture(102, visibility(fragment))]
    #[sampler(103, visibility(fragment))]
    clean: Option<Handle<Image>>,
    #[texture(104, visibility(fragment))]
    cracked: Option<Handle<Image>>,
    #[texture(105, visibility(fragment))]
    specular: Option<Handle<Image>>,
    #[texture(106, visibility(fragment))]
    dust: Option<Handle<Image>>,
    #[texture(107, dimension = "cube", visibility(fragment))]
    #[sampler(108, visibility(fragment))]
    cube: Option<Handle<Image>>,
    #[texture(109, visibility(fragment))]
    display: Option<Handle<Image>>,
}

impl SharedSlot for Pane {
    const SLOT: u32 = 101;
}

pub(crate) type Material = ExtendedMaterial<StandardMaterial, Shared<Pane>>;

#[derive(Component, Clone)]
pub(crate) struct Variants {
    clean: Handle<Material>,
    cracked: Option<Handle<Material>>,
}

impl Variants {
    pub(crate) fn prepare(
        cockpit: Option<&super::Cockpit>,
        role: &str,
        base: &StandardMaterial,
        images: &mut Assets<Image>,
        materials: &mut Assets<Material>,
    ) -> Self {
        let authored = cockpit.and_then(|cockpit| cockpit.panes.upload(role, images));
        let use_crack = authored.is_some();
        let source = authored.unwrap_or_default();
        let mut make = |pane| materials.add(Material {
            base: base.clone(), extension: Shared::new(pane, super::surface::LIGHT),
        });
        let clean = make(source.clone());
        let cracked = use_crack.then(|| {
            let mut cracked = source;
            cracked.controls.cracked = 1;
            make(cracked)
        });
        Self { clean, cracked }
    }

    pub(crate) fn attach(&self, entity: &mut EntityCommands<'_>) {
        entity.insert((MeshMaterial3d(self.clean.clone()), self.clone()));
    }
}

fn select_cracked(
    damage: Option<Res<crate::damage_parts::DamageParts>>,
    mut panes: Query<(&Variants, Option<&super::Slots>, &mut MeshMaterial3d<Material>)>,
) {
    let cracked = damage.map_or([false; 6], |damage| damage.cracked_windows(0));
    for (variants, slots, mut material) in &mut panes {
        let cracked_here = slots.is_some_and(|slots| slots.panes().any(|slot| cracked[slot]));
        let handle = variants.cracked.as_ref().filter(|_| cracked_here).unwrap_or(&variants.clean);
        if &material.0 != handle {
            material.0 = handle.clone();
        }
    }
}

impl MaterialExtension for Pane {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

pub(crate) fn install(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        SHADER.id(),
        Shader::from_wgsl(include_str!("windscreen.wgsl"), "grid_windscreen.wgsl"),
    )?;
    let mut buffers = app.world_mut().resource_mut::<Assets<ShaderBuffer>>();
    if buffers.get(&super::surface::LIGHT).is_none() {
        buffers.insert(super::surface::LIGHT.id(), shared_uniform::buffer(&super::surface::Light::default()))?;
    }
    crate::car_reflection_overlay::lamp_linear_trial::encoded_lamp_owner::install_windscreens(app)?;
    app.add_plugins(MaterialPlugin::<Material>::default())
        .add_systems(Update, select_cracked.after(crate::damage_parts::Presented));
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn the_panes_take_the_tuned_highlight() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        for car in ["sup", "bmw", "cor"] {
            let bytes = grid_formats::game_fs::read(root.join(format!("interiors/{car}/int_{car}.pssg"))).unwrap();
            let tree = grid_formats::pssg::read_tree(&bytes).unwrap();
            let panes = super::Prepared::read(&tree, &root).unwrap().panes;
            assert!(!panes.is_empty(), "{car}");
            for (name, pane) in &panes {
                assert_eq!((pane.controls.phong.w, pane.controls.environment.w), (25.1, 1.), "{car} {name}");
            }
        }
    }
}
