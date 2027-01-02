//! Authored diffuse and specular lighting for ordinary opaque scenery.
pub(crate) mod ambient_main;
pub(crate) mod garage;
mod bank_views;
pub(crate) use bank_views::Views;

use std::{collections::BTreeMap, path::Path};

use bevy::{
    asset::{AssetId, RenderAssetUsages, uuid_handle},
    ecs::system::SystemParamItem,
    mesh::MeshVertexBufferLayoutRef,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline, MeshPipelineKey},
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, AsBindGroupError, BindGroupLayout, BindGroupLayoutEntry,
            BindingNumber, BindingType, BindlessBufferDescriptor, BindlessDescriptor,
            BindlessIndex, BindlessResourceType, BindlessSlabResourceLimit, BufferBindingType,
            ColorWrites, OwnedBindingResource, ShaderStages,
            CompareFunction, Face, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
            TextureFormat, UnpreparedBindGroup,
        },
        renderer::RenderDevice,
        storage::ShaderBuffer,
    },
    shader::{ShaderDefVal, ShaderRef},
};
use grid_formats::{
    material, mesh, pssg, texture, track_environment::Lighting, track_lighting::Sun,
};
use grid_tools::{environment::Environment, route::Route, time_of_day::Mode};

use crate::{
    car_reflections::packed_far::{Producer, geometry::{CubeEmission, GeometryKind, Sources, timeline}},
    effective_lighting::{PackedLighting, SpecularColour},
    track_surface::{self, InfieldLight, NormalBasis, SOURCE_BINORMAL, SOURCE_TANGENT, SourcePart},
};

const CHEAP_SHADER: Handle<Shader> = uuid_handle!("de268293-c7d3-4063-b614-0b0fb6cfba98");
pub(crate) const SHADER: Handle<Shader> = uuid_handle!("50249a56-fc4b-4d0d-a389-b938de714448");
pub(crate) type MappedMaterial = ExtendedMaterial<StandardMaterial, MappedExtension>;
/// One buffer of timeline lighting shared by every mapped ornament material.
/// Rewriting it in place leaves the material bind groups valid, so a running
/// clock no longer re-prepares each material every frame.
pub(crate) const TIMELINE_LIGHT: Handle<ShaderBuffer> = uuid_handle!("8d0b6b1e-4f0c-4a52-9c39-6c1f6c3b2a71");
pub(crate) const TIMELINE_BINDING: u32 = 113;
const NORMAL_SAMPLER_BINDING: u32 = 102;
const ENVIRONMENT_SAMPLER_BINDING: u32 = 108;

#[derive(Clone, Copy, PartialEq, Eq)]
enum EmissiveProgram {
    SimpleAo,
    SimpleFixed,
    Lod,
    /// `object_catseyes`: fixed fill, 0.15 of the map unlit, and the light of
    /// lamps and headlights only through the map times `CatseyesPower`.
    Catseyes,
}

impl EmissiveProgram {
    fn for_group(group: &[u8]) -> Option<Self> {
        match group {
            b"object_simple_emissive.fx" | b"object_simple_emissive_scenery.fx" => Some(Self::SimpleAo),
            b"object_simple_emissive_instanced.fx" => Some(Self::SimpleFixed),
            b"object_lod_emissive.fx" | b"object_lod_emissive_scenery.fx"
            | b"object_lod_emissive_instanced.fx" => Some(Self::Lod),
            b"object_catseyes.fx" | b"object_catseyes_instanced.fx" => Some(Self::Catseyes),
            _ => None,
        }
    }

    /// Share of the emissive map the program adds to the lit colour.
    fn gain(self) -> f32 {
        if self == Self::Catseyes { 0.15 } else { 1. }
    }
}

/// Groups that run `object_simple`'s lighting without its reflection, by what
/// scales their sky and back light (docs/STATIC_OBJECT_MATERIALS.md,
/// "Scenery that fell back to the engine's material").
#[derive(Clone, Copy, PartialEq, Eq)]
enum PlainFill {
    /// `fixedao_scale`: the far levels of buildings and the horizon props.
    Fixed,
    /// Nothing: bunting and banners that wave in the wind.
    Full,
}

impl PlainFill {
    fn for_group(group: &[u8]) -> Option<Self> {
        match group {
            b"object_lod.fx" | b"object_lod_scenery.fx" | b"object_lod_instanced.fx"
            | b"object_projected.fx" | b"object_projected_instanced.fx" => Some(Self::Fixed),
            b"object_animated_ripple.fx" | b"object_animated_ripple_instanced.fx"
            | b"object_ripple_no_specular.fx" | b"object_ripple_no_specular_instanced.fx" => Some(Self::Full),
            _ => None,
        }
    }
}

/// Scenery whose pass for the cars' moving cube is `object_simple`'s cheap
/// program: the diffuse map lit by the sun and, times `fixedao_scale`, by sky
/// and back light (docs/CAR_REFLECTIONS.md, "Plain scenery in the cube").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CubeFill {
    OneSided,
    /// `object_simple_mesh`: wire fences, the one group drawn from both sides.
    TwoSided,
    /// `object_animated_ripple`: pennants over the road, sky and back light in
    /// full. They hang still in the cube.
    Waving,
}

impl CubeFill {
    fn for_group(group: &[u8]) -> Option<Self> {
        match group {
            b"object_simple.fx" | b"object_simple_dxt5nm.fx" | b"object_barrier.fx"
            | b"object_lod.fx" | b"object_lod_scenery.fx" | b"object_lod_instanced.fx"
            | b"object_ripple_no_specular.fx" | b"object_ripple_no_specular_instanced.fx" => Some(Self::OneSided),
            b"object_simple_mesh.fx" => Some(Self::TwoSided),
            b"object_animated_ripple.fx" | b"object_animated_ripple_instanced.fx" => Some(Self::Waving),
            _ => None,
        }
    }
}

/// Diagnostics: `GRID_PLAIN_SCENERY=legacy` keeps the engine's own material
/// where it was drawn before these groups were admitted (matched pictures).
fn legacy_plain_scenery() -> bool {
    crate::dev::var("GRID_PLAIN_SCENERY").as_deref() == Ok("legacy")
}

#[derive(Default)]
pub(crate) struct Maps {
    plain_simple: bool,
    fixed_reflector: bool,
    mapped: bool,
    vehicle_ao: Option<GeometryKind>,
    /// Drawn into the cars' moving cube with the simple program's fixed fill.
    cube_fill: Option<CubeFill>,
    glass: bool,
    mesh_coverage: bool,
    cheap_ambient: Option<Vec3>,
    ambient_diffuse: Option<String>,
    barrier: bool,
    bank: bank_views::Pair,
    barrier_diffuse: Option<String>,
    environment: [f32; 3],
    emissive_program: Option<EmissiveProgram>,
    plain_fill: Option<PlainFill>,
    /// Reflection mask of a scene pair whose map is in the route's own bank,
    /// for the clock-driven path, which does not use the pair.
    clocked_specular: Option<String>,
    packed_emissive_group: Option<String>,
    ripple_power: Option<f32>,
    night_power: Option<f32>,
    catseyes_power: Option<f32>,
    emission: Option<String>,
    normal: Option<String>,
    ao: Option<String>,
    specular: Option<String>,
}

/// The family whose pixel programs a group runs. The original draws a bent
/// damage section (tyre wall, Armco, foam post) with a `_skin` group: its own
/// vertex programs, the byte-identical pixel programs and states of the rigid
/// family (shaderpack, docs/STATIC_OBJECT_MATERIALS.md "Broken sections").
pub(crate) fn rigid_family(group: &[u8]) -> &[u8] {
    match group {
        b"object_simple_skin.fx" => b"object_simple.fx",
        b"object_barrier_skin.fx" => b"object_barrier.fx",
        b"object_simple_night_emissive_skin.fx" => b"object_simple_night_emissive.fx",
        _ => group,
    }
}

pub(crate) fn read_maps(tree: &pssg::Tree<'_>) -> grid_formats::Result<BTreeMap<String, Maps>> {
    let legacy_ao = crate::dev::var("GRID_MAPPED_ORNAMENT")
        .as_deref() == Ok("legacy-reflective-ao");
    let legacy_glass = crate::dev::var("GRID_ORDINARY_SCENERY_GLASS")
        .as_deref() == Ok("legacy");
    let legacy_plain = legacy_plain_scenery();
    let mut mapped: BTreeMap<_, Maps> = material::read_constants(tree)?
        .into_iter()
        .filter_map(|record| {
            let group = rigid_family(record.group);
            // Both ambient passes use the saved addend, independently of reflective AO.
            if matches!(
                group,
                b"object_simple_ambient.fx" | b"object_simple_ambient_instanced.fx"
            ) {
                let [r, g, b] = record.values.get(b"EnvironmentColour".as_slice())?.as_slice() else {
                    return None;
                };
                let addend = Vec3::new(*r, *g, *b);
                return addend.is_finite().then_some((
                    record.shader,
                    Maps { cheap_ambient: Some(addend), ..Default::default() },
                ));
            }
            let night = group == b"object_simple_night_emissive.fx";
            let mesh_coverage = group == b"object_simple_mesh.fx";
            let barrier = group == b"object_barrier.fx";
            let glass = !legacy_glass && group == b"glass_simple.fx";
            let emissive_program = EmissiveProgram::for_group(group)
                .filter(|program| !legacy_plain || *program != EmissiveProgram::Catseyes);
            let plain_fill = PlainFill::for_group(group).filter(|_| !legacy_plain);
            let ripple = matches!(
                group, b"object_emissive_ripple.fx" | b"object_emissive_ripple_instanced.fx"
            );
            let mapped = match group {
                b"glass_simple.fx" if glass => false,
                b"object_simple_mesh.fx" if mesh_coverage => false,
                b"object_simple_dxt5nm.fx" | b"object_simple_dxt5nm_ao.fx" => true,
                b"object_simple.fx"
                | b"object_simple_ao.fx"
                | b"object_barrier.fx"
                | b"object_simple_night_emissive.fx" => false,
                _ if emissive_program.is_some() || ripple || plain_fill.is_some() => false,
                _ => return None,
            };
            // Materials of these groups can carry an EnvironmentColour, but
            // their pixel programs do not read it (rows 697 and 690).
            let unread_environment = emissive_program == Some(EmissiveProgram::Lod)
                || plain_fill.is_some()
                || (!legacy_plain && (barrier || mesh_coverage))
                || (legacy_plain && mapped);
            let environment = if unread_environment {
                [0.; 3]
            } else {
                let rgb = record
                    .values
                    .get(b"EnvironmentColour".as_slice())
                    .map_or(&[][..], Vec::as_slice);
                match rgb {
                    [] => [0.; 3],
                    [r, g, b, ..] if [r, g, b].iter().all(|value| value.is_finite()) => {
                        [*r, *g, *b]
                    }
                    _ => return None,
                }
            };
            if !glass && (mesh_coverage || (legacy_ao && !night && !mapped)) && environment != [0.; 3] {
                return None;
            }
            let night_power = if night {
                let [power] = record.values.get(b"EmissivePower".as_slice())?.as_slice() else {
                    return None;
                };
                power.is_finite().then_some(*power)
            } else {
                None
            };
            if night && night_power.is_none() {
                return None;
            }
            let catseyes_power = (emissive_program == Some(EmissiveProgram::Catseyes)).then(|| {
                match record.values.get(b"CatseyesPower".as_slice()).map(Vec::as_slice) {
                    Some([power]) if power.is_finite() => *power,
                    _ => 0.,
                }
            });
            let ripple_power = if ripple {
                let [power] = record.values.get(b"EmissivePower".as_slice())?.as_slice() else {
                    return None;
                };
                if !power.is_finite() {
                    return None;
                }
                Some(*power)
            } else {
                None
            };
            // The probe's cheap pass of the cat's eyes is not ported.
            let packed = ripple || emissive_program.is_some_and(|p| p != EmissiveProgram::Catseyes);
            let packed_emissive_group = packed.then(|| {
                std::str::from_utf8(group)
                    .expect("recognized ASCII source group")
                    .trim_end_matches(".fx")
                    .to_owned()
            });
            Some((
                record.shader,
                Maps {
                    plain_simple: matches!(group, b"object_simple.fx" | b"object_simple_ao.fx"),
                    fixed_reflector: group == b"object_simple.fx" && environment != [0.; 3],
                    mapped,
                    vehicle_ao: match group {
                        b"object_simple.fx" | b"object_simple_ao.fx" => Some(GeometryKind::Plain),
                        b"object_simple_dxt5nm.fx" | b"object_simple_dxt5nm_ao.fx" => Some(GeometryKind::Mapped),
                        _ => None,
                    },
                    cube_fill: CubeFill::for_group(group),
                    glass,
                    mesh_coverage,
                    barrier,
                    environment,
                    emissive_program,
                    plain_fill,
                    packed_emissive_group,
                    ripple_power,
                    night_power,
                    catseyes_power,
                    ..Default::default()
                },
            ))
        })
        .collect();
    if !mapped.is_empty() {
        let bindings = material::read_texture_bindings(tree)?;
        // A declared AO input selects the AO program, even when its
        // bank is unavailable. Decide before collecting either colour map.
        for binding in &bindings {
            if binding.sampler == b"TOcclusionMap"
                && let Some(maps) = mapped.get_mut(binding.shader)
            {
                maps.fixed_reflector = false;
                // The source picks the occlusion program by the bound map.
                maps.cube_fill = None;
            }
        }
        for binding in bindings {
            let Some(maps) = mapped.get_mut(binding.shader) else {
                continue;
            };
            if maps.cheap_ambient.is_some() {
                if binding.sampler == b"TDiffuseAlphaMap"
                    && binding.container == Some(b"objectstextures.pssg")
                {
                    maps.ambient_diffuse =
                        std::str::from_utf8(binding.texture).ok().map(str::to_owned);
                }
                continue;
            }
            let bank = binding.container.unwrap_or(b"objectstextures.pssg");
            if maps.barrier || maps.fixed_reflector {
                maps.bank.set(binding.sampler, bank, binding.texture);
            }
            if bank != b"objectstextures.pssg" {
                if binding.sampler == b"TOcclusionMap" {
                    maps.plain_simple = false;
                }
                continue;
            }
            let field = match binding.sampler {
                b"TDiffuseAlphaMap" if maps.barrier => &mut maps.barrier_diffuse,
                b"TNormalMap" => &mut maps.normal,
                b"TOcclusionMap" if !maps.glass && maps.plain_fill.is_none() && maps.night_power.is_none() && maps.ripple_power.is_none()
                    && maps.emissive_program.is_none_or(|program| program == EmissiveProgram::SimpleAo) => &mut maps.ao,
                b"TEmissiveMap" if maps.night_power.is_some() || maps.packed_emissive_group.is_some()
                    || maps.emissive_program.is_some() => &mut maps.emission,
                b"TSpecularMap" if maps.ripple_power.is_none() || !legacy_plain => &mut maps.specular,
                _ => continue,
            };
            *field = Some(String::from_utf8_lossy(binding.texture).into_owned());
        }
    }
    // Start-light boards, Milan's balloons and Shibuya's lit cones bind no
    // occlusion map, so use the fixed-fill emitter for those draws.
    for maps in mapped.values_mut() {
        if maps.emissive_program == Some(EmissiveProgram::SimpleAo)
            && maps.ao.is_none()
            && (!legacy_plain || maps.emission.as_deref() == Some(crate::start_lights::BOARD_MAP))
        {
            maps.emissive_program = Some(EmissiveProgram::SimpleFixed);
        }
    }
    // Both encoded inputs come from the final scene handles together.
    // Never pre-load just one half from the unmodified package.
    for maps in mapped.values_mut().filter(|m| m.scene_pair()) {
        maps.barrier_diffuse = None;
        maps.clocked_specular = maps.specular.take().filter(|_| !maps.bank.external());
    }
    Ok(mapped
        .into_iter()
        .filter(|(_, maps)| {
            (!maps.mapped || maps.normal.is_some())
                && (!maps.reflective_simple() || maps.ao.is_some() || maps.fixed_reflector)
                && ((maps.packed_emissive_group.is_none() && maps.emissive_program.is_none())
                    || maps.emission.is_some())
                && (maps.emissive_program != Some(EmissiveProgram::SimpleAo) || maps.ao.is_some())
        })
        .map(|(shader, maps)| (format!("objects/{}", String::from_utf8_lossy(shader)), maps))
        .collect())
}

impl Maps {
    pub(crate) fn scene_pair(&self) -> bool {
        self.fixed_reflector || (self.barrier && self.bank.external())
    }

    pub(crate) fn resolve_bank(&mut self, bank: &str, filters: &BTreeMap<&[u8], track_surface::TrackFilter>) {
        self.bank.resolve(bank, filters);
    }

    /// `object_simple.fx` can resolve to the AO program: the source
    /// selector checks the bound sampler rather than the group suffix.
    fn reflective_simple(&self) -> bool {
        !self.glass && !self.mapped && !self.mesh_coverage && self.night_power.is_none() && self.ripple_power.is_none()
            && self.emissive_program.is_none()
            && self.environment != [0.; 3]
    }

    pub(crate) fn prepare_mesh(&self, source: &mesh::Mesh<'_>, mesh: &mut Mesh) {
        if self.mesh_coverage || self.ripple_power.is_some() || mesh.attribute(Mesh::ATTRIBUTE_UV_0).is_none() {
            return;
        }
        if self.mapped {
            let Some(basis) = NormalBasis::from_draw(
                source,
                0..source.positions.len(),
                &Mat4::IDENTITY.to_cols_array(),
            ) else {
                return;
            };
            basis.insert(mesh);
            if mesh.attribute(Mesh::ATTRIBUTE_COLOR).is_none() {
                mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.; 4]; source.positions.len()]);
            }
        }
        if (self.ao.is_some() || self.mapped) && mesh.attribute(Mesh::ATTRIBUTE_UV_1).is_none() {
            if let Some(uv) = source.additional_texcoords.first() {
                mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, uv.clone());
            } else if self.mapped {
                mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, source.texcoords.clone());
            }
        }
    }
}

#[derive(Clone, Default, ShaderType, Debug)]
pub(crate) struct Terms {
    sun: Vec4,
    direction: Vec4,
    ambient: Vec4,
    back: Vec4,
    specular: Vec4,
    specular_direction: Vec4,
    lobe: Vec4,
    fog: Vec4,
    controls: Vec4,
    // Colour multiplier and presence of a static environment map.
    environment: Vec4,
    // Emissive power, timeline value, glass (+1), reflective AO (-1) or fixed fill (-2),
    // emission mode (static -1, none 0, night 1).
    night: Vec4,
}

impl Terms {
    #[cfg(test)]
    pub(crate) fn sun(&self) -> Vec4 {
        self.sun
    }

    /// Whether these terms replace the engine's lighting altogether.
    pub(crate) fn full_weight(&self) -> bool {
        self.direction.w == 1.
    }

    fn from_lighting(lighting: &Lighting) -> Option<Self> {
        let (packed, effective) = PackedLighting::from_static(lighting)
            .ok()?
            .resolve(Mode::None, None, 0.)
            .ok()?;
        let specular = SpecularColour::from_static(lighting).ok()?;
        let direction_from = |[height_degrees, rotation_degrees]: [f32; 2]| {
            Vec3::from_array(
                Sun {
                    height_degrees,
                    rotation_degrees,
                }
                .direction_to_light(),
            )
        };
        let direction = direction_from(lighting.sun()?);
        let specular_direction = if specular.linked() {
            direction
        } else {
            direction_from([
                lighting.scalar("spec_heightangle")?,
                lighting.scalar("spec_rotationangle")?,
            ])
        };
        let fog = grid_formats::track_lighting::Fog::from_lighting(lighting).ok()?;
        Some(Self {
            sun: Vec3::from(effective.sun).extend(lighting.scalar("shadow_strength").unwrap_or(1.)),
            direction: direction.extend(1.),
            ambient: Vec3::from(effective.ambient).extend(0.),
            back: Vec3::from(effective.back).extend(0.),
            specular: Vec3::from(specular.rgb(packed.families[0])).extend(0.),
            specular_direction: specular_direction.extend(0.),
            lobe: Vec4::new(
                lighting.scalar("min_specular_power").unwrap_or(1.),
                lighting.scalar("max_specular_power").unwrap_or(1.),
                lighting.scalar("max_specular_scale").unwrap_or(0.),
                0.,
            ),
            fog: (Vec3::from(fog.colour) * fog.brightness).extend(fog.density_cap),
            controls: Vec4::new(
                fog.distance.recip(),
                lighting.scalar("objectao_scale").unwrap_or(1.),
                lighting.scalar("fixedao_scale").unwrap_or(1.),
                0.,
            ),
            environment: Vec4::ZERO,
            night: Vec4::ZERO,
        })
    }
}

/// Immutable route loading preset. Timeline updates only touch ordinary `Terms`.
#[derive(Resource, Clone, Copy, Default, Debug, ShaderType)]
pub(crate) struct LoadingLight {
    sun: Vec4,
    direction: Vec4,
    ambient: Vec4,
    back: Vec4,
}

impl LoadingLight {
    fn from_lighting(lighting: &Lighting) -> Option<Self> {
        let (_, effective) = PackedLighting::from_static(lighting).ok()?
            .resolve(Mode::None, None, 0.).ok()?;
        let [height_degrees, rotation_degrees] = lighting.sun()?;
        let direction = Vec3::from_array(Sun { height_degrees, rotation_degrees }.direction_to_light());
        let object_ao = lighting.scalar("objectao_scale")?;
        let fixed_ao = lighting.scalar("fixedao_scale")?;
        (direction.is_finite() && object_ao.is_finite() && fixed_ao.is_finite()).then_some(Self {
            sun: Vec3::from(effective.sun).extend(object_ao),
            direction: direction.extend(0.),
            ambient: Vec3::from(effective.ambient).extend(fixed_ao),
            back: Vec3::from(effective.back).extend(0.),
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum CheapProgram {
    #[default]
    None,
    Simple,
    Ao,
    Ambient,
}

// 0x96E430 picks the plain/scenery AO variant from the bound TOcclusionMap.
// Both rigid roles must have the verified mask-16 technique before sharing
// the same port pipeline. This table maps implemented shader entry points.
fn rigid_loading_programs(pack: &pssg::Tree<'_>) -> [CheapProgram; 2] {
    [
        (["object_simple", "object_simple_scenery"], "object_simple", CheapProgram::Simple),
        (["object_simple_ao", "object_simple_ao_scenery"], "object_simple_ao", CheapProgram::Ao),
    ].map(|(groups, code, program)| {
        let admitted = groups.into_iter().all(|group| rigid_cheap_pass(pack, group, code));
        if admitted { program } else { CheapProgram::None }
    })
}

pub(crate) fn rigid_cheap_pass(pack: &pssg::Tree<'_>, group: &str, code: &str) -> bool {
    let fragment = format!("#{code}.cg.fp_cheap");
    let mut matching_groups = pack.nodes.iter().enumerate().filter(|(index, _)| {
        pack.name(*index) == b"SHADERGROUP"
            && pack.string(*index, b"id").ok() == Some(group.as_bytes())
    });
    let Some((_, entry)) = matching_groups.next() else { return false };
    if matching_groups.next().is_some() {
        return false;
    }
    let mut passes = entry.children.iter().copied().filter(|&pass| {
        pack.name(pass) == b"SHADERGROUPPASS"
            && pack.integer(pass, b"passConfigMask").is_ok_and(|mask| mask & 16 != 0)
    });
    let Some(pass) = passes.next() else { return false };
    let vertex = format!("#{group}.{code}.cg.vp");
    passes.next().is_none()
        && pack.string(pass, b"vertexProgram").ok() == Some(vertex.as_bytes())
        && pack.string(pass, b"fragmentProgram").ok() == Some(fragment.as_bytes())
        && [(b"alphaTestFunc".as_slice(), b"GREATER".as_slice()),
            (b"depthTestFunc", b"LEQUAL"), (b"cullFaceType", b"CW")]
            .into_iter().all(|(name, value)| pack.string(pass, name).ok() == Some(value))
        && [(b"passConfigMask".as_slice(), 16), (b"alphaTestEnable", 1),
            (b"alphaTestRef", 0.25f32.to_bits()), (b"blendEnable", 0),
            (b"alphaToCoverageEnable", 0), (b"depthTestEnable", 1), (b"depthMaskEnable", 1),
            (b"colorMaskRed", 1), (b"colorMaskGreen", 1), (b"colorMaskBlue", 1),
            (b"colorMaskAlpha", 1), (b"renderTargetMask", 0), (b"clearMask", 0)]
            .into_iter().all(|(name, value)| pack.integer(pass, name).ok() == Some(value))
}

impl From<&MappedLight> for CheapProgram {
    fn from(material: &MappedLight) -> Self {
        material.cheap_program
    }
}

/// Forward static cube only: a single-sample HDR face, reverse depth write,
/// no transmission/auxiliary target, and all four lanes replaced.
pub(crate) fn specialize_cheap(
    descriptor: &mut RenderPipelineDescriptor,
    key: MeshPipelineKey,
    shader: &Handle<Shader>,
    cull: Option<Face>,
    program: &str,
) -> bool {
    if !key.contains(MeshPipelineKey::STATIC_SCENERY_CHEAP)
        || key.intersects(MeshPipelineKey::ALL_PREPASS_BITS.difference(MeshPipelineKey::MAY_DISCARD)
            | MeshPipelineKey::READS_VIEW_TRANSMISSION_TEXTURE
            | MeshPipelineKey::TEMPORAL_JITTER)
        || key.intersection(MeshPipelineKey::BLEND_RESERVED_BITS) != MeshPipelineKey::BLEND_OPAQUE
        || descriptor.multisample.count != 1
        || descriptor.multisample.alpha_to_coverage_enabled
        || !descriptor.depth_stencil.as_ref().is_some_and(|depth| {
            depth.format == TextureFormat::Depth32Float
                && depth.depth_write_enabled == Some(true)
                && depth.depth_compare == Some(CompareFunction::GreaterEqual)
        })
    {
        return false;
    }
    let Some(fragment) = descriptor.fragment.as_mut().filter(|fragment| &fragment.shader == shader)
    else {
        return false;
    };
    let has = |name| fragment.shader_defs.iter().any(|def| {
        matches!(def, ShaderDefVal::Bool(key, true) if key == name)
    });
    if !has("VERTEX_UVS_A")
        || (program == "GRID_SCENERY_CHEAP_AO" && !has("VERTEX_UVS_B"))
        || (program != "GRID_SCENERY_CHEAP_AMBIENT" && !has("VERTEX_NORMALS"))
        || ["PREPASS_PIPELINE", "SKINNED", "MORPH_TARGETS", "MESHLET_MESH_MATERIAL_PASS",
            "BINDLESS", "FORWARD_DECAL", "OIT_ENABLED", "TONEMAP_IN_SHADER"]
            .into_iter().any(has)
    {
        return false;
    }
    let [Some(target)] = fragment.targets.as_mut_slice() else {
        return false;
    };
    if target.format != TextureFormat::Rgba16Float || target.write_mask != ColorWrites::ALL {
        return false;
    }
    target.blend = None;
    descriptor.primitive.cull_mode = cull;
    fragment.shader_defs.push("GRID_STATIC_SCENERY_CHEAP".into());
    fragment.shader_defs.push(program.into());
    descriptor.label = Some(format!("static_scenery_cheap {program}").into());
    true
}

/// The per-material constants: one uniform without bindless, one element of
/// a storage array shared by the slab with it (`mapped_ornament.wgsl`).
#[derive(Clone, Debug, ShaderType)]
pub(crate) struct MappedUniform {
    light: Terms,
    loading: LoadingLight,
    ambient_addend: Vec4,
}

impl From<&MappedLight> for MappedUniform {
    fn from(material: &MappedLight) -> Self {
        Self {
            light: material.light.clone(),
            loading: material.loading,
            ambient_addend: material.ambient_addend,
        }
    }
}

// Bindless (row 469): every mapped material shares one bind group per slab,
// so the opaque phase keeps them in one batch set instead of one multi-draw
// per material. Bindless indices 111 and 112 are unused.
#[derive(AsBindGroup, Clone, Debug)]
#[cfg_attr(test, derive(Default))]
#[bind_group_data(CheapProgram)]
#[data(100, MappedUniform, binding_array(121))]
#[bindless(index_table(range(100..114), binding(120)))]
pub(crate) struct MappedLight {
    light: Terms,
    glass: bool,
    #[texture(101, visibility(fragment))]
    #[sampler(102, visibility(fragment))]
    normal: Option<Handle<Image>>,
    #[texture(103, visibility(fragment))]
    #[sampler(104, visibility(fragment))]
    ao: Option<Handle<Image>>,
    #[texture(105, visibility(fragment))]
    #[sampler(106, visibility(fragment))]
    specular: Option<Handle<Image>>,
    #[texture(107, dimension = "cube", visibility(fragment))]
    #[sampler(108, visibility(fragment))]
    cube: Option<Handle<Image>>,
    #[texture(109, visibility(fragment))]
    #[sampler(110, visibility(fragment))]
    emission: Option<Handle<Image>>,
    mesh_coverage: bool,
    encoded_diffuse: Option<Handle<Image>>,
    scene_pair: bool,
    cheap_program: CheapProgram,
    loading: LoadingLight,
    ambient_addend: Vec4,
    // MappedExtension binds this once per slab without a storage buffer array.
    timeline: Handle<ShaderBuffer>,
}

/// Material extension: the authored terms plus whether the shared timeline
/// buffer is bound. Without it the shader reads only the per-material terms
/// and the timeline rewrites each material as before.
#[derive(Asset, TypePath, Clone, Debug)]
pub(crate) struct MappedExtension {
    light: MappedLight,
    shared_timeline: bool,
    /// The authored terms have full weight for the whole race, so the shader leaves the engine's own
    /// lighting out (row 985). False where the engine's lighting still takes over at dusk.
    full_weight: bool,
}

/// Same storage budget as the dynamic AO volumes of the track surface.
pub(crate) fn timeline_layout_supported(device: &RenderDevice) -> bool {
    timeline_limits_supported(&device.limits())
}

fn timeline_limits_supported(limits: &bevy::render::settings::WgpuLimits) -> bool {
    limits.max_bindings_per_bind_group > TIMELINE_BINDING
        && limits.max_storage_buffers_per_shader_stage >= 8
}

/// Metal can index texture arrays but cannot bind an array of storage
/// buffers. Use the same scalar timeline for the whole slab on both paths.
/// GRID_MAPPED_BINDLESS=0 keeps per-material groups for comparison.
fn mapped_bindless_supported(device: &RenderDevice) -> bool {
    use bevy::render::settings::WgpuFeatures;
    use crate::material_slabs::Switch;
    static SWITCH: Switch = Switch::for_every_gpu("GRID_MAPPED_BINDLESS");
    SWITCH.on(device)
        && device.limits().max_bindings_per_bind_group > 121
        && MappedLight::bindless_supported(device)
        && (cfg!(all(target_os = "macos", target_arch = "aarch64"))
            || device.features().contains(
                WgpuFeatures::BUFFER_BINDING_ARRAY | WgpuFeatures::STORAGE_RESOURCE_BINDING_ARRAY,
            ))
        && device.features().contains(
            WgpuFeatures::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING,
        )
        && timeline_layout_supported(device)
}

impl AsBindGroup for MappedExtension {
    type Data = (CheapProgram, bool, bool);
    type Param = <MappedLight as AsBindGroup>::Param;

    fn label() -> &'static str { "MappedLight" }

    fn bindless_slot_count() -> Option<BindlessSlabResourceLimit> {
        MappedLight::bindless_slot_count()
    }

    fn bindless_supported(device: &RenderDevice) -> bool {
        mapped_bindless_supported(device)
    }

    fn bindless_descriptor() -> Option<BindlessDescriptor> {
        let mut descriptor = MappedLight::bindless_descriptor()?;
        let resources = descriptor.resources.to_mut();
        // Preserve the full index-table stride, including the slot used to
        // release the shared buffer when the last material leaves this slab.
        if resources.len() <= TIMELINE_BINDING as usize {
            resources.resize(TIMELINE_BINDING as usize + 1, BindlessResourceType::None);
        }
        resources[TIMELINE_BINDING as usize] = BindlessResourceType::SharedBuffer;
        descriptor.buffers.to_mut().push(BindlessBufferDescriptor {
            binding_number: BindingNumber(TIMELINE_BINDING),
            bindless_index: BindlessIndex(TIMELINE_BINDING),
            size: Some(TimelineLight::min_size().get() as usize),
        });
        Some(descriptor)
    }

    fn bind_group_data(&self) -> Self::Data {
        (self.light.bind_group_data(), self.shared_timeline, self.full_weight)
    }

    fn unprepared_bind_group(
        &self,
        layout: &BindGroupLayout,
        device: &RenderDevice,
        param: &mut SystemParamItem<'_, '_, Self::Param>,
        force_no_bindless: bool,
    ) -> Result<UnpreparedBindGroup, AsBindGroupError> {
        let bindless = !force_no_bindless && mapped_bindless_supported(device);
        let mut bindings = self.light.unprepared_bind_group(layout, device, param, !bindless)?;
        if timeline_layout_supported(device) {
            let (_, _, storage_buffers) = param;
            let buffer = storage_buffers
                .get(&self.light.timeline)
                .ok_or(AsBindGroupError::RetryNextUpdate)?;
            bindings.bindings.0.push((
                TIMELINE_BINDING,
                OwnedBindingResource::Buffer(buffer.buffer.clone()),
            ));
        }
        if bindless {
            return Ok(bindings);
        }
        // Normal-mapped ornaments do not use environment reflections (read_maps).
        // Keep the sampler from the texture this material actually uses, in one
        // fragment slot. The two separate slots exceeded Metal's 16-sampler limit.
        let reflective = self.light.cube.is_some();
        debug_assert!(!reflective || self.light.normal.is_none());
        bindings.bindings.0.retain_mut(|(slot, _)| match *slot {
            NORMAL_SAMPLER_BINDING => !reflective,
            ENVIRONMENT_SAMPLER_BINDING if reflective => {
                *slot = NORMAL_SAMPLER_BINDING;
                true
            }
            ENVIRONMENT_SAMPLER_BINDING => false,
            _ => true,
        });
        Ok(bindings)
    }

    fn bind_group_layout_entries(
        device: &RenderDevice,
        force_no_bindless: bool,
    ) -> Vec<BindGroupLayoutEntry> {
        let bindless = !force_no_bindless && mapped_bindless_supported(device);
        let mut entries = MappedLight::bind_group_layout_entries(device, !bindless);
        if timeline_layout_supported(device) {
            entries.push(BindGroupLayoutEntry {
                binding: TIMELINE_BINDING,
                visibility: ShaderStages::FRAGMENT,
                ty: BindingType::Buffer {
                    ty: BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            });
        }
        if !bindless {
            entries.retain(|entry| entry.binding != ENVIRONMENT_SAMPLER_BINDING);
        }
        entries
    }
}

impl MaterialExtension for MappedExtension {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let (cheap_program, shared_timeline, full_weight) = key.bind_group_data;
        let program = match cheap_program {
            CheapProgram::None => None,
            CheapProgram::Simple => Some("GRID_SCENERY_CHEAP_SIMPLE"),
            CheapProgram::Ao => Some("GRID_SCENERY_CHEAP_AO"),
            CheapProgram::Ambient => Some("GRID_SCENERY_CHEAP_AMBIENT"),
        };
        let cheap = program.is_some_and(|program| {
            specialize_cheap(descriptor, key.mesh_key, &SHADER, Some(Face::Back), program)
        });
        if matches!(cheap_program, CheapProgram::Ambient) {
            let fragment = descriptor.fragment.as_ref();
            println!(
                "scenery_cheap ambient_pipeline admitted={cheap} key={:?} depth={:?} samples={:?} matches_shader={} defines={:?} targets={:?}",
                key.mesh_key,
                descriptor.depth_stencil,
                descriptor.multisample,
                fragment.is_some_and(|fragment| fragment.shader == SHADER),
                fragment.map(|fragment| &fragment.shader_defs),
                fragment.map(|fragment| &fragment.targets),
            );
        }
        if cheap {
            static SIMPLE: std::sync::Once = std::sync::Once::new();
            static AO: std::sync::Once = std::sync::Once::new();
            match cheap_program {
                CheapProgram::Simple => SIMPLE.call_once(|| println!("scenery_mask16 rigid_program=Simple")),
                CheapProgram::Ao => AO.call_once(|| println!("scenery_mask16 rigid_program=Ao")),
                _ => {}
            }
            return Ok(());
        }
        let reads_backing = key.mesh_key.contains(
            bevy::pbr::MeshPipelineKey::READS_VIEW_TRANSMISSION_TEXTURE,
        );
        if reads_backing && let Some(depth) = descriptor.depth_stencil.as_mut() {
            depth.depth_write_enabled = Some(true);
        }
        let Some(fragment) = descriptor
            .fragment
            .as_mut()
            .filter(|fragment| fragment.shader == SHADER)
        else {
            return Ok(());
        };
        // The mapped main-colour families have a separate clearing alpha
        // equation, including the explicitly composited glass backing path.
        // The cheap probe technique already returned with an RGBA replace.
        crate::track_grade::clear_main_colour_alpha(key.mesh_key, fragment);
        if shared_timeline {
            fragment.shader_defs.push("GRID_SHARED_TIMELINE".into());
        }
        let words = crate::dev::var("GRID_ORNAMENT_SHADER").unwrap_or_default();
        crate::foundation_backing::lighting_defs(&mut fragment.shader_defs, full_weight, &words);
        if reads_backing {
            fragment.shader_defs.push("GRID_SCENERY_GLASS_ENCODED".into());
        }
        if key.mesh_key.contains(MeshPipelineKey::MAIN_PASS_ENCODED_ENV_FILTER) {
            fragment.shader_defs.push("GRID_MAIN_PASS_ENCODED_ENV_FILTER".into());
        }
        let has = |name: &str| {
            descriptor
                .vertex
                .shader_defs
                .iter()
                .any(|def| matches!(def, ShaderDefVal::Bool(key, true) if key == name))
        };
        if !(has("VERTEX_POSITIONS") && has("VERTEX_NORMALS") && has("VERTEX_UVS_A"))
            || ["PREPASS_PIPELINE", "MORPH_TARGETS", "MESHLET_MESH_MATERIAL_PASS"]
                .into_iter()
                .any(has)
        {
            return Ok(());
        }
        let has_basis =
            layout.0.contains(SOURCE_TANGENT.id) || layout.0.contains(SOURCE_BINORMAL.id);
        // A skinned section uses the engine's bent normal. The source basis
        // has its own vertex program, which does not bend.
        if has_basis && has("SKINNED") {
            return Ok(());
        }
        if !has_basis {
            fragment
                .shader_defs
                .push("GRID_SOURCE_ORNAMENT_LIGHT".into());
        } else if [
            "VERTEX_UVS_B",
            "VERTEX_COLORS",
            "VERTEX_OUTPUT_INSTANCE_INDEX",
        ]
        .into_iter()
        .all(has)
            && !has("VERTEX_TANGENTS")
            && layout.0.contains(SOURCE_TANGENT.id)
            && layout.0.contains(SOURCE_BINORMAL.id)
            && track_surface::specialize_basis(&mut descriptor.vertex, layout)?
        {
            fragment
                .shader_defs
                .push("GRID_SOURCE_ORNAMENT_LIGHT".into());
            fragment
                .shader_defs
                .push("GRID_MAPPED_ORNAMENT_BASIS".into());
        }
        Ok(())
    }
}

pub(crate) fn main_view_encoded_filter() -> bool {
    crate::dev::var("GRID_DIAGNOSTIC_SCENERY_CUBE_FILTER").as_deref() != Ok("legacy")
}

#[derive(Resource)]
pub(crate) struct Bindings {
    pub(crate) fixed_atlas: Option<Terms>,
    ordinary: BTreeMap<String, MappedLight>,
    route_cheap: BTreeMap<String, MappedLight>,
}

impl Bindings {
    pub(crate) fn bind_banks(
        &mut self,
        maps: &BTreeMap<String, Maps>,
        textures: &BTreeMap<String, Handle<Image>>,
        views: &mut Views,
        images: &mut Assets<Image>,
    ) {
        self.ordinary.retain(|name, material| {
            if !material.scene_pair {
                return true;
            }
            let Some([diffuse, mask]) = maps.get(name)
                .and_then(|m| m.bank.bind(textures, views, images))
            else {
                return false;
            };
            material.encoded_diffuse = Some(diffuse);
            material.specular = Some(mask);
            material.light.lobe.w = 1.;
            true
        });
    }

    pub(crate) fn mesh_light(&self, name: &str) -> Option<(Terms, Option<Handle<Image>>)> {
        let material = self.ordinary.get(name).filter(|material| material.mesh_coverage)?;
        Some((material.light.clone(), material.specular.clone()))
    }
}

/// One base may feed several source shaders. Register each mapped material
/// once, when it is created, rather than once per placement.
#[derive(Resource, Default)]
pub(crate) struct NightEmissionCopies(Vec<(AssetId<StandardMaterial>, Handle<MappedMaterial>)>);

impl NightEmissionCopies {
    fn register(&mut self, source: AssetId<StandardMaterial>, copy: &Handle<MappedMaterial>) {
        self.0.push((source, copy.clone()));
    }
}

/// Base description used by the original ornament shadow proxy during fades.
#[derive(Component)]
pub(crate) struct ShadowBase(pub Handle<StandardMaterial>);

pub(crate) fn register_cheap_module(app: &mut App) -> Result<(), bevy::asset::InvalidGenerationError> {
    // The shader cache resolves imports before evaluating the material defines.
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        CHEAP_SHADER.id(),
        Shader::from_wgsl(include_str!("static_scenery_cheap.wgsl"), "grid_static_scenery_cheap.wgsl"),
    )
}

fn fixed_emissive_inputs(
    root: &Path,
    maps: &BTreeMap<String, Maps>,
    textures: &BTreeMap<String, Handle<Image>>,
) -> Result<BTreeMap<String, CubeEmission>, Box<dyn std::error::Error>> {
    let bytes = crate::scene_load::read(&root.join("shaderpack/shaderpack.pssg"))?;
    let pack = pssg::read_tree(&bytes)?;
    let available: std::collections::BTreeSet<_> = maps.values()
        .filter_map(|map| map.packed_emissive_group.as_deref())
        .collect();
    let groups: std::collections::BTreeSet<_> = available.into_iter()
        .filter(|group| rigid_cheap_pass(&pack, group, group.trim_end_matches("_scenery")))
        .collect();
    Ok(maps.iter().filter_map(|(name, map)| {
        let group = map.packed_emissive_group.as_deref()?;
        if !groups.contains(group) {
            return None;
        }
        let image = Some(textures.get(map.emission.as_ref()?)?.clone());
        let ao = if map.emissive_program == Some(EmissiveProgram::SimpleAo) {
            Some(textures.get(map.ao.as_ref()?)?.clone())
        } else {
            None
        };
        // The fixed ripple constructor publishes EmissiveTime=3. The cheap
        // pass uses (EmissiveTime / 3) * the material's saved power.
        let gain = map.ripple_power.unwrap_or(1.);
        let fixed_fill = matches!(map.emissive_program, Some(EmissiveProgram::SimpleFixed | EmissiveProgram::Lod));
        Some((name.clone(), CubeEmission { image, ao, gain, fixed_fill, two_sided: false }))
    }).collect())
}

pub(crate) fn install(
    app: &mut App,
    root: &Path,
    route: &Route,
    maps: &BTreeMap<String, Maps>,
    ambient_main: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let control = crate::dev::var("GRID_MAPPED_ORNAMENT");
    let authored_emissive = crate::dev::var("GRID_DIAGNOSTIC_SCENERY_EMISSIVE").as_deref() != Ok("legacy")
        && crate::dev::var("GRID_OBJECT_EMISSIVE").as_deref() != Ok("off");
    if maps.is_empty() || control.as_deref() == Ok("off") {
        return Ok(());
    }
    let environment = Environment::for_route(root, route)?;
    let loading = app.world().contains_resource::<crate::car_reflections::SceneryEnvironment>()
        .then(|| LoadingLight::from_lighting(&environment.lighting))
        .flatten();
    let legacy_trial = crate::water_probe::scenery_cheap_trial();
    if let Some(loading) = loading.filter(|_| legacy_trial) {
        println!("scenery_cheap loading={} inputs={loading:?}", environment.lighting_file);
        app.insert_resource(loading);
    }
    let mode = environment.mode();
    let legacy_plain = legacy_plain_scenery();
    let source_night = app.world().contains_resource::<crate::night_lights::SourceNight>();
    // A forced night has one fixed light, as a day route has.
    let clock = mode == Mode::Timeline;
    if mode == Mode::ForcedNight && !source_night
        || clock
            && !app
                .world()
                .contains_resource::<crate::timeline_lighting::TimelineLighting>()
    {
        println!("mapped_ornament skipped mode={:?}", environment.mode());
        return Ok(());
    }
    let Some(mut light) = Terms::from_lighting(&environment.lighting) else {
        println!(
            "mapped_ornament skipped invalid fixed light source={}",
            environment.lighting_file
        );
        return Ok(());
    };
    if clock {
        light.direction.w = 0.;
    }
    let bytes = grid_formats::game_fs::read(root.join(route.track_file("patchup_ot.pssg")))?;
    let tree = pssg::read_tree(&bytes)?;
    if ambient_main {
        ambient_main::install(app, root, &tree, maps, &light)?;
    }
    // Only the fixed-light packed cube owns this path. The clock-driven
    // writer has a different material table and its own illumination.
    let packed_emissive = authored_emissive
        && mode == Mode::None
        && app.world().contains_resource::<Producer>()
        && crate::dev::var("GRID_DIAGNOSTIC_PACKED_EMISSIVE").as_deref() != Ok("off");
    let expected: std::collections::BTreeSet<_> = maps
        .values()
        .filter(|maps| if maps.ripple_power.is_some() {
            packed_emissive || (!clock && authored_emissive && !legacy_plain)
        } else {
            authored_emissive || maps.emissive_program.is_none()
        })
        .flat_map(|maps| [
            &maps.normal, &maps.ao, &maps.specular, &maps.emission, &maps.barrier_diffuse,
            if clock { &maps.clocked_specular } else { &None },
        ])
        .filter_map(Option::as_deref)
        .collect();
    let mut loaded = BTreeMap::new();
    {
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        for tex in texture::read_textures(&tree)? {
            let id = String::from_utf8_lossy(tex.id);
            if expected.contains(id.as_ref()) {
                let sampler = crate::osd_scene::sampler(texture::wrap(&tree, tex.id)?);
                let image = crate::texture_upload::image_linear(
                    &tex.validated_dds().0,
                    sampler,
                    RenderAssetUsages::default(),
                )?;
                loaded.insert(id.into_owned(), images.add(image));
            }
        }
    }
    // The packed writers read the same route texture handles, but preserve code
    // values independently of the ordinary mask-16 and reflective AO bindings.
    if mode == Mode::None
        && app.world().contains_resource::<Producer>()
        && let Some(light) = LoadingLight::from_lighting(&environment.lighting)
    {
        let ao_by_material = maps.iter()
            .filter_map(|(name, maps)| {
                let kind = maps.vehicle_ao?;
                let ao = loaded.get(maps.ao.as_ref()?)?.clone();
                Some((name.clone(), (kind, ao)))
            })
            .collect();
        let ambient_by_material = maps.iter()
            .filter_map(|(name, maps)| Some((name.clone(), maps.cheap_ambient?)))
            .collect();
        let mut emissive_by_material = if packed_emissive && maps.values().any(|m| m.packed_emissive_group.is_some()) {
            fixed_emissive_inputs(root, maps, &loaded).unwrap_or_else(|error| {
                eprintln!("vehicle packed emissive technique unavailable: {error}");
                BTreeMap::new()
            })
        } else {
            BTreeMap::new()
        };
        if crate::dev::var("GRID_VEHICLE_PACKED_FILL").as_deref() != Ok("off") {
            emissive_by_material.extend(maps.iter().filter_map(|(name, maps)| {
                let fill = maps.cube_fill?;
                let (fixed_fill, two_sided) = (fill != CubeFill::Waving, fill == CubeFill::TwoSided);
                Some((name.clone(), CubeEmission { image: None, ao: None, gain: 0., fixed_fill, two_sided }))
            }));
        }
        app.insert_resource(Sources { light, ao_by_material, ambient_by_material, emissive_by_material });
    }
    if clock && timeline::requested(app) {
        let materials = maps.iter().filter_map(|(name, maps)| {
            let lookup = |id: &Option<String>| loaded.get(id.as_ref()?).cloned();
            let material = if maps.plain_simple {
                timeline::Input::Ao(lookup(&maps.ao)?)
            } else {
                timeline::Input::Night {
                    emission: lookup(&maps.emission)?,
                    power: maps.night_power?,
                }
            };
            Some((name.clone(), material))
        }).collect();
        let scales = environment.lighting.scalar("objectao_scale")
            .zip(environment.lighting.scalar("fixedao_scale"));
        if let Some((ao, fixed_ao)) = scales
            && let Err(error) = timeline::install(app, root, [ao, fixed_ao], materials)
        {
            eprintln!("vehicle_packed_timeline refused: {error}");
        }
    }
    // Use the shared static scene map when present. A car-centred probe has
    // different geometry and is unsuitable for fixed scenery.
    let world = app.world();
    let cube = world
        .get_resource::<crate::car_reflections::SceneryEnvironment>()
        .map(|environment| environment.0.clone());
    let mut route_cheap = BTreeMap::new();
    if let Some(loading) = loading.filter(|_| !legacy_trial && control.as_deref() != Ok("mapped")) {
        let programs = (|| {
            let bytes = crate::scene_load::read(&root.join("shaderpack/shaderpack.pssg"))?;
            Ok::<_, Box<dyn std::error::Error>>(rigid_loading_programs(&pssg::read_tree(&bytes)?))
        })().unwrap_or_else(|error| {
            eprintln!("scenery mask-16 technique metadata unavailable: {error}");
            [CheapProgram::None; 2]
        });
        for (name, maps) in maps.iter().filter(|(_, maps)| maps.plain_simple && !maps.fixed_reflector) {
            let ao = maps.ao.as_ref().and_then(|id| loaded.get(id)).cloned();
            if maps.ao.is_some() && ao.is_none() {
                continue;
            }
            let cheap_program = programs[usize::from(ao.is_some())];
            if cheap_program == CheapProgram::None {
                continue;
            }
            route_cheap.insert(name.clone(), MappedLight {
                light: light.clone(),
                glass: false,
                normal: None,
                ao,
                specular: None,
                cube: None,
                emission: None,
                mesh_coverage: false,
                encoded_diffuse: None,
                scene_pair: false,
                cheap_program,
                loading,
                ambient_addend: Vec4::ZERO,
                timeline: TIMELINE_LIGHT,
            });
        }
    }
    let bindings: BTreeMap<_, _> = maps
        .iter()
        .filter_map(|(name, maps)| {
            // A waving emitter shows its map at EmissiveTime 3, which the
            // original sets once (0x96E430), so only where no clock runs.
            if maps.ripple_power.is_some() && (legacy_plain || !authored_emissive || clock) {
                return None;
            }
            if !maps.mapped && control.as_deref() == Ok("mapped") {
                return None;
            }
            // Under a running clock barriers and reflectors take the ordinary
            // fixed-fill path: same formula, the maps in their original space.
            let clocked = (maps.barrier || maps.fixed_reflector) && clock;
            if clocked && (legacy_plain || maps.bank.external()) {
                return None;
            }
            let lookup = |name: &Option<String>| loaded.get(name.as_ref()?).cloned();
            let normal = maps.mapped.then(|| lookup(&maps.normal)).flatten();
            let ao = (!maps.mesh_coverage).then(|| lookup(&maps.ao)).flatten();
            let specular = lookup(if clocked && maps.fixed_reflector { &maps.clocked_specular } else { &maps.specular });
            let emission = lookup(&maps.emission);
            if maps.emissive_program.is_some() && (!authored_emissive || emission.is_none()) {
                return None;
            }
            let encoded_diffuse = if maps.barrier && !clocked {
                if maps.scene_pair() {
                    if maps.environment != [0.; 3] || maps.ao.is_some() {
                        return None;
                    }
                    // Both slots are finalized together in setup.
                    None
                } else {
                    specular.as_ref()?;
                    Some(lookup(&maps.barrier_diffuse)?)
                }
            } else {
                None
            };
            if (maps.night_power.is_some() || maps.ripple_power.is_some()) && emission.is_none() {
                return None;
            }
            if (maps.mapped && normal.is_none())
                || (!maps.mesh_coverage && maps.ao.is_some() && ao.is_none())
                || (maps.specular.is_some() && specular.is_none())
            {
                return None;
            }
            let mut light = light.clone();
            let probe = if maps.environment == [0.; 3] {
                None
            } else {
                if !maps.fixed_reflector || clocked {
                    specular.as_ref()?;
                }
                Some(cube.as_ref()?.clone())
            };
            // Every program that reads the cube doubles the lobe above half mask.
            let environment_gain = if legacy_plain && !maps.glass && !maps.reflective_simple() { 1. } else { 2. };
            light.environment = (Vec3::from_array(maps.environment) * environment_gain)
                .extend(f32::from(probe.is_some()));
            if let Some(power) = maps.night_power {
                let time = if mode == Mode::ForcedNight { crate::object_materials::FORCED_NIGHT_EMISSIVE_TIME } else { 0. };
                light.night = Vec4::new(power, time, 0., 1.);
            } else if let Some(power) = maps.ripple_power {
                light.night = Vec4::new(power, 3., 0., 1.);
            } else if let Some(program) = maps.emissive_program {
                light.night = Vec4::new(program.gain(), maps.catseyes_power.unwrap_or(0.), 0., -1.);
            }
            if maps.plain_fill == Some(PlainFill::Full) || maps.ripple_power.is_some() {
                light.controls.z = 1.;
            }
            light.night.z = if clocked {
                0.
            } else if maps.fixed_reflector {
                -2.
            } else if probe.is_some() && maps.reflective_simple() {
                -1.
            } else {
                f32::from(maps.glass)
            };
            // The authored barrier uses fixed fill and current screen lighting.
            // Other ornaments use one for a bound AO map and zero for fixed fill.
            light.controls.w = if maps.barrier && !clocked { -1. } else { f32::from(ao.is_some()) };
            light.lobe.w = f32::from(specular.is_some());
            let cheap_program = if maps.cheap_ambient.is_some() {
                CheapProgram::Ambient
            } else if !legacy_trial || loading.is_none() || maps.glass || maps.mapped
                || maps.mesh_coverage || maps.night_power.is_some() || maps.emissive_program.is_some()
            {
                CheapProgram::None
            } else if ao.is_some() {
                CheapProgram::Ao
            } else {
                CheapProgram::Simple
            };
            Some((
                name.clone(),
                MappedLight {
                    light,
                    glass: maps.glass,
                    normal,
                    ao,
                    specular,
                    cube: probe,
                    emission,
                    mesh_coverage: maps.mesh_coverage,
                    encoded_diffuse,
                    scene_pair: maps.scene_pair() && !clocked,
                    cheap_program,
                    loading: loading.filter(|_| legacy_trial).unwrap_or_default(),
                    ambient_addend: maps.cheap_ambient.unwrap_or_default().extend(0.),
                    timeline: TIMELINE_LIGHT,
                },
            ))
        })
        .collect();
    println!(
        "mapped_ornament bound_definitions={} source_definitions={}",
        bindings.len(),
        maps.len()
    );
    // These keep the engine's own material: a map is missing, or the clock
    // cannot drive them.
    let refused: Vec<_> = maps.iter()
        .filter(|(name, maps)| maps.cheap_ambient.is_none() && !bindings.contains_key(*name))
        .map(|(name, _)| name.trim_start_matches("objects/"))
        .collect();
    if !refused.is_empty() {
        println!("mapped_ornament refused={} {}", refused.len(), refused.join(","));
    }
    if bindings.is_empty() && route_cheap.is_empty() {
        return Ok(());
    }
    track_surface::register_basis(app)?;
    let shader = crate::night_lights::receiver_shader(
        app,
        include_str!("mapped_ornament.wgsl"),
        "grid_mapped_ornament.wgsl",
    )?;
    app.world_mut().resource_mut::<Assets<Shader>>().insert(SHADER.id(), shader)?;
    insert_timeline_buffer(app)?;
    // Animated UV1 is not an AO channel. Reuse fixed fill, the specular
    // lobe and fog only where the route does not require a clock update.
    let fixed_atlas = (!clock && authored_emissive
        && crate::dev::var("GRID_DIAGNOSTIC_ATLAS_LIGHT").as_deref() != Ok("legacy"))
        .then(|| {
            let mut terms = light;
            terms.lobe.w = 1.;
            terms
        });
    app.insert_resource(Bindings { ordinary: bindings, route_cheap, fixed_atlas })
        .init_resource::<SharedTimeline>()
        .add_plugins(MaterialPlugin::<MappedMaterial>::default())
        .init_resource::<NightEmissionCopies>()
        .add_systems(PostStartup, attach)
        .add_systems(PostUpdate, (sync_night_emission, night_scale));
    Ok(())
}

#[expect(clippy::too_many_arguments, clippy::type_complexity)] // Separate ECS borrows for material attachment.
pub(crate) fn attach(
    mut commands: Commands,
    bindings: Res<Bindings>,
    start: Option<Res<crate::StartLights>>,
    mut images: ResMut<Assets<Image>>,
    witness: Option<Res<crate::ornament_phase_witness::Witness>>,
    device: Res<RenderDevice>,
    meshes: Res<Assets<Mesh>>,
    standard: Res<Assets<StandardMaterial>>,
    mut mapped: ResMut<Assets<MappedMaterial>>,
    mut night: ResMut<NightEmissionCopies>,
    mut shared: ResMut<SharedTimeline>,
    night_sources: Option<Res<crate::object_materials::NightEmissive>>,
    parts: Query<(
        Entity,
        &SourcePart,
        Option<&Name>,
        &Mesh3d,
        &MeshMaterial3d<StandardMaterial>,
        Option<&crate::water_probe::SceneryOrnament>,
    )>,
) {
    if !track_surface::normal_layout_supported(&device) {
        println!("mapped_ornament skipped device layout limits");
        return;
    }
    shared.supported = timeline_layout_supported(&device);
    // Night colours without the time factor, for copies that take the
    // scale from TIMELINE_LIGHT instead of a rewrite as the clock runs.
    let night_colours: BTreeMap<_, _> = night_sources
        .iter()
        .flat_map(|night| &night.materials)
        .filter(|(_, emissive)| emissive.night)
        .map(|(handle, emissive)| (handle.id(), crate::object_materials::night_colour(emissive)))
        .collect();
    let mut handles = BTreeMap::new();
    let mut count = 0;
    let mut matched = 0;
    let mut missing_basis = 0;
    let mut simple = 0;
    let mut static_emissive = 0;
    let mut night_emissive = 0;
    let mut glass = 0;
    let mut reflective_ao = 0;
    let mut fixed_count = 0;
    let mut cheap_ambient_clones = 0;
    let owner = crate::dev::var("GRID_DIAGNOSTIC_ORNAMENT_OWNER").ok();
    for (entity, source, name, mesh, material, route_ornament) in &parts {
        let cheap = route_ornament.and_then(|_| bindings.route_cheap.get(&source.0));
        let Some(extension) = cheap.or_else(|| bindings.ordinary.get(&source.0)) else {
            continue;
        };
        let ambient = extension.cheap_program == CheapProgram::Ambient;
        // A main-view colour pair does not qualify a probe writer.
        if extension.mesh_coverage || (ambient && route_ornament.is_none())
            || (extension.scene_pair && (route_ornament.is_some()
                || extension.encoded_diffuse.is_none() || extension.specular.is_none()))
        {
            continue;
        }
        matched += 1;
        let Some(mesh) = meshes.get(&mesh.0) else {
            continue;
        };
        if extension.normal.is_some() && mesh.attribute(SOURCE_TANGENT).is_none() {
            missing_basis += 1;
            continue;
        }
        if extension.ao.is_some() && mesh.attribute(Mesh::ATTRIBUTE_UV_1).is_none() {
            continue;
        }
        let Some(base) = standard.get(&material.0).filter(|base| {
            !base.unlit && if extension.glass {
                base.alpha_mode == AlphaMode::Blend
            } else {
                matches!(base.alpha_mode, AlphaMode::Opaque | AlphaMode::Mask(_))
            }
        }) else {
            continue;
        };
        if (ambient || cheap.is_some() || extension.scene_pair) && (base.base_color_texture.is_none()
            || mesh.attribute(Mesh::ATTRIBUTE_UV_0).is_none())
        {
            continue;
        }
        if ambient {
            println!(
                "scenery_cheap ambient_clone name={:?} material={} vertices={} indices={} alpha={:?} cull={:?} diffuse={:?} addend={:?}",
                name.map(Name::as_str),
                source.0,
                mesh.count_vertices(),
                mesh.indices().map_or(0, |indices| indices.len()),
                base.alpha_mode,
                base.cull_mode,
                base.base_color_texture.as_ref().map(Handle::id),
                extension.ambient_addend,
            );
        }
        let selected = witness.is_some()
            && owner.as_deref() == name.map(Name::as_str)
            && owner.is_some() && route_ornament.is_none() && !extension.glass
            && extension.light.night.w == 0. && extension.ao.is_some()
            && matches!(base.alpha_mode, AlphaMode::Mask(_));
        // The base owns the diffuse image, not the source shader's specular
        // mask, emission, or lighting constants.
        let key = (material.0.id(), source.0.as_str(), selected, cheap.is_some());
        let handle = handles.entry(key).or_insert_with(|| {
            let mut base = base.clone();
            let is_night_emissive = extension.light.night.w > 0.5;
            if extension.glass {
                // Queue a backing read and composite its colour in the fragment.
                base.alpha_mode = AlphaMode::Opaque;
                base.specular_transmission = 1.;
            }
            if is_night_emissive {
                base.alpha_mode = AlphaMode::Mask(128. / 255.);
            }
            // The shader rebuilds Bevy's emissive as (colour * scale) * map,
            // so only the map path it repeats (UV0, no parallax) qualifies.
            let shared_night = (is_night_emissive && shared.supported
                && base.emissive_texture.is_some() && base.depth_map.is_none()
                && base.emissive_channel == bevy::mesh::UvChannel::Uv0)
                .then(|| night_colours.get(&material.0.id()).copied())
                .flatten();
            if let Some(colour) = shared_night {
                base.emissive = colour;
            }
            if let Some(diffuse) = &extension.encoded_diffuse {
                base.base_color_texture = Some(diffuse.clone());
                if extension.light.controls.w < 0. {
                    base.alpha_mode = AlphaMode::Mask((63.0_f32 / 255.).next_up());
                }
            }
            let mut extension = extension.clone();
            if shared_night.is_some() {
                extension.light.night.w = 2.;
            }
            if base.base_color_texture.is_none() {
                extension.cheap_program = CheapProgram::None;
            }
            if selected && let Some(witness) = &witness {
                let [width, height] = witness.extent();
                extension.light.night.x = -(width as f32);
                extension.light.night.y = -(height as f32);
                println!("ornament_phase_witness selected={} material={}", name.unwrap().as_str(), source.0);
            }
            let board = start.as_deref().filter(|lights| {
                material.0 == lights.material && extension.emission.is_some()
            });
            let full_weight = extension.light.full_weight();
            let extension = MappedExtension { light: extension, shared_timeline: shared.supported, full_weight };
            let handle = mapped.add(MappedMaterial { base, extension });
            if let Some(lights) = board {
                lights.bind_writer(&mut commands, &mut images, &mut mapped, &handle, |writer| {
                    (writer.extension.light.emission.as_mut().expect("start-light emission"), Some(&mut writer.base))
                });
            }
            if is_night_emissive && shared_night.is_none() {
                night.register(material.0.id(), &handle);
            }
            handle
        });
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert((
                MeshMaterial3d(handle.clone()),
                ShadowBase(material.0.clone()),
            ));
        count += 1;
        cheap_ambient_clones += usize::from(ambient);
        simple += usize::from(extension.normal.is_none());
        static_emissive += usize::from(extension.light.night.w < 0.);
        night_emissive += usize::from(extension.light.night.w > 0.5);
        glass += usize::from(extension.glass);
        fixed_count += usize::from(extension.light.night.z < -1.5);
        reflective_ao += usize::from(extension.light.night.w == 0.
            && !extension.glass && extension.normal.is_none() && extension.ao.is_some() && extension.cube.is_some());
    }
    if crate::water_probe::authored_scenery_cheap() {
        println!("scenery_cheap ambient_clones={cheap_ambient_clones}");
    }
    println!(
        "mapped_ornament attached_draws={count} materials={} matched={matched} missing_basis={missing_basis} simple_draws={simple} source_static_emissive_draws={static_emissive} source_night_emissive_draws={night_emissive} source_glass_draws={glass} bound_reflective_ao={reflective_ao} fixed_fill={fixed_count} shared_timeline={}",
        handles.len(),
        shared.supported,
    );
}

/// Row 671: a bent section keeps the look of the prop it came from. Its group
/// has the rigid family's pixel programs, and no track has one that falls back
/// to the engine's own material.
#[cfg(test)]
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn bent_sections_are_lit_like_their_props() {
    let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
    let bytes = grid_formats::game_fs::read(root.join("shaderpack/shaderpack.pssg")).unwrap();
    let pack = &pssg::read_tree(&bytes).unwrap();
    let nodes = |name: &'static [u8]| (0..pack.nodes.len()).filter(move |&i| pack.name(i) == name);
    let code = |program: &[u8]| {
        let program = program.strip_prefix(b"#").unwrap();
        let program = nodes(b"SHADERPROGRAM").find(|&i| pack.string(i, b"id").unwrap() == program).unwrap();
        (0..pack.nodes.len())
            .find(|&i| pack.nodes[i].data.is_some()
                && pack.nodes[i].parent.and_then(|p| pack.nodes[p].parent) == Some(program))
            .and_then(|i| pack.nodes[i].data).unwrap().to_vec()
    };
    let pixels = |group: &str| {
        let group = nodes(b"SHADERGROUP").find(|&i| pack.string(i, b"id").unwrap() == group.as_bytes()).unwrap();
        nodes(b"SHADERGROUPPASS").filter(|&i| pack.nodes[i].parent == Some(group)).map(|i| {
            (pack.integer(i, b"passConfigMask").unwrap(), code(pack.string(i, b"fragmentProgram").unwrap()))
        }).collect::<BTreeMap<_, _>>()
    };
    let families = ["object_simple", "object_barrier", "object_simple_night_emissive"];
    for family in families {
        let skin = format!("{family}_skin");
        assert_eq!(rigid_family(format!("{skin}.fx").as_bytes()), format!("{family}.fx").as_bytes());
        assert_eq!(pixels(&skin), pixels(family), "{skin}");
    }
    let mut sections = 0;
    let folders = |dir: std::path::PathBuf| std::fs::read_dir(dir).unwrap()
        .map(|entry| entry.unwrap().path()).filter(|path| path.is_dir()).collect::<Vec<_>>();
    for track in folders(root.join("tracks")).into_iter().flat_map(folders) {
        let Ok(bytes) = grid_formats::game_fs::read(track.join("objects.pssg")) else { continue };
        let tree = pssg::read_tree(&bytes).unwrap();
        let maps = read_maps(&tree).unwrap();
        for record in material::read_constants(&tree).unwrap() {
            if record.group.ends_with(b"_skin.fx") {
                let name = format!("objects/{}", String::from_utf8_lossy(record.shader));
                assert!(maps.contains_key(&name), "{}: {name}", track.display());
                sections += 1;
            }
        }
    }
    assert!(sections > 0);
}

/// Which scenery groups of all tracks still have no program
/// of the original here. Cloth, light shafts, the laser and the animated signs
/// have materials of their own; `object_simple_tint` has no group in the
/// shaderpack.
#[cfg(test)]
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn every_scenery_group_has_its_program() {
    let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
    let folders = |dir: std::path::PathBuf| std::fs::read_dir(dir).unwrap()
        .map(|entry| entry.unwrap().path()).filter(|path| path.is_dir()).collect::<Vec<_>>();
    let elsewhere: [&[u8]; 8] = [
        b"cloth.fx", b"cloth_front.fx", b"cloth_back.fx", b"god_rays.fx", b"god_rays_single_sided.fx",
        b"object_laser.fx", b"object_animated_emissive.fx", b"object_simple_tint.fx",
    ];
    let mut left = BTreeMap::<String, usize>::new();
    let mut admitted = BTreeMap::<String, usize>::new();
    for track in folders(root.join("tracks")).into_iter().flat_map(folders) {
        // The garages have their own surfaces (mapped_ornament/garage.rs).
        if track.parent().unwrap().ends_with("frontend") {
            continue;
        }
        let Ok(bytes) = grid_formats::game_fs::read(track.join("objects.pssg")) else { continue };
        let tree = pssg::read_tree(&bytes).unwrap();
        let maps = read_maps(&tree).unwrap();
        for record in material::read_constants(&tree).unwrap() {
            let name = format!("objects/{}", String::from_utf8_lossy(record.shader));
            let group = String::from_utf8_lossy(record.group).into_owned();
            if maps.contains_key(&name) {
                *admitted.entry(group).or_default() += 1;
            } else if !elsewhere.contains(&record.group) {
                *left.entry(format!("{} {group} {name}", track.file_name().unwrap().display())).or_default() += 1;
            }
        }
    }
    println!("admitted {admitted:?}");
    assert!(left.is_empty(), "no program for {left:#?}");
    assert_eq!((admitted["object_lod.fx"], admitted["object_projected.fx"]), (482, 122));
}

/// Haruna's signs with cat's eyes carry the lamps' gain of their material:
/// 3, one post 2. No other emitter has one.
#[cfg(test)]
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn only_cats_eyes_carry_the_lamps_gain() {
    let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
    let bytes = grid_formats::game_fs::read(root.join("tracks/japan/haruna/objects.pssg")).unwrap();
    let maps = read_maps(&pssg::read_tree(&bytes).unwrap()).unwrap();
    let mut signs = 0;
    for (name, maps) in &maps {
        match maps.emissive_program {
            Some(EmissiveProgram::Catseyes) => {
                let power = if name == "objects/pole_b_01" { 2. } else { 3. };
                assert_eq!(maps.catseyes_power, Some(power), "{name}");
                signs += 1;
            }
            _ => assert_eq!(maps.catseyes_power, None, "{name}"),
        }
    }
    assert_eq!(signs, 37);
}

#[cfg(test)]
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn packed_emission_requires_the_actual_maps_and_pass() {
    let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
    // Fixed: 19 boards and signs, and the lit cone without an occlusion map.
    for (track, ao, fixed, ripple) in [("japan/shibuya", 68, 20, 4), ("europe/le_mans", 11, 1, 0)] {
        let dir = root.join("tracks").join(track);
        let bytes = grid_formats::game_fs::read(dir.join("objects.pssg")).unwrap();
        let maps = read_maps(&pssg::read_tree(&bytes).unwrap()).unwrap();
        let bank = grid_formats::game_fs::read(dir.join("patchup_ot.pssg")).unwrap();
        let textures = texture::read_textures(&pssg::read_tree(&bank).unwrap())
            .unwrap()
            .into_iter()
            .map(|tex| {
                (
                    String::from_utf8_lossy(tex.id).into_owned(),
                    Handle::default(),
                )
            })
            .collect();
        let inputs = fixed_emissive_inputs(&root, &maps, &textures).unwrap();
        assert_eq!(inputs.len(), ao + fixed + ripple, "{track}");
        assert_eq!(inputs.values().filter(|v| v.ao.is_some()).count(), ao);
        assert_eq!(inputs.values().filter(|v| v.fixed_fill).count(), fixed);
        // A unit-power ripple and an ordinary emitter both have gain one.
        // Check the family separately, then verify every gain against the
        // saved material, including ripples outside the recorded cube face.
        let tree = pssg::read_tree(&bytes).unwrap();
        let mut powers = Vec::new();
        for row in material::read_constants(&tree).unwrap() {
            if !matches!(
                row.group,
                b"object_emissive_ripple.fx" | b"object_emissive_ripple_instanced.fx"
            ) {
                continue;
            }
            let key = format!("objects/{}", String::from_utf8_lossy(row.shader));
            let power = row.values[b"EmissivePower".as_slice()][0];
            let input = &inputs[&key];
            assert!(input.ao.is_none() && !input.fixed_fill);
            assert_eq!(input.gain.to_bits(), power.to_bits(), "{key}");
            powers.push(power);
        }
        assert_eq!(powers.len(), ripple);
        if ripple != 0 {
            powers.sort_by(f32::total_cmp);
            assert_eq!(powers, [0.8, 0.8, 1., 1.]);
        }
        let mut missing = textures;
        let (name, _) = inputs.iter().find(|(_, v)| v.ao.is_some()).unwrap();
        missing.remove(maps[name].ao.as_ref().unwrap());
        assert!(
            !fixed_emissive_inputs(&root, &maps, &missing)
                .unwrap()
                .contains_key(name)
        );
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn ordinary_emissive_variants_resolve_their_authored_bindings() {
    let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
    for (track, near, lod) in [("japan/shibuya", 68, 18), ("europe/le_mans", 11, 0)] {
        let bytes = grid_formats::game_fs::read(root.join("tracks").join(track).join("objects.pssg")).unwrap();
        let tree = pssg::read_tree(&bytes).unwrap();
        let maps = read_maps(&tree).unwrap();
        let count = |program| maps.values().filter(|map| map.emissive_program == Some(program)).count();
        assert_eq!(count(EmissiveProgram::SimpleAo), near, "{track}");
        assert_eq!(count(EmissiveProgram::Lod), lod, "{track}");
    }
}

/// The dusk and night blend samples the standard lighting path. Keep its
/// material copy synchronized with the emissive intensity of its source.
fn sync_night_emission(
    sources: Res<Assets<StandardMaterial>>,
    copies: Res<NightEmissionCopies>,
    mut materials: ResMut<Assets<MappedMaterial>>,
) {
    for (original, copy) in &copies.0 {
        let (Some(source), Some(target)) = (sources.get(*original), materials.get(copy)) else {
            continue;
        };
        if source.emissive != target.base.emissive
            && let Some(mut target) = materials.get_mut(copy)
        {
            target.base.emissive = source.emissive;
        }
    }
}

#[test]
fn night_updates_reach_each_mask_sharing_a_base() {
    use bevy::ecs::system::RunSystemOnce;

    let mut world = World::new();
    let mut sources = Assets::<StandardMaterial>::default();
    let mut materials = Assets::<MappedMaterial>::default();
    let mut images = Assets::<Image>::default();
    let source = sources.add(StandardMaterial::default());
    let mut copies = NightEmissionCopies::default();
    let mut make_copy = || {
        let mask = images.add(Image::default());
        let copy = materials.add(MappedMaterial {
            base: sources.get(&source).unwrap().clone(),
            extension: MappedExtension {
                light: MappedLight { specular: Some(mask.clone()), ..default() },
                shared_timeline: false,
                full_weight: false,
            },
        });
        (copy, mask)
    };
    let variants = [make_copy(), make_copy()];
    let (unrelated, _) = make_copy();
    for (copy, _) in &variants {
        copies.register(source.id(), copy);
    }
    let initial = materials.get(&unrelated).unwrap().base.emissive;
    world.insert_resource(sources);
    world.insert_resource(materials);
    world.insert_resource(copies);
    for colour in [LinearRgba::rgb(3., 1., 0.25), initial] {
        world.resource_mut::<Assets<StandardMaterial>>().get_mut(&source).unwrap().emissive = colour;
        world.run_system_once(sync_night_emission).unwrap();
        let materials = world.resource::<Assets<MappedMaterial>>();
        for (copy, mask) in &variants {
            let material = materials.get(copy).unwrap();
            assert_eq!(material.base.emissive, colour);
            assert_eq!(material.extension.light.specular.as_ref(), Some(mask));
        }
        assert_eq!(materials.get(&unrelated).unwrap().base.emissive, initial);
    }
}

/// The night-emissive scale in TIMELINE_LIGHT (`extra.z`, written when
/// `flags.w` is set), for the copies whose `night.w` is 2.
fn night_scale(
    night: Option<Res<crate::object_materials::NightEmissive>>,
    mut shared: ResMut<SharedTimeline>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let Some(night) = night.filter(|_| shared.supported) else { return };
    let mut value = shared.value;
    value.set_night_scale(crate::object_materials::night_scale(night.unit, night.time));
    if value != shared.value
        && let Some(mut buffer) = buffers.get_mut(&TIMELINE_LIGHT)
    {
        buffer.set_data(value);
        shared.value = value;
    }
}

impl Terms {
    pub(crate) fn apply_timeline(&mut self, sample: InfieldLight) {
        let terms = self;
        if terms.night.w >= 0. {
            terms.night.y = sample.emissive_time;
        }
        terms.sun = Vec3::from_array(sample.rgb.sun).extend(sample.shadow_strength);
        terms.back = Vec3::from_array(sample.rgb.back).extend(0.);
        terms.ambient = Vec3::from_array(sample.rgb.ambient).extend(0.);
        terms.direction = Vec3::from_array(sample.sun.direction_to_light()).extend(sample.weight);
        if let Some(fog) = sample.fog {
            terms.fog = (Vec3::from_array(fog.colour) * fog.brightness).extend(fog.density_cap);
            terms.controls.x = fog.distance.recip();
        }
        if let Some(phong) = sample.phong {
            terms.specular = Vec3::from_array(phong.colour).extend(0.);
            terms.specular_direction = Vec3::from_array(phong.direction_to_light).extend(0.);
        }
    }
}

/// Timeline terms shared by every mapped material; WGSL `TimelineLight`.
/// `extra` holds 1/fog distance, the emissive time and the night-emissive
/// scale. `flags` holds whether a sample was applied, whether fog and phong
/// were ever seen and whether the night scale was written,
/// which keeps the sticky per-material semantics of `Terms::apply_timeline`.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub(crate) struct TimelineLight {
    sun: Vec4,
    direction: Vec4,
    ambient: Vec4,
    back: Vec4,
    specular: Vec4,
    specular_direction: Vec4,
    fog: Vec4,
    extra: Vec4,
    flags: Vec4,
}

impl TimelineLight {
    fn apply(&mut self, sample: InfieldLight) {
        let mut terms = Terms {
            fog: self.fog,
            controls: Vec4::new(self.extra.x, 0., 0., 0.),
            specular: self.specular,
            specular_direction: self.specular_direction,
            ..default()
        };
        terms.apply_timeline(sample);
        *self = Self {
            sun: terms.sun,
            direction: terms.direction,
            ambient: terms.ambient,
            back: terms.back,
            specular: terms.specular,
            specular_direction: terms.specular_direction,
            fog: terms.fog,
            extra: Vec4::new(terms.controls.x, terms.night.y, self.extra.z, self.extra.w),
            flags: Vec4::new(
                1.,
                f32::from(self.flags.y > 0.5 || sample.fog.is_some()),
                f32::from(self.flags.z > 0.5 || sample.phong.is_some()),
                self.flags.w,
            ),
        };
    }

    fn set_night_scale(&mut self, scale: f32) {
        self.extra.z = scale;
        self.flags.w = 1.;
    }
}

#[derive(Resource, Default)]
pub(crate) struct SharedTimeline {
    supported: bool,
    value: TimelineLight,
}

impl SharedTimeline {
    /// Whether the timeline writes only TIMELINE_LIGHT, not the materials.
    pub(crate) fn supported(&self) -> bool {
        self.supported
    }
}

/// Row 903: the parts of the raw scenery's shader on trial (`hide_materials.rs`), in the free `extra.w`.
pub(crate) fn set_raw_trial(bits: u8, shared: &mut SharedTimeline, buffers: &mut Assets<ShaderBuffer>) {
    let mut value = shared.value;
    value.extra.w = f32::from(bits);
    if value != shared.value
        && let Some(mut buffer) = buffers.get_mut(&TIMELINE_LIGHT)
    {
        buffer.set_data(value);
        shared.value = value;
    }
}

/// Every material that binds TIMELINE_LIGHT needs the buffer, applied or
/// not: the mapped ornaments and the authored raw scenery materials.
pub(crate) fn insert_timeline_buffer(app: &mut App) -> Result<(), bevy::asset::InvalidGenerationError> {
    let mut buffers = app.world_mut().resource_mut::<Assets<ShaderBuffer>>();
    if !buffers.contains(&TIMELINE_LIGHT) {
        buffers.insert(TIMELINE_LIGHT.id(), ShaderBuffer::from(TimelineLight::default()))?;
    }
    Ok(())
}

/// Applies a timeline sample to every mapped material. Where the device
/// binds the shared buffer, only that buffer changes, and only when the
/// sample does; otherwise each material is rewritten as before. `steady`:
/// the authored terms keep full weight at every time of day.
pub(crate) fn apply_timeline(
    materials: &mut Assets<MappedMaterial>,
    buffers: &mut Assets<ShaderBuffer>,
    shared: &mut SharedTimeline,
    sample: InfieldLight,
    steady: bool,
) {
    let full = steady && sample.weight == 1.;
    let changed: Vec<_> = materials.iter()
        .filter(|(_, material)| material.extension.full_weight != full)
        .map(|(id, _)| id)
        .collect();
    for id in changed {
        if let Some(mut material) = materials.get_mut(id) {
            material.extension.full_weight = full;
        }
    }
    if !shared.supported {
        for (_, material) in materials.iter_mut() {
            material.extension.light.light.apply_timeline(sample);
        }
        return;
    }
    let mut value = shared.value;
    value.apply(sample);
    if value != shared.value
        && let Some(mut buffer) = buffers.get_mut(&TIMELINE_LIGHT)
    {
        buffer.set_data(value);
        shared.value = value;
    }
}

#[cfg(test)]
pub(crate) mod shared_timeline_tests {
    use bevy::{math::Vec4, render::settings::WgpuLimits};
    use grid_formats::track_lighting::{Fog, Sun};

    use super::{CubeFill, InfieldLight, pssg, Terms, TimelineLight, timeline_limits_supported};
    use crate::{effective_lighting::EffectiveLighting, graphics::Phong};

    #[test]
    fn mapped_slab_keeps_one_scalar_timeline_and_the_shader_index_stride() {
        use bevy::render::render_resource::{AsBindGroup, BindlessIndex, BindlessResourceType, ShaderType};
        use super::{MappedMaterial, TIMELINE_BINDING};

        let descriptor = MappedMaterial::bindless_descriptor().unwrap();
        let index = BindlessIndex(TIMELINE_BINDING);
        let table = descriptor.index_tables.iter().find(|t| t.indices.contains(&index)).unwrap();
        assert_eq!(table.indices, BindlessIndex(100)..BindlessIndex(114));
        assert_eq!(table.binding_number.0, 120);
        assert_eq!(
            descriptor.resources[TIMELINE_BINDING as usize],
            BindlessResourceType::SharedBuffer,
        );
        let mut buffers = descriptor.buffers.iter().filter(|b| b.bindless_index == index);
        let timeline = buffers.next().unwrap();
        assert_eq!(timeline.binding_number.0, TIMELINE_BINDING);
        assert_eq!(timeline.size, Some(TimelineLight::min_size().get() as usize));
        assert!(buffers.next().is_none());
    }

    /// CPU copy of `timeline_terms` in mapped_ornament.wgsl.
    fn merged(base: &Terms, timeline: &TimelineLight) -> Terms {
        let mut terms = base.clone();
        if timeline.flags.x > 0.5 {
            terms.night.y = timeline.extra.y;
            terms.sun = timeline.sun;
            terms.back = timeline.back;
            terms.ambient = timeline.ambient;
            terms.direction = timeline.direction;
            if timeline.flags.y > 0.5 {
                terms.fog = timeline.fog;
                terms.controls.x = timeline.extra.x;
            }
            if timeline.flags.z > 0.5 {
                terms.specular = timeline.specular;
                terms.specular_direction = timeline.specular_direction;
            }
        }
        terms
    }

    fn fields(t: &Terms) -> [Vec4; 11] {
        [t.sun, t.direction, t.ambient, t.back, t.specular, t.specular_direction, t.lobe, t.fog,
            t.controls, t.environment, t.night]
    }

    pub(crate) fn sample(i: f32, fog: bool, phong: bool) -> InfieldLight {
        InfieldLight {
            rgb: EffectiveLighting { sun: [i, 0.5, 0.25], back: [0.1, i, 0.2], ambient: [0.3, 0.2, i] },
            sun: Sun { height_degrees: 10. * i, rotation_degrees: 40. + i },
            phong: phong.then_some(Phong { colour: [i, 1., 0.5], direction_to_light: [0., 1., i] }),
            shadow_strength: 0.1 * i,
            fog: fog.then_some(Fog {
                base_height: 0., top_height: 10., distance: 100. + i, density_cap: 0.5,
                colour: [0.2, 0.3, i], brightness: 2.,
            }),
            emissive_time: 0.25 * i,
            weight: 0.2 * i,
        }
    }

    /// The shared buffer gives every material the terms the old
    /// per-material write produced, including the sticky fog and phong.
    #[test]
    fn shared_merge_matches_per_material_write() {
        let base = Terms {
            sun: Vec4::splat(9.), direction: Vec4::new(0., 1., 0., 0.), lobe: Vec4::new(8., 32., 1., 1.),
            fog: Vec4::splat(7.), controls: Vec4::new(0.01, 0.5, 1., 1.), environment: Vec4::new(1., 1., 1., 1.),
            night: Vec4::new(-1280., -800., 0.5, 1.), specular: Vec4::splat(6.), ..Terms::default()
        };
        let mut material = base.clone();
        let mut shared = TimelineLight::default();
        assert_eq!(fields(&merged(&base, &shared)), fields(&base));
        for (i, (fog, phong)) in [(false, false), (true, false), (false, true), (false, false), (true, true)]
            .into_iter().enumerate()
        {
            let sample = sample(i as f32 + 1., fog, phong);
            material.apply_timeline(sample);
            shared.apply(sample);
            assert_eq!(fields(&merged(&base, &shared)), fields(&material), "step {i}");
        }
    }

    /// The engine's lighting is compiled out only while the authored terms replace it for the whole race, with
    /// or without the shared buffer. Row 985.
    #[test]
    fn full_weight_follows_a_steady_timeline() {
        use bevy::{asset::Assets, pbr::StandardMaterial, render::storage::ShaderBuffer};
        for supported in [true, false] {
            let mut materials = Assets::<super::MappedMaterial>::default();
            let handle = materials.add(super::MappedMaterial {
                base: StandardMaterial::default(),
                extension: super::MappedExtension {
                    light: super::MappedLight::default(), shared_timeline: supported, full_weight: false,
                },
            });
            let mut buffers = Assets::<ShaderBuffer>::default();
            buffers.insert(super::TIMELINE_LIGHT.id(), ShaderBuffer::from(TimelineLight::default())).unwrap();
            let mut shared = super::SharedTimeline { supported, value: TimelineLight::default() };
            for (weight, steady, wanted) in [(1., false, false), (1., true, true), (0.4, true, false), (1., true, true), (1., false, false)] {
                let sample = InfieldLight { weight, ..sample(1., true, true) };
                super::apply_timeline(&mut materials, &mut buffers, &mut shared, sample, steady);
                let found = materials.get(&handle).unwrap().extension.full_weight;
                assert_eq!(found, wanted, "weight {weight} steady {steady} shared {supported}");
            }
        }
    }

    #[test]
    fn night_scale_survives_timeline_samples() {
        let mut shared = TimelineLight::default();
        shared.set_night_scale(5.25);
        for i in 0..3 {
            shared.apply(sample(i as f32 + 1., i == 1, i == 2));
            assert_eq!((shared.extra.z, shared.flags.w), (5.25, 1.), "step {i}");
        }
    }

    #[test]
    fn shared_timeline_needs_fragment_storage() {
        assert!(timeline_limits_supported(&WgpuLimits::default()));
        assert!(!timeline_limits_supported(&WgpuLimits::downlevel_webgl2_defaults()));
        let small = WgpuLimits { max_storage_buffers_per_shader_stage: 4, ..WgpuLimits::default() };
        assert!(!timeline_limits_supported(&small));
    }

    /// Every group the cube draws with the plain fill has a pass for the cube
    /// that runs one of the plain programs, and only the fences are two-sided.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT purchased source"]
    fn plain_cube_scenery_runs_the_plain_cheap_programs() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let bytes = grid_formats::game_fs::read(root.join("shaderpack/shaderpack.pssg")).unwrap();
        let pack = pssg::read_tree(&bytes).unwrap();
        let mut drawn = 0;
        for (index, group) in pack.nodes.iter().enumerate() {
            if pack.name(index) != b"SHADERGROUP" {
                continue;
            }
            let Ok(id) = pack.string(index, b"id") else { continue };
            let Some(fill) = CubeFill::for_group(&[id, b".fx".as_slice()].concat()) else { continue };
            let id = String::from_utf8_lossy(id);
            let pass = group.children.iter().copied()
                .find(|&pass| pack.name(pass) == b"SHADERGROUPPASS"
                    && pack.integer(pass, b"passConfigMask").is_ok_and(|mask| mask & 16 != 0))
                .unwrap_or_else(|| panic!("{id} has no pass for the cube"));
            let program = String::from_utf8_lossy(pack.string(pass, b"fragmentProgram").unwrap()).into_owned();
            let waving = ["object_animated_ripple", "object_animated_ripple_instanced"];
            let plain = ["object_simple", "object_barrier", "object_lod", "object_lod_instanced", "object_simple_mesh"];
            let programs: &[&str] = if fill == CubeFill::Waving { &waving } else { &plain };
            assert!(programs.iter().any(|code| program == format!("#{code}.cg.fp_cheap")), "{id}: {program}");
            let sides: &[u8] = if fill == CubeFill::TwoSided { b"NONE" } else { b"CW" };
            assert_eq!(pack.string(pass, b"cullFaceType").ok(), Some(sides), "{id}");
            assert_eq!(pack.integer(pass, b"alphaTestRef").ok(), Some(0.25f32.to_bits()), "{id}");
            drawn += 1;
        }
        assert_eq!(drawn, 11);
    }
}
