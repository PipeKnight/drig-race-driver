//! Developer-only AO and night-emissive writers for the timeline probe.

use super::{
    DrawCandidate, FAR_LAYER, Lods, NEAR_LAYER, OrdinaryReady, RouteVisibility, SourceParts,
    packed_image, specialize_writer,
};
use crate::{
    le_mans_event::LeMansEvent, mapped_ornament::rigid_cheap_pass,
    timeline_lighting::TimelineLighting,
};
use bevy::{
    asset::{AssetId, uuid_handle},
    camera::visibility::RenderLayers,
    light::NotShadowCaster,
    mesh::MeshVertexBufferLayoutRef,
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};
use grid_formats::pssg;
use grid_tools::time_of_day::Mode;
use std::{
    collections::{BTreeMap, HashMap},
    error::Error,
    path::Path,
};

const SHADER: Handle<Shader> = uuid_handle!("aa7127e4-277c-4c58-b5ea-d7f5ea2e9659");

pub(crate) enum Input {
    Ao(Handle<Image>),
    Night { emission: Handle<Image>, power: f32 },
}

#[derive(Resource)]
pub(crate) struct Witness {
    inputs: BTreeMap<String, Input>,
    scales: [f32; 2],
    valid_light: bool,
}

impl Witness {
    pub(crate) fn ready(&self) -> bool {
        self.valid_light
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Program {
    Ao,
    Night,
}

#[derive(Clone, Copy, Default, PartialEq, ShaderType)]
struct FrameLight {
    direction: Vec4,
    sun: Vec4,     // RGB plus c49.z, the AO texture scale.
    back: Vec4,    // RGB plus EmissiveTime.
    ambient: Vec4, // RGB plus c49.w, the fixed AO of night-emissive materials.
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
#[bind_group_data(Program)]
struct PackedTimeline {
    #[texture(0)]
    #[sampler(1)]
    diffuse: Handle<Image>,
    #[texture(2)]
    #[sampler(3)]
    auxiliary: Handle<Image>,
    #[uniform(4)]
    light: FrameLight,
    #[uniform(5)]
    power: f32,
    program: Program,
}

impl From<&PackedTimeline> for Program {
    fn from(material: &PackedTimeline) -> Self {
        material.program
    }
}

impl Material for PackedTimeline {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend // Same sorted phase as the day writer, after packed sky.
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        specialize_writer(descriptor);
        if key.bind_group_data == Program::Ao
            && let Some(fragment) = &mut descriptor.fragment
        {
            fragment.shader_defs.push("GRID_PACKED_TIMELINE_AO".into());
        }
        Ok(())
    }
}

pub(crate) fn requested(app: &App) -> bool {
    app.world()
        .get_resource::<super::super::Producer>()
        .is_some_and(|producer| producer.timeline)
}

pub(crate) fn install(
    app: &mut App,
    root: &Path,
    scales: [f32; 2],
    mut inputs: BTreeMap<String, Input>,
) -> Result<(), Box<dyn Error>> {
    if !scales.iter().all(|value| value.is_finite()) {
        return Err("invalid authored AO scales".into());
    }
    let bytes = crate::scene_load::read(&root.join("shaderpack/shaderpack.pssg"))?;
    let pack = pssg::read_tree(&bytes)?;
    let ao = ["object_simple_ao", "object_simple_ao_scenery"]
        .into_iter()
        .all(|group| rigid_cheap_pass(&pack, group, "object_simple_ao"));
    let night = rigid_cheap_pass(
        &pack,
        "object_simple_night_emissive",
        "object_simple_night_emissive",
    );
    inputs.retain(|_, material| match material {
        Input::Ao(_) => ao,
        Input::Night { .. } => night,
    });
    if inputs.is_empty() {
        return Err("no admitted rigid cheap inputs".into());
    }
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        SHADER.id(),
        Shader::from_wgsl(
            include_str!("timeline.wgsl"),
            "grid_packed_timeline_geometry.wgsl",
        ),
    )?;
    app.insert_resource(Witness {
        inputs,
        scales,
        valid_light: false,
    })
    .add_plugins(MaterialPlugin::<PackedTimeline>::default())
    .add_systems(PostStartup, attach.before(crate::mapped_ornament::attach))
    .add_systems(PostUpdate, prepare_light.before(super::super::follow));
    Ok(())
}

fn prepare_light(
    source: Option<Res<TimelineLighting>>,
    event: Option<Res<LeMansEvent>>,
    mut witness: ResMut<Witness>,
    mut materials: ResMut<Assets<PackedTimeline>>,
    mut last: Local<Option<FrameLight>>,
) {
    // FixedUpdate advances LeMansEvent; Update has already prepared the
    // independent layer-22 sky for this clock. Render extraction is later.
    let light = (|| {
        let source = source.as_deref()?;
        if event
            .as_ref()
            .is_some_and(|event| event.mode != Mode::Timeline)
        {
            return None;
        }
        let t = event
            .as_ref()
            .map_or_else(crate::sky::static_start, |event| event.time_of_day);
        let (rgb, light) = source.sample(t).ok()?;
        let [ao, fixed_ao, emission] = source.packed_writer_controls(t, witness.scales)?;
        let direction = Vec3::from_array(light.sun_direction?.direction_to_light());
        direction.is_finite().then_some(FrameLight {
            direction: direction.extend(0.),
            sun: Vec3::from_array(rgb.sun).extend(ao),
            back: Vec3::from_array(rgb.back).extend(emission),
            ambient: Vec3::from_array(rgb.ambient).extend(fixed_ao),
        })
    })();
    witness.valid_light = light.is_some();
    if *last != light
        && let Some(light) = light
    {
        for (_, material) in materials.iter_mut() {
            material.light = light;
        }
    }
    *last = light;
}

#[allow(clippy::too_many_arguments)]
fn attach(
    mut commands: Commands,
    witness: Res<Witness>,
    visibility: Option<Res<RouteVisibility>>,
    lods: Option<Res<Lods>>,
    meshes: Res<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    standard: Res<Assets<StandardMaterial>>,
    mut materials: ResMut<Assets<PackedTimeline>>,
    parts: SourceParts,
) {
    let Some((index, lods)) = visibility
        .as_ref()
        .and_then(|v| v.index.as_ref())
        .zip(lods.as_deref())
    else {
        return;
    };
    if index.ornament_count() != lods.authored_count as usize {
        return;
    }
    let mut textures = HashMap::<(AssetId<Image>, bool), Handle<Image>>::new();
    let mut handles = HashMap::new();
    let mut counts = [0; 2];
    for (entity, source, mesh, material, transform, bounds, level, _) in &parts {
        let Some(placement) = level.and_then(|level| lods.reflection_placement(level)) else {
            continue;
        };
        let Some(input) = witness.inputs.get(&source.0) else {
            continue;
        };
        let Some(diffuse) = standard
            .get(&material.0)
            .and_then(|base| base.base_color_texture.as_ref())
        else {
            continue;
        };
        let Some(data) = meshes.get(&mesh.0) else {
            continue;
        };
        let (auxiliary, power, program) = match input {
            Input::Ao(ao) if data.attribute(Mesh::ATTRIBUTE_UV_1).is_some() => {
                (ao, 0., Program::Ao)
            }
            Input::Ao(_) => continue,
            Input::Night { emission, power } => (emission, *power, Program::Night),
        };
        if !transform.scale.is_finite()
            || transform.scale.min_element() <= 0.
            || data.attribute(Mesh::ATTRIBUTE_UV_0).is_none()
            || data.attribute(Mesh::ATTRIBUTE_NORMAL).is_none()
        {
            continue;
        }
        for (layer, near) in [(FAR_LAYER, false), (NEAR_LAYER, true)] {
            let handle = handles
                .entry((diffuse.id(), auxiliary.id(), near, program, power.to_bits()))
                .or_insert_with(|| {
                    let mut bind = |source: &Handle<Image>| {
                        if let Some(handle) = textures.get(&(source.id(), near)) {
                            return Some(handle.clone());
                        }
                        let packed = packed_image(images.get(source)?, near)?;
                        let handle = images.add(packed);
                        textures.insert((source.id(), near), handle.clone());
                        Some(handle)
                    };
                    Some(materials.add(PackedTimeline {
                        diffuse: bind(diffuse)?,
                        auxiliary: bind(auxiliary)?,
                        light: FrameLight::default(),
                        power,
                        program,
                    }))
                });
            let Some(handle) = handle else { continue };
            commands.spawn((
                Mesh3d(mesh.0.clone()),
                MeshMaterial3d(handle.clone()),
                *transform,
                *bounds,
                NotShadowCaster,
                RenderLayers::none(),
                DrawCandidate {
                    source: entity,
                    world_centre: transform.transform_point(bounds.center.into()),
                    radius: (transform.scale * Vec3::from(bounds.half_extents)).length(),
                    layer,
                    placement: Some(placement),
                },
            ));
            counts[usize::from(program == Program::Night)] += 1;
        }
    }
    println!(
        "vehicle_packed_timeline witness=true candidates_ao={} candidates_night={}",
        counts[0], counts[1]
    );
    if counts.into_iter().any(|count| count > 0) {
        commands.insert_resource(OrdinaryReady);
    }
}
