//! The original's light-shaft cards (`god_rays.fx`, `god_rays_single_sided.fx`;
//! docs/LIGHT_SHAFTS.md): `object_light_shafts` programs' arithmetic on the
//! saved constants, the card texture's alpha/green/blue, lighting.xml's
//! `lightShaft_*` and `backlight_suncolour`. The card's world origin
//! sets its dust phase and view-depth fade. AUTHORED: timer is seconds,
//! and the colour is used as linear HDR.
use bevy::{
    asset::uuid_handle,
    mesh::MeshVertexBufferLayoutRef,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, RenderPipelineDescriptor,
            SpecializedMeshPipelineError, WgpuFeatures,
        },
        renderer::RenderDevice,
    },
    shader::ShaderRef,
};
use grid_formats::{material, pssg};
use grid_tools::route::Route;
use std::{collections::BTreeMap, path::Path};

const SHADER: Handle<Shader> = uuid_handle!("8c41d2e7-5b93-4f0a-a6d8-2e7b19c4f650");
const PER_COLOUR: Handle<Shader> = uuid_handle!("b1f7c0a4-26de-4c5b-9d33-7a0e58c2f941");
pub(crate) type ShaftMaterial = ExtendedMaterial<StandardMaterial, Shaft>;

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
#[bind_group_data(PerColour)]
pub struct Shaft {
    // GodColour * trackLightShaftColour * backlightSunColour.
    #[uniform(100)]
    colour: Vec4,
    // GodStrength * strength, GodDensity * density, smoke_scale, 1 to blend
    // display values (a garage, whose surfaces are shaded in display values),
    // 2 to do it for each colour by itself.
    #[uniform(101)]
    controls: Vec4,
    // DustSpeedX/Y, distanceStart/EndFadeOut.
    #[uniform(102)]
    motion: Vec4,
}
/// Whether each colour keeps its own share of the background: the light of a
/// shaft is yellow, and one share for all leaves the white sky behind it white.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PerColour(bool);

impl From<&Shaft> for PerColour {
    fn from(shaft: &Shaft) -> Self {
        Self(shaft.controls.w > 1.)
    }
}

/// How the cards blend: 0 in linear light, 1 on display values with one share
/// for all colours, 2 for each colour where the device can.
fn blending(display: bool, device: Option<&RenderDevice>) -> f32 {
    let each = device.is_some_and(|device| device.features().contains(WgpuFeatures::DUAL_SOURCE_BLENDING))
        && crate::dev::var("GRID_SHAFT_BLEND").as_deref() != Ok("shared");
    if !display { 0. } else if each { 2. } else { 1. }
}

impl MaterialExtension for Shaft {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // Translucent cards: no depth write (the original's blend pass).
        if let Some(depth) = &mut descriptor.depth_stencil {
            depth.depth_write_enabled = Some(false);
        }
        if key.bind_group_data.0
            && let Some(fragment) = descriptor.fragment.as_mut()
        {
            fragment.shader = PER_COLOUR;
            fragment.shader_defs.push("PER_COLOUR".into());
            if let Some(target) = fragment.targets.first_mut().and_then(|t| t.as_mut()) {
                let add = |dst_factor| BlendComponent { src_factor: BlendFactor::One, dst_factor, operation: BlendOperation::Add };
                target.blend = Some(BlendState { color: add(BlendFactor::Src1), alpha: add(BlendFactor::Src1Alpha) });
            }
        }
        Ok(())
    }
}

#[derive(Resource)]
pub(crate) struct Source {
    // Material name -> (extension, two-sided).
    materials: BTreeMap<String, (Shaft, bool)>,
}

pub fn install(app: &mut App, root: &Path, route: &Route, display: bool) -> Result<(), Box<dyn std::error::Error>> {
    let bytes = super::read(&root.join(route.track_file("objects.pssg")))?;
    let tree = pssg::read_tree(&bytes)?;
    let shaders: Vec<_> = material::read_constants(&tree)?
        .into_iter()
        .filter(|s| s.group.starts_with(b"god_rays"))
        .collect();
    if shaders.is_empty() {
        return Ok(());
    }
    let lighting = grid_tools::environment::Environment::for_route(root, route)?.lighting;
    let track_colour = Vec3::from(lighting.rgb("lightShaft_colour").unwrap_or([1.; 3]));
    let strength = lighting.scalar("lightShaft_strength").unwrap_or(1.);
    let density = lighting.scalar("lightShaft_density").unwrap_or(1.);
    let sun = Vec3::from(lighting.rgb("backlight_suncolour").unwrap_or([1.; 3]));
    let materials = shaders.iter()
        .map(|s| {
            let c = |key: &[u8], i: usize| s.values.get(key).and_then(|v| v.get(i)).copied();
            let god = Vec3::new(c(b"GodColour", 0).unwrap_or(1.), c(b"GodColour", 1).unwrap_or(1.), c(b"GodColour", 2).unwrap_or(1.));
            let shaft = Shaft {
                colour: (god * track_colour * sun).extend(1.),
                controls: Vec4::new(
                    c(b"GodStrength", 0).unwrap_or(1.) * strength,
                    c(b"GodDensity", 0).unwrap_or(1.) * density,
                    c(b"smoke_scale", 0).unwrap_or(1.),
                    f32::from(u8::from(display)),
                ),
                motion: Vec4::new(
                    c(b"DustSpeedX", 0).unwrap_or(0.),
                    c(b"DustSpeedY", 0).unwrap_or(0.),
                    c(b"distanceStartFadeOut", 0).unwrap_or(1e6),
                    c(b"distanceEndFadeOut", 0).unwrap_or(1e6 + 1.),
                ),
            };
            let name = format!("objects/{}", String::from_utf8_lossy(s.shader));
            (name, (shaft, s.group == b"god_rays.fx"))
        })
        .collect::<BTreeMap<_, _>>();
    println!(
        "light_shafts prepared materials={} lightShaft_colour={track_colour:?} strength={strength} density={density} sun={sun:?}",
        materials.len()
    );
    crate::display_blend::install(app)?;
    let source = include_str!("light_shafts.wgsl");
    let mut assets = app.world_mut().resource_mut::<Assets<Shader>>();
    assets.insert(SHADER.id(), Shader::from_wgsl(source, "grid_light_shafts.wgsl"))?;
    let per_colour = Shader::from_wgsl(format!("enable dual_source_blending;\n{source}"), "grid_light_shafts_per_colour.wgsl");
    assets.insert(PER_COLOUR.id(), per_colour)?;
    app.insert_resource(Source { materials })
        .add_plugins(MaterialPlugin::<ShaftMaterial>::default())
        .add_systems(PostStartup, attach);
    Ok(())
}

pub(crate) fn attach(
    mut commands: Commands,
    source: Res<Source>,
    query: Query<(Entity, &super::track_surface::SourcePart, &MeshMaterial3d<StandardMaterial>)>,
    standard: Res<Assets<StandardMaterial>>,
    device: Option<Res<RenderDevice>>,
    mut materials: ResMut<Assets<ShaftMaterial>>,
) {
    let mut handles = BTreeMap::new();
    let mut attached = 0;
    for (entity, part, base) in &query {
        let Some((shaft, two_sided)) = source.materials.get(&part.0) else {
            continue;
        };
        let handle = handles.entry(part.0.clone()).or_insert_with(|| {
            let mut base = standard.get(&base.0).expect("light-shaft base material").clone();
            base.alpha_mode = if shaft.controls.w > 0. { AlphaMode::Premultiplied } else { AlphaMode::Blend };
            base.unlit = true;
            base.cull_mode = if *two_sided { None } else { base.cull_mode };
            base.double_sided = *two_sided;
            let mut extension = shaft.clone();
            extension.controls.w = blending(shaft.controls.w > 0., device.as_deref());
            materials.add(ExtendedMaterial { base, extension })
        }).clone();
        commands.entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert((MeshMaterial3d(handle), bevy::light::NotShadowCaster));
        attached += 1;
    }
    println!("light_shafts attached draws={attached} materials={}", handles.len());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without a device that can keep a share per colour (phones), the cards
    /// blend as before; a race's cards stay in linear light.
    #[test]
    fn cards_blend_per_colour_only_where_the_device_can() {
        assert_eq!((blending(false, None), blending(true, None)), (0., 1.));
        let shaft = |w| Shaft { colour: Vec4::ONE, controls: Vec4::new(1., 1., 1., w), motion: Vec4::ZERO };
        assert_eq!([0., 1., 2.].map(|w| PerColour::from(&shaft(w)).0), [false, false, true]);
    }
}
