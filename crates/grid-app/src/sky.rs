//! The route's source sky dome (`sky.pssg`, docs/SKY.md) with an independently
//! authored background shader: `sky.fx` on every track, Le Mans' six-slot
//! `nightsky.fx` blended by the time of day.
use crate::car_reflections::packed_far;
use bevy::{
    asset::{RenderAssetUsages, uuid_handle},
    camera::visibility::NoFrustumCulling,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::{Indices, PrimitiveTopology},
    pbr::{MaterialPipeline, MaterialPipelineKey, MeshPipelineKey},
    prelude::*,
    render::render_resource::{
        AsBindGroup, BlendComponent, BlendFactor, BlendOperation, ColorWrites, RenderPipelineDescriptor,
        SpecializedMeshPipelineError, TextureFormat,
    },
    shader::ShaderRef,
};
use grid_formats::pssg;
use grid_tools::{
    route::Route,
    time_of_day::{self, Mode, Timeline},
};
use std::path::Path;

const SHADER: Handle<Shader> = uuid_handle!("90c5b5ee-1eb2-4cec-8499-b83994cc6df2");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SkyRole {
    SceneSingleMap,
    Working,
    PackedVehicleFar,
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
#[bind_group_data(SkyRole)]
pub(crate) struct SkyMaterial {
    role: SkyRole,
    #[texture(0)]
    #[sampler(1)]
    first: Handle<Image>,
    #[texture(3)]
    #[sampler(4)]
    second: Handle<Image>,
    /// skyScaleAndInvGamma.xy, then the nightsky blend timeOfDay.z.
    #[uniform(2)]
    tone: Vec4,
    #[uniform(5)]
    // X is the authored cube gain; Y selects normalization for the
    // route's display-domain cube instead of the vehicle's HDR radiance.
    // Without a gain (the scene's own sky) Y ends the colour at one.
    cube_radiance: Vec2,
}

impl From<&SkyMaterial> for SkyRole {
    fn from(material: &SkyMaterial) -> Self {
        material.role
    }
}

impl Material for SkyMaterial {
    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &bevy::mesh::MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(fragment) = &mut descriptor.fragment
            && let [Some(target)] = fragment.targets.as_mut_slice()
        {
            match key.bind_group_data {
                SkyRole::PackedVehicleFar if target.format == TextureFormat::Rgba8Unorm => {
                    // This view's alpha is the packed radiance divisor.
                    fragment.shader_defs.push("GRID_PACKED_VEHICLE_FAR_SKY".into());
                    target.blend = None;
                    target.write_mask = ColorWrites::ALL;
                }
                SkyRole::SceneSingleMap
                    if key.mesh_key.contains(MeshPipelineKey::MAIN_PASS_ZERO_ALPHA)
                        && target.format == TextureFormat::Rgba16Float
                        && let Some(blend) = &mut target.blend =>
                {
                    // sky_main writes opaque RGB and clears the scene's independent alpha.
                    blend.alpha = BlendComponent {
                        src_factor: BlendFactor::Zero,
                        dst_factor: BlendFactor::Zero,
                        operation: BlendOperation::Add,
                    };
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    // Bevy sorts view-space Z plus depth_bias ascending: negative draws first.
    // Keep the background ahead of transparent geometry, including depth-writing flashes.
    fn depth_bias(&self) -> f32 {
        -1.0e8
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

#[derive(Component)]
pub(crate) struct SkyDome;

#[derive(Component)]
pub(crate) struct SceneryProbeDome;

/// The sky of the water's cubes: HDRRange above display white, as the
/// original's env pass stores it (water.fx divides by the cube's alpha).
#[derive(Component)]
pub(crate) struct WaterProbeDome;

#[derive(Component)]
struct VehicleProbeDome;

#[derive(Resource)]
pub(crate) struct VehicleProbeSky;

pub(crate) const VEHICLE_SKY_LAYER: usize = 21;

mod main_pass;

/// Sky state at one time of day: slot pair, blend and tone.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    first: usize,
    second: usize,
    blend: f32,
    scale: f32,
    exponent: f32,
    yaw: f32,
}

#[derive(Resource)]
struct SourceSky {
    mesh: Mesh,
    /// Base-level DDS per slot (one, or six for nightsky.fx).
    dds: Vec<Vec<u8>>,
    environment: Option<Image>,
    vehicle_hdr_range: Option<f32>,
    /// Le Mans: the daynight timeline drives slots and tone.
    timeline: Option<Timeline>,
    /// lighting.xml tone; `None` keeps the raw texture (`--sky-tone raw`).
    saved: Option<[f32; 2]>,
    azimuth: f32,
    display_transfer: bool,
    look: Look,
}

impl SourceSky {
    /// The look at day fraction `t` [V 0x95FCE0, 0x9ACE90]: slots from
    /// `skyTime`, tone from `skyScale`/`skygamma` keys over lighting.xml.
    fn look_at(&self, t: f64) -> Look {
        let (first, second, blend) = match (&self.timeline, self.dds.len()) {
            (Some(tl), 6) => tl.value("skyTime", t).map_or((0, 0, 0.), time_of_day::sky_textures),
            _ => (0, 0, 0.),
        };
        let [mut scale, mut exponent] = self.saved.unwrap_or([1., 1.]);
        if let (Some(tl), Some(_)) = (&self.timeline, self.saved) {
            scale = tl.value("skyScale", t).unwrap_or(scale);
            exponent = tl.value("skygamma", t).unwrap_or(exponent);
        }
        let azimuth = self
            .timeline
            .as_ref()
            .and_then(|timeline| timeline.value("rotationangle", t))
            .unwrap_or(self.azimuth);
        Look {
            first,
            second,
            blend,
            scale: scale.clamp(0., 16.),
            exponent: exponent.clamp(0.01, 16.),
            yaw: -(azimuth % 360.).to_radians(),
        }
    }
}

/// The route's own `sky.pssg` (the Haruna night routes ship one), else the
/// track's [I: same order as lighting.xml, grid_tools::environment].
pub fn sky_file(root: &Path, route: &Route) -> String {
    let own = route.file("sky.pssg");
    if grid_formats::game_fs::is_file(root.join(&own)) {
        own
    } else {
        route.track_file("sky.pssg")
    }
}

pub fn install(
    app: &mut App,
    root: &Path,
    route: &Route,
    source_ibl: bool,
    source_tone: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let environment = grid_tools::environment::Environment::for_route(root, route)?;
    let saved = if source_tone {
        let l = &environment.lighting;
        let scale = l.scalar("skyscale").ok_or("lighting skyscale missing")?;
        let exponent = l.scalar("skygamma").ok_or("lighting skygamma missing")?;
        if !(0.0..=16.).contains(&scale) || !(0.01..=16.).contains(&exponent) {
            return Err("sky controls outside supported range".into());
        }
        Some([scale, exponent])
    } else {
        None
    };
    let timeline = match environment.mode() {
        Mode::Timeline => Timeline::load(root, route)?,
        _ => None,
    };
    let file = sky_file(root, route);
    let bytes = super::read(&root.join(&file))?;
    let tree = pssg::read_tree(&bytes)?;
    let sky = grid_formats::sky::read(&tree).map_err(|e| format!("{file}: {e}"))?;
    let dds: Vec<_> = (0..sky.slots.len()).map(|i| sky.texture(i).base_dds()).collect();
    let mut source = SourceSky {
        mesh: Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default()),
        dds,
        environment: None,
        vehicle_hdr_range: environment.lighting.scalar("HDRRange")
            .filter(|range| range.is_finite() && *range > 0.),
        timeline,
        saved,
        azimuth: environment.lighting.scalar("rotationangle").unwrap_or(0.),
        display_transfer: source_tone && crate::dev::var("GRID_SKY_DISPLAY_TRANSFER").as_deref() != Ok("off"),
        look: Look {
            first: 0,
            second: 0,
            blend: 0.,
            scale: 1.,
            exponent: 1.,
            yaw: 0.,
        },
    };
    let start = static_start();
    source.look = source.look_at(start);
    let look = source.look;
    println!(
        "source_sky file={file} slots={} lighting={} tone_source={source_tone} timeline={} start_slots={},{} blend={:.3} scale={} exponent={} space=linear-adaptation original-sampler-space=unverified",
        sky.slots.len(),
        environment.lighting_file,
        source.timeline.is_some(),
        look.first,
        look.second,
        look.blend,
        look.scale,
        look.exponent,
    );
    // The bake takes the start look's first slot; it is not re-baked as the
    // Le Mans day turns.
    source.environment = source_ibl
        .then(|| {
            super::sky_environment::bake(
                &sky.positions,
                &sky.texcoords,
                &sky.indices,
                sky.texture(look.first),
                [look.scale, look.exponent],
            )
        })
        .transpose()?;
    source.mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, sky.positions.clone());
    source.mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, sky.texcoords.clone());
    source.mesh.insert_indices(Indices::U16(sky.indices.clone()));
    let tex = sky.texture(0);
    println!(
        "source_sky vertices={} triangles={} texture={}x{}",
        sky.positions.len(),
        sky.indices.len() / 3,
        tex.width,
        tex.height
    );
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        SHADER.id(),
        Shader::from_wgsl(include_str!("sky.wgsl"), "grid_source_sky.wgsl"),
    )?;
    let animated = source.timeline.is_some();
    app.insert_resource(source)
        .add_plugins(MaterialPlugin::<SkyMaterial>::default())
        .add_systems(Startup, setup)
        .add_systems(PostStartup, setup_environment);
    main_pass::install(app);
    if animated {
        app.add_systems(Update, follow_time_of_day);
    }
    if source_ibl {
        use bevy::{
            pbr::generate,
            render::{Render, RenderApp, RenderSystems},
        };
        app.sub_app_mut(RenderApp).add_systems(
            Render,
            environment_dispatch_ready
                .after(generate::downsampling_system)
                .after(generate::filtering_system)
                .before(RenderSystems::Render),
        );
    }
    Ok(())
}

fn environment_dispatch_ready(
    mut reported: Local<bool>,
    pipelines: Option<Res<bevy::pbr::generate::GeneratorPipelines>>,
    cache: Res<bevy::render::render_resource::PipelineCache>,
    maps: Query<(
        &bevy::pbr::generate::GeneratorBindGroups,
        &bevy::pbr::generate::RenderEnvironmentMap,
    )>,
) {
    if *reported {
        return;
    }
    let Some(pipelines) = pipelines else { return };
    if [
        pipelines.downsample_first,
        pipelines.downsample_second,
        pipelines.copy,
        pipelines.radiance,
        pipelines.irradiance,
    ]
    .iter()
    .any(|&id| cache.get_compute_pipeline(id).is_none())
    {
        return;
    }
    for (_, map) in &maps {
        println!(
            "source_sky_ibl gpu_dispatch_ready=true source_size={} diffuse_size={} specular_mips={} scope=pipelines-and-bind-groups-not-readback",
            map.environment_map.texture_descriptor.size.width,
            map.diffuse_map.texture_descriptor.size.width,
            map.specular_map.texture_descriptor.mip_level_count
        );
        *reported = true;
    }
}

#[expect(clippy::type_complexity)] // Read the primary camera's grade and optional atmosphere together.
fn setup_environment(
    mut commands: Commands,
    source: Res<SourceSky>,
    mut camera: Query<
        (Entity, Option<&mut bevy::pbr::AtmosphereSettings>, Has<crate::track_grade::TrackGrade>),
        With<super::ViewerCamera>,
    >,
    mut images: ResMut<Assets<Image>>,
) {
    let Ok((camera, atmosphere, track_grade)) = camera.single_mut() else { return };
    if track_grade && let Some(mut atmosphere) = atmosphere {
        // The authored material passes already supply the GRID foreground haze.
        atmosphere.aerial_perspective = false;
        println!("source_sky atmospheric_composite=background_only");
    }
    let Some(environment) = &source.environment else {
        return;
    };
    commands
        .entity(camera)
        .remove::<bevy::light::AtmosphereEnvironmentMapLight>()
        .insert(bevy::light::GeneratedEnvironmentMapLight {
            environment_map: images.add(environment.clone()),
            intensity: 8000.,
            ..default()
        });
    println!(
        "source_sky_ibl requested=true intensity_cd_m2=8000 filtering=Bevy-runtime source=sky-mesh-uv lower=authored-ground"
    );
}

#[derive(Resource)]
struct SlotImages {
    scene: Vec<Handle<Image>>,
    vehicle: Vec<Handle<Image>>,
}

#[expect(clippy::too_many_arguments)] // Separate scene inputs and sky asset stores.
fn setup(
    mut commands: Commands,
    source: Res<SourceSky>,
    vehicle_probe: Option<Res<crate::car_reflections::Cube>>,
    probes: Option<Res<crate::water_probe::Probes>>,
    packed: Option<Res<packed_far::Producer>>,
    (scenery_probe, water_probe): (
        Option<Res<crate::car_reflections::SceneryEnvironment>>,
        Option<Res<crate::water_probe::WaterCubes>>,
    ),
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<SkyMaterial>>,
) {
    let load_slots = |images: &mut Assets<Image>, encoded| {
        let upload = if encoded {
            super::texture_upload::image_linear
        } else {
            super::texture_upload::image
        };
        source.dds.iter().map(|dds| {
            let image = upload(
                dds,
                ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    ..ImageSamplerDescriptor::linear()
                }),
                RenderAssetUsages::default(),
            ).expect("validated source sky DDS");
            images.add(image)
        }).collect::<Vec<_>>()
    };
    let slots = load_slots(&mut images, source.display_transfer);
    let mesh = meshes.add(source.mesh.clone());
    let look = source.look;
    let transfer = f32::from(source.display_transfer);
    println!("source_sky model_translation=origin yaw_degrees={}", look.yaw.to_degrees());
    println!("source_sky display_transfer={}", source.display_transfer);
    let mut scene = commands.spawn((
        SkyDome,
        Name::new("Source sky"),
        NoFrustumCulling,
        NotShadowCaster,
        NotShadowReceiver,
        Mesh3d(mesh.clone()),
        MeshMaterial3d(materials.add(SkyMaterial {
            role: if slots.len() == 1 { SkyRole::SceneSingleMap } else { SkyRole::Working },
            first: slots[look.first].clone(),
            second: slots[look.second].clone(),
            tone: Vec4::new(look.scale, look.exponent, look.blend, transfer),
            // `GRID_SKY_BOUND=0` leaves the sky brighter than one, for review.
            cube_radiance: Vec2::new(0., f32::from(transfer > 0. && crate::dev::var("GRID_SKY_BOUND").as_deref() != Ok("0"))),
        })),
        Transform::from_rotation(Quat::from_rotation_y(look.yaw)),
    ));
    // Static and dynamic vehicle probes are mutually exclusive. Only the
    // static camera shares the scene dome's normal exposure on this layer.
    if probes.is_some_and(|p| p.static_sky.is_some()) {
        scene.insert(bevy::camera::visibility::RenderLayers::layer(0).with(VEHICLE_SKY_LAYER));
    }
    let mut vehicle = Vec::new();
    if vehicle_probe.is_some() && let Some(range) = source.vehicle_hdr_range {
        vehicle = if source.display_transfer { slots.clone() } else { load_slots(&mut images, true) };
        let packed_dome = packed.as_ref().map(|_| {
            (packed_far::SKY_LAYER, SkyRole::PackedVehicleFar, "Packed vehicle far sky")
        });
        for (layer, role, name) in
            [(VEHICLE_SKY_LAYER, SkyRole::Working, "Vehicle reflection sky")]
                .into_iter().chain(packed_dome)
        {
            commands.spawn((
                VehicleProbeDome,
                Name::new(name),
                bevy::camera::visibility::RenderLayers::layer(layer),
                NoFrustumCulling,
                NotShadowCaster,
                NotShadowReceiver,
                Mesh3d(mesh.clone()),
                MeshMaterial3d(materials.add(SkyMaterial {
                    role,
                    first: vehicle[look.first].clone(),
                    second: vehicle[look.second].clone(),
                    tone: Vec4::new(look.scale, look.exponent, look.blend, 1.),
                    cube_radiance: Vec2::new(range, 0.),
                })),
                Transform::from_rotation(Quat::from_rotation_y(look.yaw)),
            ));
        }
        commands.insert_resource(VehicleProbeSky);
        println!("source_sky vehicle_probe_range={range}");
    }
    let scenery = scenery_probe.is_some() && super::water_probe::authored_scenery_sky();
    if (scenery || water_probe.is_some())
        && let Some(range) = source.vehicle_hdr_range
    {
        let encoded;
        let loading_slots = if source.display_transfer {
            &slots
        } else if !vehicle.is_empty() {
            &vehicle
        } else {
            encoded = load_slots(&mut images, true);
            &encoded
        };
        let first = loading_slots[0].clone();
        let second = loading_slots.get(1).cloned().unwrap_or_else(|| first.clone());
        let [scale, exponent] = source.saved.unwrap_or([1., 1.]);
        let rotation = Quat::from_rotation_y(-(source.azimuth % 360.).to_radians());
        let mut dome = |name: &'static str, layer, normalized| {
            commands.spawn((
                Name::new(name),
                bevy::camera::visibility::RenderLayers::layer(layer),
                NoFrustumCulling,
                NotShadowCaster,
                NotShadowReceiver,
                Mesh3d(mesh.clone()),
                MeshMaterial3d(materials.add(SkyMaterial {
                    role: SkyRole::Working,
                    first: first.clone(),
                    second: second.clone(),
                    tone: Vec4::new(scale, exponent, 0., 1.),
                    cube_radiance: Vec2::new(range, normalized),
                })),
                Transform::from_rotation(rotation),
            )).id()
        };
        let route = scenery.then(|| dome("Loading sky for route reflections", super::water_probe::SCENERY_LAYER, 1.));
        let water = water_probe.is_some().then(|| dome("Loading sky for the water", super::water_probe::WATER_SKY_LAYER, 0.));
        if let Some(route) = route {
            commands.entity(route).insert(SceneryProbeDome);
            println!("source_sky scenery_probe_range={range} scale={scale} exponent={exponent} race_clock=false");
        }
        if let Some(water) = water {
            commands.entity(water).insert(WaterProbeDome);
            println!("source_sky water_probe_range={range} scale={scale} exponent={exponent} race_clock=false");
        }
    }
    commands.insert_resource(SlotImages { scene: slots, vehicle });
}

/// Le Mans: follow the event's clock (15:00 outside a time-limited race).
#[expect(clippy::type_complexity)] // Both dome kinds share one transform and material update.
fn follow_time_of_day(
    event: Option<Res<super::le_mans_event::LeMansEvent>>,
    slots: Option<Res<SlotImages>>,
    mut source: ResMut<SourceSky>,
    mut domes: Query<
        (&MeshMaterial3d<SkyMaterial>, &mut Transform, Has<VehicleProbeDome>),
        Or<(With<SkyDome>, With<VehicleProbeDome>)>,
    >,
    mut materials: ResMut<Assets<SkyMaterial>>,
) {
    let (Some(event), Some(slots)) = (event, slots) else {
        return;
    };
    let look = source.look_at(event.time_of_day);
    if look == source.look {
        return;
    }
    let previous = source.look;
    source.look = look;
    for (handle, mut transform, vehicle) in &mut domes {
        if look.yaw != previous.yaw {
            transform.rotation = Quat::from_rotation_y(look.yaw);
        }
        if let Some(mut m) = materials.get_mut(&handle.0) {
            let images = if vehicle { &slots.vehicle } else { &slots.scene };
            m.first = images[look.first].clone();
            m.second = images[look.second].clone();
            m.tone = Vec4::new(look.scale, look.exponent, look.blend, f32::from(vehicle || source.display_transfer));
        }
    }
}

/// Day fraction a static render shows. Diagnostic: GRID_SKY_HOUR (0..24)
/// sets it; a Le Mans drive follows its own clock.
pub(crate) fn static_start() -> f64 {
    crate::dev::var("GRID_SKY_HOUR")
        .ok()
        .and_then(|h| h.parse::<f64>().ok())
        .filter(|h| (0.0..24.0).contains(h))
        .map_or_else(|| time_of_day::day_fraction(0., None), |h| h / 24.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sky_precedes_near_transparencies_in_bevy_sort_keys() {
        use bevy::{
            core_pipeline::core_3d::{Transparent3d, TransparentSortingInfo3d},
            math::{Affine3A, FloatOrd},
            render::render_phase::{SortedPhaseItem, ViewRangefinder3d},
        };
        let material = SkyMaterial {
            role: SkyRole::Working,
            first: Handle::default(),
            second: Handle::default(),
            tone: Vec4::ONE,
            cube_radiance: Vec2::ZERO,
        };
        assert_eq!(material.alpha_mode(), AlphaMode::Blend);
        assert!(!SkyMaterial::enable_prepass());
        assert!(!SkyMaterial::enable_shadows());
        let camera = Vec3::new(120., 40., -75.);
        let rangefinder =
            ViewRangefinder3d::from_world_from_view(&Affine3A::from_translation(camera));
        // Use the actual Transparent3d associated sort-key type and Bevy's
        // distance calculation; reversing the sky bias must break this ordering.
        let key = |center, bias| -> <Transparent3d as SortedPhaseItem>::SortKey {
            FloatOrd(
                TransparentSortingInfo3d::Sorted {
                    mesh_center: center,
                    depth_bias: bias,
                }
                .sort_distance(&rangefinder),
            )
        };
        let mut items = [
            (key(camera + Vec3::new(0., 0., -2.), 0.), "near-glass"),
            (key(camera, material.depth_bias()), "sky"),
            (key(camera + Vec3::new(0., 0., -10_000.), 0.), "far-glass"),
            (
                key(camera + Vec3::new(1., 1., -12.), 0.),
                "depth-writing-flash",
            ),
        ];
        items.sort_by_key(|(key, _)| *key);
        assert_eq!(
            items.map(|(_, name)| name),
            ["sky", "far-glass", "depth-writing-flash", "near-glass"]
        );
    }

    const ROOT: &str = r"C:\Program Files (x86)\Steam\steamapps\common\Grid";

    #[test]
    #[ignore = "requires owner's purchased GRID installation"]
    fn purchased_skies_load_on_every_track_and_le_mans_turns_dark_at_night() {
        let root = Path::new(ROOT);
        for track in [
            "europe/donington",
            "europe/istanbul_park",
            "europe/jarama",
            "europe/le_mans",
            "europe/milan",
            "europe/nurburgring",
            "europe/spa_francorchamps",
            "japan/haruna",
            "japan/okutama",
            "japan/shibuya",
            "japan/yokohama_docks",
            "usa/detroit",
            "usa/long_beach",
            "usa/san_fran",
            "usa/washington",
        ] {
            let route = Route::new(&format!("tracks/{track}/route_0")).unwrap();
            let file = sky_file(root, &route);
            let bytes = grid_formats::game_fs::read(root.join(&file)).unwrap();
            let tree = pssg::read_tree(&bytes).unwrap();
            let sky = grid_formats::sky::read(&tree).unwrap();
            let slots = if track == "europe/le_mans" { 6 } else { 1 };
            assert_eq!(sky.slots.len(), slots, "{track}");
            let names: Vec<_> = sky.slots.iter().map(|s| String::from_utf8_lossy(s)).collect();
            println!("sky {track} {file} slots={names:?}");
        }
        let night = Route::new("tracks/japan/haruna/route_1").unwrap();
        assert_eq!(sky_file(root, &night), "tracks/japan/haruna/route_1/sky.pssg");
        let route = Route::new("tracks/europe/le_mans/route_0").unwrap();
        let source = SourceSky {
            mesh: Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default()),
            dds: vec![vec![]; 6],
            environment: None,
            vehicle_hdr_range: None,
            timeline: Timeline::load(root, &route).unwrap(),
            saved: Some([1., 0.735]),
            azimuth: 62.5,
            display_transfer: true,
            look: Look {
                first: 0,
                second: 0,
                blend: 0.,
                scale: 1.,
                exponent: 1.,
                yaw: 0.,
            },
        };
        let day = source.look_at(15. / 24.);
        let night = source.look_at(1. / 24.);
        println!("le_mans 15:00 {day:?} 01:00 {night:?}");
        // skyTime 1/3 at 15:00: f = 2.0, slot 2 (sky_lemans_2) [V log].
        assert_eq!((day.first, day.second), (2, 3));
        assert!((day.yaw.to_degrees() + 67.191_88).abs() < 0.001);
        assert_eq!(night.first, 5);
        assert!(night.scale < day.scale);
    }
}
