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
    render::{
        render_resource::{
            AsBindGroup, AsBindGroupError, BindGroupLayout, BindGroupLayoutEntry,
            RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
            UnpreparedBindGroup,
        },
        renderer::RenderDevice,
        storage::ShaderBuffer,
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
/// The frame light every packed timeline material reads where the device
/// binds fragment storage buffers: one write per light change, instead of a
/// write to each material that re-prepares it and re-marks its meshes.
const FRAME_LIGHT: Handle<ShaderBuffer> = uuid_handle!("5d0f6b1e-3c47-4a8e-9b2d-71e4c8a90f36");
const FRAME_LIGHT_BINDING: u32 = 6;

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

#[derive(AsBindGroup, Clone)]
#[bind_group_data(Program)]
struct PackedBindings {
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
    // FRAME_LIGHT_BINDING; stripped where the device cannot bind it.
    #[storage(6, read_only, visibility(fragment))]
    frame_light: Handle<ShaderBuffer>,
    program: Program,
}

impl From<&PackedBindings> for Program {
    fn from(material: &PackedBindings) -> Self {
        material.program
    }
}

/// The bindings plus whether the shader reads FRAME_LIGHT instead of `light`.
#[derive(Asset, TypePath, Clone)]
struct PackedTimeline {
    bindings: PackedBindings,
    shared: bool,
}

/// The same device test as the mapped ornament shared timeline, so a device
/// takes the shared path for every timeline material or for none.
fn shared_supported(device: &RenderDevice) -> bool {
    crate::mapped_ornament::timeline_layout_supported(device)
}

impl AsBindGroup for PackedTimeline {
    type Data = (Program, bool);
    type Param = <PackedBindings as AsBindGroup>::Param;

    fn label() -> &'static str {
        "PackedTimeline"
    }

    fn bind_group_data(&self) -> Self::Data {
        (self.bindings.bind_group_data(), self.shared)
    }

    fn unprepared_bind_group(
        &self,
        layout: &BindGroupLayout,
        device: &RenderDevice,
        param: &mut bevy::ecs::system::SystemParamItem<'_, '_, Self::Param>,
        force_no_bindless: bool,
    ) -> Result<UnpreparedBindGroup, AsBindGroupError> {
        let mut bindings =
            self.bindings
                .unprepared_bind_group(layout, device, param, force_no_bindless)?;
        if !shared_supported(device) {
            bindings
                .bindings
                .0
                .retain(|(slot, _)| *slot != FRAME_LIGHT_BINDING);
        }
        Ok(bindings)
    }

    fn bind_group_layout_entries(
        device: &RenderDevice,
        force_no_bindless: bool,
    ) -> Vec<BindGroupLayoutEntry> {
        let mut entries = PackedBindings::bind_group_layout_entries(device, force_no_bindless);
        if !shared_supported(device) {
            entries.retain(|entry| entry.binding != FRAME_LIGHT_BINDING);
        }
        entries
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
        let (program, shared) = key.bind_group_data;
        if let Some(fragment) = &mut descriptor.fragment {
            if program == Program::Ao {
                fragment.shader_defs.push("GRID_PACKED_TIMELINE_AO".into());
            }
            if shared {
                fragment.shader_defs.push("GRID_PACKED_SHARED_LIGHT".into());
            }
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
    app.world_mut()
        .resource_mut::<Assets<ShaderBuffer>>()
        .insert(FRAME_LIGHT.id(), ShaderBuffer::from(FrameLight::default()))?;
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
    mut buffers: ResMut<Assets<ShaderBuffer>>,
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
        write_light(&mut materials, &mut buffers, light);
    }
    *last = light;
}

/// Writes FRAME_LIGHT and the materials that do not read it. A shared
/// material keeps its `light` and is not modified.
fn write_light(
    materials: &mut Assets<PackedTimeline>,
    buffers: &mut Assets<ShaderBuffer>,
    light: FrameLight,
) {
    if let Some(mut buffer) = buffers.get_mut(&FRAME_LIGHT) {
        buffer.set_data(light);
    }
    let own: Vec<_> = materials
        .iter()
        .filter(|(_, material)| !material.shared)
        .map(|(id, _)| id)
        .collect();
    for id in own {
        if let Some(mut material) = materials.get_mut(id) {
            material.bindings.light = light;
        }
    }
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
    device: Option<Res<RenderDevice>>,
    parts: SourceParts,
) {
    let shared = device.as_deref().is_some_and(shared_supported);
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
                        bindings: PackedBindings {
                            diffuse: bind(diffuse)?,
                            auxiliary: bind(auxiliary)?,
                            light: FrameLight::default(),
                            power,
                            frame_light: FRAME_LIGHT,
                            program,
                        },
                        shared,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn material(shared: bool) -> PackedTimeline {
        PackedTimeline {
            bindings: PackedBindings {
                diffuse: Handle::default(),
                auxiliary: Handle::default(),
                light: FrameLight::default(),
                power: 0.,
                frame_light: FRAME_LIGHT,
                program: Program::Night,
            },
            shared,
        }
    }

    #[test]
    fn shared_materials_read_the_buffer_and_stay_unmodified() {
        let mut materials = Assets::<PackedTimeline>::default();
        let mut buffers = Assets::<ShaderBuffer>::default();
        buffers
            .insert(FRAME_LIGHT.id(), ShaderBuffer::from(FrameLight::default()))
            .unwrap();
        let shared = materials.add(material(true));
        let own = materials.add(material(false));
        let light = FrameLight {
            direction: Vec4::new(0., 1., 0., 0.),
            sun: Vec4::splat(0.5),
            back: Vec4::splat(0.25),
            ambient: Vec4::splat(0.125),
        };
        write_light(&mut materials, &mut buffers, light);
        assert!(materials.get(&shared).unwrap().bindings.light == FrameLight::default());
        assert!(materials.get(&own).unwrap().bindings.light == light);
        assert_eq!(
            buffers.get(&FRAME_LIGHT).unwrap().data,
            ShaderBuffer::from(light).data
        );
    }
}
