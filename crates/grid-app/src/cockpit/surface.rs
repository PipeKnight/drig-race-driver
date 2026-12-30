//! Forward colour for the `interior.fx`, `interior_nozclear.fx` and
//! `interior_alpha.fx` variants: the normal-mapped surfaces and the instrument
//! faces (`int_di_sp_em_en_am`, `int_sp_em_en`, picked by the bound maps at
//! 0x61AC00), and `interior_netting.fx`. Other cockpit programs retain their
//! own materials.
use crate::{
    car_reflection_overlay::{SourceFinishLight, Tuning, finish_light_at},
    effective_lighting, exterior_driver::body,
    timeline_lighting::shared_uniform::{self, Shared, SharedSlot},
    track_surface,
    vertex_basis::directions,
};
use bevy::{
    asset::{RenderAssetUsages, uuid_handle},
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{
        ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
        MaterialPlugin,
    },
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, Extent3d, RenderPipelineDescriptor, ShaderType,
            SpecializedMeshPipelineError, TextureDimension, TextureFormat, TextureViewDescriptor,
            TextureViewDimension,
        },
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};
use grid_formats::{
    material, osd, pssg, texture, track_environment::Lighting, track_lighting::Sun,
};
use grid_tools::{environment::Environment, route::Route, time_of_day::Mode};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    path::Path,
};

pub(crate) const SHADER: Handle<Shader> = uuid_handle!("e61e650e-3724-45ee-a750-1f5f75bbe1c4");
/// One light uniform shared by every cockpit surface, so a time-of-day step
/// rewrites one buffer instead of re-preparing every material (F1183).
pub(crate) const LIGHT: Handle<ShaderBuffer> = uuid_handle!("8c3d7a41-6e2b-4f95-a0d8-17b4c9e2f356");

#[derive(Clone, Copy, PartialEq, ShaderType)]
struct Inputs {
    phong: Vec4,
    fresnel_ao: Vec4,
    environment: Vec4,
    /// EmissiveColour x EmissiveFactor, and the live EmissiveMapScale.
    emission: Vec4,
    /// ScrollU moves every map of an instrument face.
    scroll: Vec4,
}

#[derive(Clone, Copy, Default, PartialEq, ShaderType)]
pub(crate) struct Light {
    sun: Vec4,
    back: Vec4,
    ambient: Vec4,
    sun_direction: Vec4,
    specular: Vec4,
    specular_direction: Vec4,
}

#[derive(Clone, Debug)]
struct Surface {
    face: Face,
    /// Diffuse, normal (a face: emission), specular, occlusion.
    maps: [Option<Vec<u8>>; 4],
    cube: Option<Vec<u8>>,
    phong: Vec4,
    fresnel_ao: Vec4,
    environment: Vec3,
    emission: Vec4,
}

/// Which program a material draws with; also its pipeline key.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Face {
    /// Normal and occlusion maps: `int_di_nm_sp_oc_am`, `..._en_am`.
    Mapped,
    /// An instrument face, without a tangent basis. `blend`: interior_alpha.fx,
    /// which blends and still writes depth.
    Dial { blend: bool },
    /// interior_netting.fx: a window net, lit from both sides, with holes.
    Net,
}

/// Colour and amount of the net's dust layer. The game sets `DustColour` and
/// `_DustAmount` only for the panes (0x9FE020), never for the net, so its
/// program reads what an earlier draw left in the registers: the white of a
/// `PhongColour` [I]. The amount fits a recording of the original: with 1 the
/// net is 13.6 of 255 on average, there 15, without the layer 5.
const NET_DUST: Vec4 = Vec4::ONE;

impl From<&SurfaceExtension> for Face {
    fn from(value: &SurfaceExtension) -> Self {
        value.face
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Prepared {
    surfaces: BTreeMap<String, Surface>,
    maps: BTreeMap<Vec<u8>, Vec<u8>>,
    cubes: BTreeMap<Vec<u8>, Image>,
}

impl Prepared {
    pub(super) fn read(tree: &pssg::Tree<'_>, root: &Path) -> Result<Self, Box<dyn Error>> {
        let tuning = Tuning::read(root)?;
        let mut bindings = BTreeMap::<_, BTreeMap<_, _>>::new();
        for binding in material::read_texture_bindings(tree)? {
            if binding.container.is_none() {
                bindings
                    .entry(binding.shader)
                    .or_default()
                    .insert(binding.sampler, binding.texture);
            }
        }
        let mut surfaces = BTreeMap::new();
        let mut needed = BTreeSet::new();
        let mut needed_cubes = BTreeSet::new();
        for saved in material::read_constants(tree)? {
            let Some(kind) = super::kind(saved.group) else { continue };
            let (blend, net) = match kind {
                "" | super::WORLD => (false, false),
                "alpha/" => (true, false),
                super::NET => (false, true),
                _ => continue,
            };
            let Some(maps) = bindings.get(saved.shader) else {
                continue;
            };
            let map = |name: &[u8]| maps.get(name).copied();
            let [diffuse, normal, specular, occlusion, emissive] = [
                "TDiffuseAlphaMap",
                "TNormalMap",
                "TSpecularMap",
                "TOcclusionMap",
                "TEmissiveMap",
            ]
            .map(|name| map(name.as_bytes()));
            // The dials without an emissive map take the normal-mapped program
            // with no normal map bound in the original; the port keeps their
            // own normal [I].
            let (face, maps) = match (diffuse, normal, specular, occlusion, emissive) {
                (Some(_), ..) if net => (Face::Net, [diffuse, None, map(b"TDustMap"), None]),
                (Some(_), Some(_), Some(_), Some(_), None) => {
                    (Face::Mapped, [diffuse, normal, specular, occlusion])
                }
                // Leather and plastic of two cabins: without a specular map
                // the program reflects nothing. Their own normal as above.
                (Some(_), None, _, Some(_), None) => (Face::Mapped, [diffuse, None, specular, occlusion]),
                (Some(_), None, _, None, _) | (None, None, _, None, Some(_)) => {
                    (Face::Dial { blend }, [diffuse, emissive, specular, None])
                }
                _ => continue,
            };
            let cube = map(b"TICEnvironmentMap");
            let maps_ambient = map(b"TICAmbientCubeMap").is_some();
            let scalar = |name: &[u8]| saved.values.get(name).and_then(|v| v.first()).copied();
            let rgb = |name: &[u8]| {
                saved.values.get(name).and_then(|v| match v.as_slice() {
                    [r, g, b, ..] => Some(Vec3::new(*r, *g, *b)),
                    _ => None,
                })
            };
            let name = String::from_utf8_lossy(saved.shader);
            let controls = if let Some(record) = tuning.record(&name) {
                let [phong, _, _, _, _, ao, power, min, max] = record;
                Some((phong, Vec4::new(min, max, power, ao)))
            } else {
                scalar(b"PhongPower").zip(
                    scalar(b"FresnelMin")
                        .zip(scalar(b"FresnelMax"))
                        .zip(scalar(b"FresnelPower").zip(scalar(b"OcclusionMapScale")))
                        .map(|((min, max), (power, ao))| Vec4::new(min, max, power, ao)),
                )
            };
            // The net's program reads none of them, but a dust layer.
            let (controls, phong) = if net {
                let amount = if maps[2].is_some() { NET_DUST.w } else { 0. };
                (Some((1., Vec4::new(amount, 0., 0., 0.))), Some(NET_DUST.truncate()))
            } else {
                (controls, rgb(b"PhongColour"))
            };
            let (Some((power, mut fresnel_ao)), Some(phong)) = (controls, phong) else {
                continue;
            };
            if diffuse.is_none() && !maps_ambient {
                fresnel_ao.x = fresnel_ao.y; // int_sp_em_en reads FresnelMax only
            }
            let environment = rgb(b"EnvironmentColour").unwrap_or(Vec3::ZERO);
            let emission = rgb(b"EmissiveColour").unwrap_or(Vec3::ONE) * crate::dash::EMISSIVE_FACTOR;
            let emission = emission.extend(emissive.and_then(|_| scalar(b"EmissiveMapScale")).unwrap_or(0.));
            needed.extend(maps.into_iter().flatten());
            needed_cubes.extend(cube);
            surfaces.insert(
                format!("car0/interior/{kind}{name}"),
                Surface {
                    face,
                    maps: maps.map(|m| m.map(<[u8]>::to_vec)),
                    cube: cube.map(<[u8]>::to_vec),
                    phong: phong.extend(power),
                    fresnel_ao,
                    environment,
                    emission,
                },
            );
        }
        let names = needed.into_iter().collect::<Vec<_>>();
        let maps = texture::read_named(tree, &names)?
            .into_iter()
            .map(|t| (t.id.to_vec(), t.validated_dds().0))
            .collect();
        let cubes = osd::read_cubemaps(tree)?
            .iter()
            .filter(|c| needed_cubes.contains(c.id.as_bytes()))
            .map(|c| {
                let mut image = crate::osd_scene::cube(c);
                image.texture_descriptor.format = TextureFormat::Rgba8Unorm;
                (c.id.as_bytes().to_vec(), image)
            })
            .collect();
        Ok(Self {
            surfaces,
            maps,
            cubes,
        })
    }

    /// Whether a material key draws with one of the ported programs, and as a
    /// face. A shipped-data check.
    #[cfg(test)]
    pub(crate) fn face(&self, material: &str) -> Option<Face> {
        let surface = self.surfaces.get(material)?;
        let loaded = surface.maps.iter().flatten().all(|key| self.maps.contains_key(key))
            && surface.cube.iter().all(|key| self.cubes.contains_key(key));
        loaded.then_some(surface.face)
    }

    pub(super) fn add_basis(
        &self,
        material: &str,
        source: &grid_formats::mesh::Mesh<'_>,
        mesh: &mut Mesh,
    ) {
        if self.surfaces.get(material).is_some_and(|s| s.face == Face::Mapped)
            && !source.tangents.is_empty()
            && !source.binormals.is_empty()
        {
            mesh.insert_attribute(track_surface::SOURCE_TANGENT, directions(&source.tangents));
            mesh.insert_attribute(track_surface::SOURCE_BINORMAL, directions(&source.binormals));
        }
    }
}

#[derive(Resource)]
pub(crate) struct Scene {
    pub(crate) current: Light,
    ambient_shadow: f32,
    shadow_strength: f32,
    fixed_ao: f32,
}

impl Scene {
    fn new(raw: &Lighting, mode: Mode) -> Option<Self> {
        let (packed, effective) = effective_lighting::PackedLighting::from_static(raw)
            .ok()?
            .resolve(mode, None, 0.)
            .ok()?;
        let specular = effective_lighting::SpecularColour::from_static(raw).ok()?;
        let direction = |[height_degrees, rotation_degrees]: [f32; 2]| {
            Sun {
                height_degrees,
                rotation_degrees,
            }
            .direction_to_light()
        };
        let sun = direction(raw.sun()?);
        let specular_sun = if specular.linked() {
            sun
        } else {
            direction([
                raw.scalar("spec_heightangle")?,
                raw.scalar("spec_rotationangle")?,
            ])
        };
        let ambient_shadow = raw.rgb("interior_ambient_shadow").unwrap_or([0.; 3])[0];
        let shadow_strength = raw.scalar("shadow_strength").unwrap_or(1.).clamp(0., 1.);
        let fixed_ao = raw.scalar("fixedao_scale").unwrap_or(1.);
        Some(Self {
            current: Self::light(
                effective,
                sun,
                specular.rgb(packed.families[0]),
                specular_sun,
                ambient_shadow,
                shadow_strength,
                fixed_ao,
            ),
            ambient_shadow,
            shadow_strength,
            fixed_ao,
        })
    }

    fn light(
        effective: effective_lighting::EffectiveLighting,
        sun: [f32; 3],
        specular: [f32; 3],
        specular_sun: [f32; 3],
        ambient_shadow: f32,
        shadow_strength: f32,
        fixed_ao: f32,
    ) -> Light {
        Light {
            sun: Vec3::from_array(effective.sun).extend(shadow_strength),
            // w: ambientOcclusionScales.w, the instrument faces' fill.
            back: Vec3::from_array(effective.back).extend(fixed_ao),
            ambient: Vec3::from_array(effective.ambient).extend(ambient_shadow),
            sun_direction: Vec3::from_array(sun).extend(0.),
            specular: Vec3::from_array(specular).extend(0.),
            specular_direction: Vec3::from_array(specular_sun).extend(0.),
        }
    }

    fn at(&mut self, clock: &crate::timeline_lighting::TimelineLighting, t: f64) {
        let Ok((effective, lights)) = clock.sample(t) else {
            return;
        };
        let Some(sun) = lights.sun_direction.map(|v| v.direction_to_light()) else {
            return;
        };
        let specular_sun = lights
            .phong_direction
            .map_or(sun, |v| v.direction_to_light());
        self.current = Self::light(
            effective,
            sun,
            lights.material_specular_colour,
            specular_sun,
            self.ambient_shadow,
            clock.decal_shadow_strength(t, self.shadow_strength),
            clock.fixed_ao(t, self.fixed_ao),
        );
    }
}

#[derive(Asset, AsBindGroup, TypePath, Clone)]
#[bind_group_data(Face)]
pub(crate) struct SurfaceExtension {
    face: Face,
    #[uniform(100)]
    inputs: Inputs,
    #[uniform(101)]
    light: Light,
    #[texture(102, visibility(fragment))]
    #[sampler(103, visibility(fragment))]
    diffuse: Handle<Image>,
    #[texture(104, visibility(fragment))]
    normal: Handle<Image>,
    #[texture(105, visibility(fragment))]
    specular: Handle<Image>,
    #[texture(106, visibility(fragment))]
    occlusion: Handle<Image>,
    #[texture(107, dimension = "cube", visibility(fragment))]
    #[sampler(108, visibility(fragment))]
    cube: Handle<Image>,
    #[texture(109, sample_type = "depth", visibility(fragment))]
    shell_depth: Handle<Image>,
}

impl SharedSlot for SurfaceExtension {
    const SLOT: u32 = 101;
}

pub(crate) type Material = ExtendedMaterial<StandardMaterial, Shared<SurfaceExtension>>;

impl MaterialExtension for SurfaceExtension {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn specialize(
        _: &MaterialExtensionPipeline,
        pipeline: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if pipeline.vertex.shader == SHADER {
            let mut attributes = vec![
                Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
                Mesh::ATTRIBUTE_NORMAL.at_shader_location(1),
                Mesh::ATTRIBUTE_UV_0.at_shader_location(2),
            ];
            match key.bind_group_data {
                Face::Mapped => {
                    attributes.push(track_surface::SOURCE_TANGENT.at_shader_location(8));
                    attributes.push(track_surface::SOURCE_BINORMAL.at_shader_location(9));
                    pipeline.label = Some("grid opaque cockpit".into());
                }
                Face::Dial { blend } => {
                    pipeline.vertex.shader_defs.push("GRID_COCKPIT_DIAL".into());
                    if let Some(fragment) = &mut pipeline.fragment {
                        fragment.shader_defs.push("GRID_COCKPIT_DIAL".into());
                    }
                    if blend && let Some(depth) = &mut pipeline.depth_stencil {
                        depth.depth_write_enabled = Some(true);
                        depth.bias.constant = 0; // the material's bias only sorts
                    }
                    pipeline.label = Some("grid cockpit dial".into());
                }
                Face::Net => {
                    pipeline.vertex.shader_defs.push("GRID_COCKPIT_DIAL".into());
                    if let Some(fragment) = &mut pipeline.fragment {
                        fragment.shader_defs.extend(["GRID_COCKPIT_DIAL".into(), "GRID_COCKPIT_NET".into()]);
                    }
                    pipeline.label = Some("grid cockpit net".into());
                }
            }
            pipeline.vertex.buffers = vec![layout.0.get_layout(&attributes)?];
        }
        Ok(())
    }
}

impl SurfaceExtension {
    /// The backlight's EmissiveMapScale (0x9FE6A0).
    pub(crate) fn set_emission_scale(&mut self, scale: f32) {
        self.inputs.emission.w = scale;
    }

    /// An indicator light's ScrollU (0x99DC90).
    pub(crate) fn set_scroll(&mut self, u: f32) {
        self.inputs.scroll.x = u;
    }

    /// A digital readout replaces a face's emissive map.
    pub(crate) fn set_emissive_map(&mut self, map: Handle<Image>) {
        if matches!(self.face, Face::Dial { .. }) {
            self.normal = map;
        }
    }
}

/// A prepared material, and whether its meshes need the source tangents.
pub(crate) struct Drawn {
    pub(crate) material: Handle<Material>,
    pub(crate) basis: bool,
}

pub(crate) fn black_cube() -> Image {
    let mut image = Image::new_fill(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 6,
        },
        TextureDimension::D2,
        &[0; 4],
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    image.sampler = ImageSampler::linear();
    image
}

pub(crate) fn prepare(
    cockpit: &super::Cockpit,
    scene: &Scene,
    images: &mut Assets<Image>,
    materials: &mut Assets<Material>,
) -> BTreeMap<String, Drawn> {
    let Prepared {
        surfaces,
        maps,
        cubes,
    } = &cockpit.surface;
    let mut uploaded = BTreeMap::new();
    let mut uploaded_cubes = BTreeMap::new();
    let mut result = BTreeMap::new();
    let mut unbound_cube = None;
    // Reads as an unbound D3D9 texture: opaque black.
    let unbound = images.add(Image::new_fill(
        Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        TextureDimension::D2,
        &[0, 0, 0, 255],
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    ));
    // The normal of a surface without a normal map: its own.
    let flat = images.add(Image::new_fill(
        Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        TextureDimension::D2,
        &[128, 128, 255, 255],
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    ));
    for (name, surface) in surfaces {
        let mut map = |key: Option<&Vec<u8>>| -> Option<Handle<Image>> {
            let Some(key) = key else {
                return Some(unbound.clone());
            };
            if let Some(handle) = uploaded.get(key.as_slice()) {
                return Some(Handle::clone(handle));
            }
            let mut sampler = ImageSamplerDescriptor::linear();
            sampler.set_address_mode(ImageAddressMode::Repeat);
            let image = crate::texture_upload::image_linear(
                maps.get(key.as_slice())?,
                ImageSampler::Descriptor(sampler),
                RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
            )
            .ok()?;
            let handle = images.add(image);
            uploaded.insert(key.to_vec(), handle.clone());
            Some(handle)
        };
        let [Some(diffuse), Some(normal), Some(specular), Some(occlusion)] =
            surface.maps.each_ref().map(|key| map(key.as_ref()))
        else {
            continue;
        };
        let normal = if surface.face == Face::Mapped && surface.maps[1].is_none() { flat.clone() } else { normal };
        let cube = match &surface.cube {
            Some(key) => {
                let Some(image) = cubes.get(key) else {
                    continue;
                };
                uploaded_cubes
                    .entry(key.as_slice())
                    .or_insert_with(|| images.add(image.clone()))
                    .clone()
            }
            None => unbound_cube
                .get_or_insert_with(|| images.add(black_cube()))
                .clone(),
        };
        let blend = surface.face == Face::Dial { blend: true };
        let handle = materials.add(Material {
            base: StandardMaterial {
                opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
                alpha_mode: match surface.face {
                    Face::Net => AlphaMode::Mask(super::NET_ALPHA),
                    _ if blend => AlphaMode::Blend,
                    _ => AlphaMode::Opaque,
                },
                // The depth and shadow passes cut the net's holes from it.
                base_color_texture: (surface.face == Face::Net).then(|| diffuse.clone()),
                // Before the readouts over the face and everything outside.
                depth_bias: if blend { -1000. } else { 0. },
                ..default()
            },
            extension: Shared::new(SurfaceExtension {
                face: surface.face,
                inputs: Inputs {
                    phong: surface.phong,
                    fresnel_ao: surface.fresnel_ao,
                    environment: surface.environment.extend(if surface.cube.is_some() {
                        1.
                    } else {
                        0.
                    }),
                    emission: surface.emission,
                    scroll: Vec4::ZERO,
                },
                light: scene.current,
                diffuse,
                normal,
                specular,
                occlusion,
                cube,
                shell_depth: crate::cockpit::ownership::SHELL_DEPTH,
            }, LIGHT),
        });
        result.insert(name.clone(), Drawn { material: handle, basis: surface.face == Face::Mapped });
    }
    println!(
        "cockpit_surface admitted={} prepared={}",
        surfaces.len(),
        result.len()
    );
    result
}

fn update(
    timeline: Res<crate::timeline_lighting::TimelineLighting>,
    event: Option<Res<crate::le_mans_event::LeMansEvent>>,
    mut scene: ResMut<Scene>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut previous: Local<Option<f64>>,
    driver: Option<ResMut<body::Scene>>,
) {
    let t = event
        .as_ref()
        .map_or_else(crate::sky::static_start, |event| event.time_of_day);
    if *previous == Some(t) {
        return;
    }
    *previous = Some(t);
    scene.at(&timeline, t);
    if let Some(mut driver) = driver.filter(|scene| !scene.exterior)
        && let Some(light) = finish_light_at(&timeline, t)
    {
        driver.follow(light, &timeline, t);
    }
    shared_uniform::set(&mut buffers, &LIGHT, &scene.current);
}

pub(crate) fn install(app: &mut App, root: &Path, route: &Route) -> Result<(), Box<dyn Error>> {
    let environment = Environment::for_route(root, route)?;
    let mode = match environment.mode() {
        Mode::Timeline => Mode::None,
        mode => mode,
    };
    let raw = &environment.lighting;
    let mut scene = Scene::new(raw, mode).ok_or("opaque cockpit lighting unavailable")?;
    // The cockpit driver uses the source light even in the launcher profile
    // without track grading or the exterior vehicle-reflection path.
    let fog = grid_formats::track_lighting::Fog::from_lighting(raw).ok();
    let mut driver = SourceFinishLight::from_static(raw, mode).ok()
        .and_then(|light| body::Scene::new(raw, light, fog, false));
    if let Some(timeline) = app
        .world()
        .get_resource::<crate::timeline_lighting::TimelineLighting>()
    {
        let time = crate::sky::static_start();
        scene.at(timeline, time);
        if let Some(driver) = &mut driver
            && let Some(light) = finish_light_at(timeline, time)
        {
            driver.follow(light, timeline, time);
        }
        app.add_systems(Update, update.after(crate::le_mans_event::tick));
    }
    if let Some(driver) = driver {
        app.insert_resource(driver);
    }
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        SHADER.id(),
        Shader::from_wgsl(include_str!("surface.wgsl"), "grid_opaque_cockpit.wgsl"),
    )?;
    app.world_mut()
        .resource_mut::<Assets<ShaderBuffer>>()
        .insert(LIGHT.id(), shared_uniform::buffer(&scene.current))?;
    super::lining::install(app)?;
    crate::dash::lcd::install(app)?;
    crate::dash::meter::install(app);
    app.add_plugins(MaterialPlugin::<Material>::default())
        .insert_resource(scene);
    Ok(())
}
