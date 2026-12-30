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
    mesh::MeshVertexBufferLayoutRef,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
        },
        renderer::RenderDevice,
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
#[bind_group_data(WetBindings)]
pub(crate) struct DecalLight {
    load_contact: bool,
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
    #[texture(108, visibility(fragment))]
    #[sampler(109, visibility(fragment))]
    planar: Option<Handle<Image>>,
    #[uniform(110)]
    planar_terms: Vec4,
    #[texture(111, visibility(fragment))]
    #[sampler(112, visibility(fragment))]
    screen_ao: Option<Handle<Image>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct WetBindings(bool, bool);

impl DecalLight {
    pub(crate) fn samples_target(&self, changed: impl Fn(&Handle<Image>) -> bool) -> bool {
        self.planar.as_ref().is_some_and(&changed) || self.screen_ao.as_ref().is_some_and(changed)
    }
}

impl From<&DecalLight> for WetBindings {
    fn from(light: &DecalLight) -> Self {
        Self(light.planar.is_some() || light.screen_ao.is_some(), light.load_contact)
    }
}

impl SharedSlot for DecalLight {
    const SLOT: u32 = 100;

    fn last_binding(device: &RenderDevice) -> u32 {
        if device.limits().max_bindings_per_bind_group > 112
            && track_surface::fragment_maps_supported(device, 5, 5)
        {
            112
        } else if device.limits().max_bindings_per_bind_group > 111
            && track_surface::fragment_maps_supported(device, 5, 4)
        {
            111
        } else {
            107
        }
    }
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
        if key.bind_group_data.0 {
            fragment.shader_defs.push("GRID_DECAL_WET".into());
            if key.bind_group_data.1 {
                fragment.shader_defs.push("GRID_LOAD_CONTACT".into());
            }
        }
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
    reflective: bool,
}

#[derive(Resource)]
struct Prepared {
    common: Light,
    default_fog: track_lighting::Fog,
    shadow_strength: f32,
    materials: BTreeMap<String, Definition>,
    images: BTreeMap<TextureKey, Handle<Image>>,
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

type DecalInputs = (BTreeMap<String, Definition>, BTreeMap<TextureKey, (Vec<u8>, track_surface::TrackFilter)>);

fn prepare_inputs(root: &Path, route: &Route, land: bool) -> Result<DecalInputs, Box<dyn Error>> {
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
            // Both families sample vehicle contact after lighting and before fog.
            // Only decal_reflective also samples the filtered road reflection.
            if !super::has_colour_pass(instance.group) {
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
                // The lamps' share: `decal_catseyes` multiplies it by its power.
                if instance.group == b"decal_catseyes.fx" { scalar(b"CatseyesPower")? } else { 1. },
            );
            required.extend(keys.iter().cloned());
            definitions.insert(
                format!("{scope}{}", std::str::from_utf8(instance.shader)?),
                Definition {
                    maps: keys,
                    fresnel,
                    reflective: instance.group == b"decal_reflective.fx",
                },
            );
        }
    }

    let mut textures = BTreeMap::new();
    for (_, name, bytes) in &packages {
        let tree = pssg::read_tree(bytes)?;
        let filters = track_surface::TrackFilter::read(&tree)?;
        for tex in texture::read_textures(&tree)? {
            let key = (name.clone(), std::str::from_utf8(tex.id)?.to_owned());
            if required.contains(&key) {
                textures.insert(key, (tex.validated_dds().0, filters[tex.id]));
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

#[cfg(test)]
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn reflective_markings_resolve_from_both_track_and_route_packages() {
    let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
    for route in [
        "tracks/japan/shibuya/route_0",
        "tracks/japan/shibuya/route_7",
    ] {
        let route = Route::new(route).unwrap();
        let (materials, textures) = prepare_inputs(&root, &route, false).unwrap();
        assert_eq!(materials.len(), 5);
        assert_eq!(textures.len(), 12);
        assert_eq!(
            materials["shi_01_decals_03"].maps,
            materials["route/shi_01_decals_03"].maps
        );
        let maps = &materials["shi_01_decals_03"].maps;
        assert_eq!(maps.each_ref().map(|key| textures[key].1.anisotropy), [4, 2, 1]);
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn ordinary_markings_keep_the_owning_textures_filters() {
    use bevy::image::{ImageAddressMode, ImageSampler};
    let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
    for (route, name, aniso, u) in [
        ("tracks/europe/le_mans/route_0", "lem_decals_01", [6, 6, 6], ImageAddressMode::ClampToEdge),
        ("tracks/europe/milan/route_0", "decals_a", [8, 4, 2], ImageAddressMode::Repeat),
        ("tracks/europe/milan/route_0", "decals_b", [4, 2, 1], ImageAddressMode::Repeat),
    ] {
        let route = Route::new(route).unwrap();
        let (materials, textures) = prepare_inputs(&root, &route, false).unwrap();
        for (key, expected) in materials[name].maps.iter().zip(aniso) {
            let ImageSampler::Descriptor(s) = textures[key].1.sampler() else { panic!() };
            assert_eq!(s.anisotropy_clamp, expected);
            assert_eq!(s.address_mode_u, u);
            assert_eq!(s.address_mode_v, ImageAddressMode::Repeat);
        }
    }
}

/// All of Haruna's markings are `decal_catseyes`: twice the lamps'
/// light. The ordinary programs take it once.
#[cfg(test)]
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn cats_eye_markings_carry_their_lamp_gain() {
    let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
    for (route, name, gain) in [
        ("tracks/japan/haruna/route_1", "haruna_decals_01", 2.),
        ("tracks/europe/le_mans/route_0", "lem_decals_01", 1.),
    ] {
        let (materials, _) = prepare_inputs(&root, &Route::new(route).unwrap(), false).unwrap();
        assert_eq!(materials[name].fresnel.w, gain, "{name}");
    }
}

// A static camera and a race at the same hour must upload the same light,
// including the shadow multiplier in sun.w. Only missing keys use the preset.
fn clock_light(
    clock: &timeline_lighting::TimelineLighting,
    time: f64,
    default_fog: track_lighting::Fog,
    default_shadow: f32,
    ao: f32,
) -> Result<Light, &'static str> {
    let (rgb, sample) = clock.sample(time)?;
    let sun = sample.sun_direction.ok_or("source decal sun missing")?;
    let direction = sun.direction_to_light();
    let specular_direction = sample
        .phong_direction
        .map_or(direction, |specular| specular.direction_to_light());
    let fog = clock.fog(time).unwrap_or(default_fog);
    let shadow_strength = clock.decal_shadow_strength(time, default_shadow);
    Ok(Light {
        sun: Vec3::from_array(rgb.sun).extend(shadow_strength),
        back: Vec3::from_array(rgb.back).extend(0.),
        ambient: Vec3::from_array(rgb.ambient).extend(ao),
        direction: Vec3::from_array(direction).extend(fog.density_cap),
        specular: Vec3::from_array(sample.material_specular_colour).extend(0.),
        specular_direction: Vec3::from_array(specular_direction).extend(0.),
        fog_scale: (Vec3::from_array(fog.colour) * fog.brightness).extend(fog.distance),
    })
}

#[cfg(test)]
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn decal_clock_uses_authored_shadow_and_preserves_ao() {
    use grid_tools::time_of_day::Timeline;
    let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
    let route = Route::new("tracks/europe/le_mans/route_0").unwrap();
    let env = Environment::for_route(&root, &route).unwrap();
    let mut keys = Timeline::load(&root, &route).unwrap().unwrap();
    let fog = track_lighting::Fog::from_lighting(&env.lighting).unwrap();
    let sample = |timeline, t| {
        let clock = timeline_lighting::TimelineLighting::new(&env.lighting, timeline, 1000.).unwrap();
        clock_light(&clock, t, fog, 0.75, 0.5).unwrap()
    };
    let night = sample(keys.clone(), 0.);
    let day = sample(keys.clone(), 15. / 24.);
    assert_eq!(night.sun.w, 0.);
    assert!((day.sun.w - 0.81176).abs() < 1e-5);
    assert_ne!(night.sun.truncate(), day.sun.truncate());
    keys.curves.remove("shadow_strength");
    let fallback = sample(keys, 0.);
    assert_eq!(fallback.sun.w, 0.75);
    assert_eq!(fallback.sun.truncate(), night.sun.truncate());
    assert_eq!([night.ambient.w, day.ambient.w, fallback.ambient.w], [0.5; 3]);
}

pub(crate) fn install(
    app: &mut App,
    root: &Path,
    route: &Route,
    settings: &crate::graphics::Settings,
    land: bool,
) -> Result<(), Box<dyn Error>> {
    let (materials, decoded) = prepare_inputs(root, route, land)?;
    if materials.is_empty() {
        println!("source_decal_light prepared_materials=0");
        return Ok(());
    }
    if materials.values().any(|material| material.reflective) {
        track_surface::install_reflection(app, root, route, settings)?;
    } else if track_surface::reflective_enabled(settings)
        && app.get_sub_app(bevy::render::RenderApp).is_some()
    {
        // RenderPlugin publishes the device in finish. Check its limits in
        // attach, at the same time as the reflective marking bindings.
        crate::ground_ao::install_mask(app)?;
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
    let ao = terms.scalar("sao_scale").unwrap_or(0.9);
    let common = if env.mode() == Mode::Timeline {
        let clock = app
            .world()
            .get_resource::<timeline_lighting::TimelineLighting>()
            .ok_or("source decal requires the authored route clock")?;
        clock_light(clock, time, default_fog, defaults, ao)?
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
        let specular = authored.rgb(packed.families[0]);
        let fog = default_fog;
        Light {
            sun: Vec3::from_array(rgb.sun).extend(defaults),
            back: Vec3::from_array(rgb.back).extend(0.),
            ambient: Vec3::from_array(rgb.ambient).extend(ao),
            direction: Vec3::from_array(direction).extend(fog.density_cap),
            fog_scale: (Vec3::from_array(fog.colour) * fog.brightness).extend(fog.distance),
            specular: Vec3::from_array(specular).extend(0.),
            specular_direction: Vec3::from_array(specular_direction).extend(0.),
        }
    };
    let mut sampled = BTreeMap::new();
    {
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        for (key, (bytes, filter)) in decoded {
            let image = texture_upload::image_linear(
                &bytes,
                filter.sampler(),
                RenderAssetUsages::default(),
            )?;
            sampled.insert(key, images.add(image));
        }
    }
    track_surface::register_basis(app)?;
    let shader = crate::night_lights::receiver_shader(
        app,
        concat!(include_str!("source_light.wgsl"), "\n", include_str!("../road_day.wgsl")),
        "grid_source_decal_light.wgsl",
    )?;
    app.world_mut().resource_mut::<Assets<Shader>>().insert(SHADER.id(), shader)?;
    println!(
        "source_decal_light prepared_materials={} textures={}",
        materials.len(),
        sampled.len()
    );
    app.world_mut()
        .resource_mut::<Assets<ShaderBuffer>>()
        .insert(LIGHT.id(), shared_uniform::buffer(&common))?;
    app.insert_resource(Prepared {
        common,
        default_fog,
        shadow_strength: defaults,
        materials,
        images: sampled,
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
    let Ok(light) = clock_light(
        &clock,
        time,
        prepared.default_fog,
        prepared.shadow_strength,
        prepared.common.ambient.w,
    ) else {
        return;
    };
    *last_time = Some(time);
    shared_uniform::set(&mut buffers, &LIGHT, &light);
}

/// The wet-road inputs of `attach`: the device decides whether the wet
/// binding layout is live, then the planar reflection and screen AO mask.
#[derive(bevy::ecs::system::SystemParam)]
struct WetInputs<'w> {
    device: Res<'w, RenderDevice>,
    planar: Option<Res<'w, track_surface::PlanarReflection>>,
    screen_ao: Option<Res<'w, crate::ground_ao::ScreenMask>>,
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
    wet_inputs: WetInputs,
) {
    let WetInputs { device, planar, screen_ao } = wet_inputs;
    let last = DecalLight::last_binding(&device);
    let wet = last >= 111;
    let planar = planar.filter(|_| wet);
    let screen_ao = screen_ao.filter(|_| wet);
    let mut count = 0;
    let mut absent_basis = 0;
    let mut reflective = 0;
    let mut contact = 0;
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
        let reflection = planar
            .as_deref()
            .filter(|map| definition.reflective && map.marking);
        let occlusion = screen_ao.as_deref().filter(|mask| mask.marking);
        let handle = handles.entry((base.id(), &part.0)).or_insert_with(|| {
            let [diffuse, normal, specular] = definition.maps.each_ref().map(|key| prepared.images[key].clone());
            let fresnel = definition.fresnel;
            output.add(DecalMaterial {
                base: base_material.clone(),
                extension: Shared::new(
                    DecalLight {
                        load_contact: last == 111,
                        light: prepared.common,
                        fresnel,
                        diffuse,
                        normal,
                        specular,
                        planar: reflection.map(|map| map.image.clone()),
                        planar_terms: Vec4::new(
                            reflection.map_or(0., |map| map.scales.y),
                            f32::from(reflection.is_some()),
                            f32::from(occlusion.is_some()),
                            0.,
                        ),
                        screen_ao: occlusion.map(|mask| mask.image.clone()),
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
        reflective += usize::from(reflection.is_some());
        contact += usize::from(occlusion.is_some());
    }
    println!(
        "source_decal_light attached_draws={count} missing_basis={absent_basis} planar_receivers={reflective} contact_receivers={contact}"
    );
}
