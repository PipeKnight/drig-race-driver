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
use crate::picture::Shafts;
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
    // display values (as the original does), 2 to do it for each colour by
    // itself, 0 for linear light (comparisons).
    #[uniform(101)]
    controls: Vec4,
    // DustSpeedX/Y, distanceStart/EndFadeOut.
    #[uniform(102)]
    motion: Vec4,
    // The enhanced look: how many layers of its haze a card counts for
    // ([`layers`]), and how much of the warm hue the capped colour loses it
    // keeps, 0 to 1. The third is 1 on a card with rays and 0 on mist, for
    // [`follow`] (the shader does not read it).
    #[uniform(103)]
    extra: Vec4,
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

/// How many layers of its haze a card counts for in the enhanced look: one is
/// the original. `density` 1 is about as bright as the linear blend a race had
/// before row 815, over dark, medium and bright backgrounds alike, but ends at
/// the shaft's own colour. The rule comes from the card's texture: `godrays*`
/// are sun rays; `godfog*` and `godwater` (mist, spray) have a density of their own.
fn layers(density: f32, mist: f32, texture: Option<&[u8]>) -> f32 {
    thickened(if is_ray(texture) { density } else { mist })
}

fn thickened(density: f32) -> f32 {
    1. + 4.5 * density.max(0.)
}

fn is_ray(texture: Option<&[u8]>) -> bool {
    texture.is_some_and(|name| name.starts_with(b"godrays"))
}

/// `GRID_SHAFT_DENSITY`, `GRID_MIST_DENSITY` and `GRID_SHAFT_TINT` for review.
fn review(name: &str) -> Option<f32> {
    crate::dev::var(name).ok().and_then(|value| value.parse().ok()).filter(|value: &f32| value.is_finite())
}

/// The player's choice for the cards of this race's Enhanced look (`[video]
/// light_shafts` and `mist`); picture.rs changes it while the race runs.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rays {
    pub(crate) rays: Shafts,
    pub(crate) mist: Shafts,
}

impl Rays {
    /// The densities of rays and mist above the original's, and how much of
    /// the warm hue the rays keep: the denser ones are warm, the original's
    /// are capped. Mist stays pale.
    fn values(self) -> [f32; 3] {
        let tint = if self.rays == Shafts::Original { 0. } else { 1. };
        [
            review("GRID_SHAFT_DENSITY").unwrap_or(self.rays.density()),
            review("GRID_MIST_DENSITY").unwrap_or(self.mist.density()),
            review("GRID_SHAFT_TINT").unwrap_or(tint).clamp(0., 1.),
        ]
    }
}

/// Gives the cards the player's choice when it changes.
fn follow(rays: Res<Rays>, mut materials: ResMut<Assets<ShaftMaterial>>) {
    let [ray, mist, tint] = rays.values();
    let mut changed = 0;
    for (_, material) in materials.iter_mut() {
        let extra = &mut material.extension.extra;
        extra.x = thickened(if extra.z > 0. { ray } else { mist });
        extra.y = tint * extra.z;
        changed += 1;
    }
    println!("light_shafts event=live rays={ray} mist={mist} tint={tint} materials={changed}");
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

/// `chosen` is the player's choice in a race of the Enhanced look; `None`
/// (the Base look, garages) has the original's rays.
pub fn install(app: &mut App, root: &Path, route: &Route, display: bool, chosen: Option<Rays>) -> Result<(), Box<dyn std::error::Error>> {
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
    let textures: BTreeMap<_, _> =
        material::read_texture_bindings(&tree)?.into_iter().map(|t| (t.shader, t.texture)).collect();
    let [rays, mist, tint] = chosen.map_or([0.; 3], Rays::values);
    let materials = shaders.iter()
        .map(|s| {
            let c = |key: &[u8], i: usize| s.values.get(key).and_then(|v| v.get(i)).copied();
            let god = Vec3::new(c(b"GodColour", 0).unwrap_or(1.), c(b"GodColour", 1).unwrap_or(1.), c(b"GodColour", 2).unwrap_or(1.));
            let texture = textures.get(s.shader).copied();
            let ray = f32::from(u8::from(is_ray(texture)));
            let shaft = Shaft {
                extra: Vec4::new(layers(rays, mist, texture), tint * ray, ray, 0.),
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
        "light_shafts prepared materials={} lightShaft_colour={track_colour:?} strength={strength} density={density} sun={sun:?} extra_rays={rays} extra_mist={mist} tint={tint}",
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
    if let Some(chosen) = chosen {
        app.insert_resource(chosen)
            .add_systems(Update, follow.run_if(resource_changed::<Rays>.and_then(not(resource_added::<Rays>))));
    }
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

    #[test]
    fn rays_thicken_and_mist_has_a_value_of_its_own() {
        assert_eq!(layers(0., 0., Some(b"godrays3.tga")), 1.);
        assert_eq!(layers(1., 0., Some(b"godrays3.tga")), 5.5);
        assert_eq!(layers(1., 0., Some(b"godfog3.tga")), 1.);
        assert_eq!(layers(1., 0., None), 1.);
        assert_eq!(layers(0., 1., Some(b"godwater.tga")), 5.5);
        assert_eq!(layers(-1., 0., Some(b"godrays.tga")), 1.);
    }

    /// The settings reach the cards of the running race: rays warm and denser
    /// or the original's, mist denser but never warm.
    #[test]
    fn the_players_choice_reaches_the_rays_at_once() {
        let mut app = App::new();
        app.init_resource::<Assets<ShaftMaterial>>()
            .insert_resource(Rays { rays: Shafts::Quarter, mist: Shafts::Original })
            .add_systems(Update, follow.run_if(resource_changed::<Rays>.and_then(not(resource_added::<Rays>))));
        let card = |extra| ShaftMaterial {
            base: default(),
            extension: Shaft { colour: Vec4::ONE, controls: Vec4::ONE, motion: Vec4::ZERO, extra },
        };
        let mut assets = app.world_mut().resource_mut::<Assets<ShaftMaterial>>();
        let (ray, mist) = (assets.add(card(Vec4::new(2.125, 1., 1., 0.))), assets.add(card(Vec4::X)));
        let extra = |app: &App, of: &Handle<ShaftMaterial>| {
            app.world().resource::<Assets<ShaftMaterial>>().get(of).unwrap().extension.extra
        };
        app.update();
        use Shafts::{Full, Half, Original, Quarter};
        for (choice, layers, tint, thick) in [
            (Rays { rays: Full, mist: Original }, 5.5, 1., 1.),
            (Rays { rays: Original, mist: Half }, 1., 0., 3.25),
            (Rays { rays: Quarter, mist: Full }, 2.125, 1., 5.5),
        ] {
            *app.world_mut().resource_mut::<Rays>() = choice;
            app.update();
            assert_eq!(extra(&app, &ray), Vec4::new(layers, tint, 1., 0.), "{choice:?}");
            assert_eq!(extra(&app, &mist), Vec4::new(thick, 0., 0., 0.), "{choice:?}");
        }
    }

    /// Without a device that can keep a share per colour (phones), the cards
    /// keep one share for all.
    #[test]
    fn cards_blend_per_colour_only_where_the_device_can() {
        assert_eq!((blending(false, None), blending(true, None)), (0., 1.));
        let shaft = |w| Shaft { colour: Vec4::ONE, controls: Vec4::new(1., 1., 1., w), motion: Vec4::ZERO, extra: Vec4::X };
        assert_eq!([0., 1., 2.].map(|w| PerColour::from(&shaft(w)).0), [false, false, true]);
    }
}
