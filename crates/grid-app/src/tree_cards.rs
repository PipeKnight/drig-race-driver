//! The original's impostor-card shading on the forest's `_x2` cards
//! (`tree_lowlod.cg.vp`, `tree_lowlod_shadowed.cg.fp`,
//! docs/SOURCE_VEGETATION.md): two neighbouring atlas views blended by the
//! eye's angle (colour, alpha and normal), each texel's normal from the
//! card's baked normal atlas, bent towards the sun by `LightWrap`, and its
//! N.L lifted by `InvFoliageDensity`.
use bevy::{
    asset::{RenderAssetUsages, uuid_handle},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError},
    shader::ShaderRef,
};
use crate::tree_fog::{Light, SourceLight, Terms};
use grid_formats::track_lighting::Fog;
use std::collections::BTreeMap;

const SHADER: Handle<Shader> = uuid_handle!("6b1d2f0e-6a39-4c55-9f4e-1c8a2e7d5b31");
pub(crate) type CardMaterial = ExtendedMaterial<StandardMaterial, CardLight>;

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
#[bind_group_data(CardKey)]
pub struct CardLight {
    #[texture(100)]
    #[sampler(101)]
    normals: Handle<Image>,
    // LightWrap, InvFoliageDensity, card frame sign, 1 when alpha to
    // coverage sharpens the alpha around the depth pass's cut.
    #[uniform(102)]
    lighting: Vec4,
    // The route's fog colour (a display value) and cap, and one over its
    // distance.
    #[uniform(102)]
    fog: Vec4,
    #[uniform(102)]
    fog_range: Vec4,
    // The route's light, on display values.
    #[uniform(102)]
    light: Light,
    shader: Lighting,
    source: SourceLight,
}

/// The light and fog of a route that follows the time of day (Le Mans).
pub(crate) fn follow(materials: &mut Assets<CardMaterial>, light: Light, fog: Option<Fog>) {
    let now = fog.map(|fog| Terms::from(Some(fog)));
    let stale: Vec<_> = materials
        .iter()
        .filter(|(_, card)| {
            let own = &card.extension;
            (own.source != SourceLight::Engine && own.light.stale(light))
                || now.is_some_and(|now| Terms { fog: own.fog, range: own.fog_range }.stale(now))
        })
        .map(|(id, _)| id)
        .collect();
    for id in stale {
        if let Some(mut card) = materials.get_mut(id) {
            card.extension.light = light;
            if let Some(now) = now && card.extension.fog_range != Vec4::ZERO {
                card.extension.fog = now.fog;
                card.extension.fog_range = now.range;
            }
        }
    }
}

/// What picks a card's shader.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CardKey {
    shader: Lighting,
    source: SourceLight,
}

impl From<&CardLight> for CardKey {
    fn from(card: &CardLight) -> Self {
        Self { shader: card.shader, source: card.source }
    }
}

/// How the shader lights a card (row 845). The picture is the same.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Lighting {
    calls: Calls,
    /// The clustered light loops stay in the shader even where the scene has
    /// no point or spot light.
    loops: bool,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Calls {
    /// Bevy's lighting is called in both branches.
    Two,
    /// Once, after a branch (issue 102: fewer registers on Mali).
    One,
    /// Once, without a branch around it.
    Flat,
    /// As `Flat`, and the sun's shadow is fetched once.
    Given,
}

impl Lighting {
    const MALI: Self = Self { calls: Calls::One, loops: false };
    const OTHERS: Self = Self { calls: Calls::Two, loops: true };
    /// ARM's PCI vendor number.
    const ARM: u32 = 0x13B5;

    /// The cheap shader was made for Mali. An Adreno 740 hung on it for about
    /// 0.4 s many times a race.
    fn for_vendor(vendor: u32) -> Self {
        if vendor == Self::ARM { Self::MALI } else { Self::OTHERS }
    }

    /// `GRID_TREE_CARD=two|one|flat|given[+loops|-loops]` for comparisons.
    fn choose(self, choice: Option<&str>) -> Self {
        let Some(choice) = choice else { return self };
        let calls = match choice.split(['+', '-']).next() {
            Some("one") => Calls::One,
            Some("flat") => Calls::Flat,
            Some("given") => Calls::Given,
            _ => Calls::Two,
        };
        Self { calls, loops: !choice.ends_with("-loops") }
    }

    fn defs(self) -> &'static [&'static str] {
        match self.calls {
            Calls::Two => &[],
            Calls::One => &["GRID_CARD_ONE_LIGHTING"],
            Calls::Flat => &["GRID_CARD_FLAT"],
            Calls::Given => &["GRID_CARD_FLAT", "GRID_CARD_SHADOW_ONCE", "GRID_SUN_SHADOW_GIVEN"],
        }
    }
}
impl MaterialExtension for CardLight {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    // The depth and motion prepasses test the same blended alpha.
    fn prepass_fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    // Only a view that lists `CardMaterial` as world partition sets the key bit.
    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(fragment) = &mut descriptor.fragment {
            crate::track_grade::clear_main_colour_alpha(key.mesh_key, fragment);
            if fragment.shader == SHADER {
                let CardKey { shader: lighting, source } = key.bind_group_data;
                fragment.shader_defs.extend(source.defs().iter().map(|&def| def.into()));
                fragment.shader_defs.extend(lighting.defs().iter().map(|&def| def.into()));
                if lighting.loops {
                    fragment.shader_defs.retain(|def| *def != "NO_CLUSTERED_LIGHTS".into());
                }
            }
        }
        Ok(())
    }
}

/// What the forest loader found for its cards.
#[derive(Resource, Default)]
pub struct Cards {
    pub(crate) wind: crate::source_trees::wind::Forest,
    /// Part name: (normal atlas key, LightWrap, InvFoliageDensity).
    pub parts: BTreeMap<String, (String, f32, f32)>,
    /// Material name: the lamps' gain and InvFoliageDensity, for the night.
    pub(crate) night: BTreeMap<String, (f32, f32)>,
    /// Normal atlases by key (DDS bytes, linear).
    pub normals: BTreeMap<String, Vec<u8>>,
    /// The route's saved fog, for every tree ([`crate::tree_fog`]).
    pub fog: Option<Fog>,
    /// The route's saved light, for every tree.
    pub(crate) light: Option<Light>,
    /// Part name of every full tree and sheet: how its program lights it.
    pub(crate) trees: BTreeMap<String, crate::tree_fog::Tree>,
    pub(crate) shade: crate::tree_fog::Shade,
}

/// The atlas's tangent-space X runs along `A x up`, with `A` level towards
/// the eye [I: with this sign Spa's side-lit conifer cards are bright on the
/// sun's side, as the full trees are; the other sign lights the far side].
const FRAME_SIGN: f32 = 1.;

/// The alpha the cascades' program keeps
/// (`csm_depth_opaque.psh.mainLowAlphaTested`).
const SHADOW_CUTOFF: f32 = 0.1;

pub fn install(app: &mut App, mut cards: Cards, enhanced: bool, night: grid_tools::time_of_day::Mode) {
    crate::tree_fog::install(app, &mut cards, enhanced, night);
    // GRID_CARD_LIGHTING=0 keeps the cards on the plain material (F718), for review.
    if cards.parts.is_empty() || crate::dev::var("GRID_CARD_LIGHTING").is_ok_and(|v| v == "0") {
        return;
    }
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(SHADER.id(), Shader::from_wgsl(include_str!("tree_cards.wgsl"), "grid_tree_cards.wgsl"))
        .expect("tree card shader");
    app.insert_resource(cards)
        .add_plugins(MaterialPlugin::<CardMaterial>::default())
        .add_systems(PostStartup, attach);
}

#[allow(clippy::too_many_arguments)] // a Bevy system
fn attach(
    mut commands: Commands,
    cards: Res<Cards>,
    route: Res<crate::tree_fog::TreeFog>,
    settings: Res<super::graphics::Settings>,
    adapter: Option<Res<bevy::render::renderer::RenderAdapterInfo>>,
    query: Query<(Entity, &Name, &MeshMaterial3d<StandardMaterial>, Option<&crate::ornament_lod::OrnamentLevel>)>,
    mut standard: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<CardMaterial>>,
) {
    let normals: BTreeMap<_, _> = cards
        .normals
        .iter()
        .map(|(key, dds)| {
            let image = super::texture_upload::image_linear(dds, settings.sampler(true), RenderAssetUsages::default())
                .expect("validated card normal atlas");
            (key.clone(), images.add(image))
        })
        .collect();
    let alpha = CardAlpha::from_env(crate::dev::var("GRID_CARD_ALPHA").ok().as_deref());
    let shader = Lighting::for_vendor(adapter.as_ref().map_or(0, |info| info.vendor))
        .choose(crate::dev::var("GRID_TREE_CARD").ok().as_deref());
    let Terms { fog, range: fog_range } = route.fog.into();
    let mut handles = BTreeMap::new();
    let mut casters = BTreeMap::new();
    let mut attached = 0;
    for (entity, name, base, level) in &query {
        let Some((key, wrap, density)) = cards.parts.get(name.as_str()) else {
            continue;
        };
        let handle = handles
            .entry((base.0.id(), key.clone()))
            .or_insert_with(|| {
                let mut base = standard.get(&base.0).expect("card base material ready").clone();
                base.alpha_mode = alpha.mode(base.alpha_mode);
                base.fog_enabled &= fog_range == Vec4::ZERO;
                materials.add(ExtendedMaterial {
                    base,
                    extension: CardLight {
                        normals: normals[key].clone(),
                        lighting: Vec4::new(*wrap, *density, FRAME_SIGN, alpha.sharpen()),
                        fog,
                        fog_range,
                        light: route.light,
                        shader,
                        source: route.source,
                    },
                })
            })
            .clone();
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(handle));
        if let Some(tag) = cards.shade.tag(level) {
            commands.entity(entity).insert(tag);
        }
        if crate::source_trees::card_shadows() {
            // The shadow pass draws one view with a cut of its own.
            let caster = casters.entry(base.0.id()).or_insert_with(|| {
                let mut plain = standard.get(&base.0).expect("card base material ready").clone();
                plain.alpha_mode = AlphaMode::Mask(SHADOW_CUTOFF);
                standard.add(plain)
            });
            commands.entity(entity).insert(crate::mapped_ornament::ShadowBase(caster.clone()));
        }
        attached += 1;
    }
    println!(
        "tree_cards attached={attached} parts={} materials={} normal_atlases={} lighting=source-lowlod alpha={} fog={fog:?} fog_range={} shader={shader:?} light={:?}",
        cards.parts.len(),
        handles.len(),
        normals.len(),
        alpha.name(),
        fog_range.x,
        route.source
    );
}

/// How a card turns its blended atlas alpha into drawn texels (rows 282, 310).
/// The original covers twice the alpha of the samples (docs/SOURCE_VEGETATION.md
/// "Card alpha"), half of them at 0.25. The default `sharp` covers sharpened around
/// that value, an edge about one pixel wide. `GRID_CARD_ALPHA` picks another for
/// review: `mask50` (a plain mask, the cut in hundredths) or `raw` (the alpha
/// itself). Views without MSAA and every prepass cut the coverage modes at 0.25
/// (Bevy's MAY_DISCARD fallback).
#[derive(Clone, Copy, Debug, PartialEq)]
enum CardAlpha {
    Mask(f32),
    Sharp,
    Raw,
}

impl CardAlpha {
    const DEFAULT: Self = Self::Sharp;

    fn from_env(value: Option<&str>) -> Self {
        match value {
            // `mask25` and so on: the cut in hundredths.
            Some(mask) if mask.starts_with("mask") => {
                mask[4..].parse::<u8>().map_or(Self::DEFAULT, |cut| Self::Mask(f32::from(cut) / 100.))
            }
            Some("sharp") => Self::Sharp,
            Some("raw") => Self::Raw,
            _ => Self::DEFAULT,
        }
    }

    /// The mode a masked card material takes; others keep theirs.
    fn mode(self, mode: AlphaMode) -> AlphaMode {
        match (mode, self) {
            (AlphaMode::Mask(_), Self::Mask(cutoff)) => AlphaMode::Mask(cutoff),
            (AlphaMode::Mask(_), Self::Sharp | Self::Raw) => AlphaMode::AlphaToCoverage,
            (other, _) => other,
        }
    }

    fn sharpen(self) -> f32 {
        if self == Self::Sharp { 1.0 } else { 0.0 }
    }

    fn name(self) -> String {
        match self {
            Self::Mask(cutoff) => format!("mask{cutoff}"),
            Self::Sharp => "coverage-sharp".into(),
            Self::Raw => "coverage-raw".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Row 845: only Mali takes the shader made for it.
    #[test]
    fn only_mali_lights_a_card_with_one_call() {
        assert_eq!(Lighting::for_vendor(0x13B5), Lighting { calls: Calls::One, loops: false });
        // Adreno, NVIDIA, AMD, Intel, Apple and an unknown adapter.
        for vendor in [0x5143, 0x10DE, 0x1002, 0x8086, 0x106B, 0] {
            assert_eq!(Lighting::for_vendor(vendor), Lighting { calls: Calls::Two, loops: true });
        }
        let other = Lighting::OTHERS;
        assert_eq!(other.choose(Some("one-loops")), Lighting::MALI);
        assert_eq!(other.choose(Some("flat")), Lighting { calls: Calls::Flat, loops: true });
        assert_eq!(other.choose(None), other);
    }

    #[test]
    fn a_card_fades_in_every_lighting_path() {
        let shader = include_str!("tree_cards.wgsl");
        assert_eq!(shader.matches("faded(vec4(mix(out.color.rgb, day.rgb, day.w), out.color.a), range, card.fog, card.fog_range.x)").count(), 3);
        assert_eq!(shader.matches("main_pass_post_lighting_processing(pbr,").count(), 4);
        assert_eq!(shader.matches("faded(vec4(day.rgb, colour_alpha), range, card.fog, card.fog_range.x)").count(), 1);
    }

    #[test]
    fn masked_cards_take_the_chosen_alpha() {
        let mask = AlphaMode::Mask(0.5);
        assert_eq!(CardAlpha::from_env(None), CardAlpha::Sharp);
        assert_eq!(CardAlpha::from_env(Some("mask35")).mode(mask), AlphaMode::Mask(0.35));
        assert_eq!(CardAlpha::from_env(Some("mask50")).mode(mask), AlphaMode::Mask(0.5));
        assert_eq!(CardAlpha::from_env(Some("sharp")).mode(mask), AlphaMode::AlphaToCoverage);
        assert_eq!(CardAlpha::from_env(Some("raw")).mode(mask), AlphaMode::AlphaToCoverage);
        assert_eq!(CardAlpha::from_env(Some("raw")).mode(AlphaMode::Opaque), AlphaMode::Opaque);
        assert_eq!(CardAlpha::Sharp.sharpen(), 1.0);
        assert_eq!(CardAlpha::Raw.sharpen(), 0.0);
        let shader = include_str!("tree_cards.wgsl");
        assert!(shader.contains("const NO_SAMPLES_CUTOFF: f32 = 0.25;"));
        assert!(shader.contains("card_alpha(pbr.material, colour, fwidth(colour.a))"));
        // The colour passes sample one mip sharper, the depth pass does not.
        assert!(shader.contains("const ATLAS_BIAS: f32 = -1.0;"));
        assert!(shader.contains("const ATLAS_BIAS: f32 = 0.0;"));
    }
}
