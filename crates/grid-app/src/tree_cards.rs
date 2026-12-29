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
use crate::tree_fog::Terms;
use grid_formats::track_lighting::Fog;
use std::collections::BTreeMap;

const SHADER: Handle<Shader> = uuid_handle!("6b1d2f0e-6a39-4c55-9f4e-1c8a2e7d5b31");
pub(crate) type CardMaterial = ExtendedMaterial<StandardMaterial, CardLight>;

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
#[bind_group_data(Lighting)]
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
    shader: Lighting,
}

/// The fog of a route whose light follows the time of day (Le Mans).
pub(crate) fn apply_fog(materials: &mut Assets<CardMaterial>, fog: Fog) {
    let now = Terms::from(Some(fog));
    let stale: Vec<_> = materials
        .iter()
        .filter(|(_, card)| Terms { fog: card.extension.fog, range: card.extension.fog_range }.stale(now))
        .map(|(id, _)| id)
        .collect();
    for id in stale {
        if let Some(mut card) = materials.get_mut(id) {
            card.extension.fog = now.fog;
            card.extension.fog_range = now.range;
        }
    }
}

impl From<&CardLight> for Lighting {
    fn from(card: &CardLight) -> Self { card.shader }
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
                let lighting = key.bind_group_data;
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
}

/// The atlas's tangent-space X runs along `A x up`, with `A` level towards
/// the eye [I: with this sign Spa's side-lit conifer cards are bright on the
/// sun's side, as the full trees are; the other sign lights the far side].
const FRAME_SIGN: f32 = 1.;

pub fn install(app: &mut App, cards: Cards) {
    crate::tree_fog::install(app, cards.fog);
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
    fog: Res<crate::tree_fog::TreeFog>,
    settings: Res<super::graphics::Settings>,
    adapter: Option<Res<bevy::render::renderer::RenderAdapterInfo>>,
    query: Query<(Entity, &Name, &MeshMaterial3d<StandardMaterial>)>,
    standard: Res<Assets<StandardMaterial>>,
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
    let Terms { fog, range: fog_range } = fog.0.into();
    let mut handles = BTreeMap::new();
    let mut attached = 0;
    for (entity, name, base) in &query {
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
                        shader,
                    },
                })
            })
            .clone();
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(handle));
        attached += 1;
    }
    println!(
        "tree_cards attached={attached} parts={} materials={} normal_atlases={} lighting=source-lowlod alpha={} fog={fog:?} fog_range={} shader={shader:?}",
        cards.parts.len(),
        handles.len(),
        normals.len(),
        alpha.name(),
        fog_range.x
    );
}

/// How a card turns its blended atlas alpha into drawn texels (row 282).
/// The original's state is alpha to coverage over every texel with alpha > 0
/// (`tree_lowlod`, docs/SOURCE_VEGETATION.md "Card alpha"); its depth pass
/// cuts at 0.35. The default is `sharp`, which filled the 0.5 mask's holes in
/// the row 282 crops. `GRID_CARD_ALPHA` picks another for review: `mask50` (the port
/// before row 282), `mask35`, `sharp` (coverage sharpened around 0.35, an edge
/// about one pixel wide) or `raw` (the original's unsharpened coverage, which
/// dithers mid-distance crowns under 4x MSAA, L40). Views without MSAA and
/// every prepass cut the coverage modes at 0.35 (Bevy's MAY_DISCARD fallback).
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
            Some("mask50") => Self::Mask(0.5),
            Some("mask35") => Self::Mask(0.35),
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
        assert_eq!(shader.matches("faded(out.color, range, card.fog, card.fog_range.x)").count(), 3);
        assert_eq!(shader.matches("main_pass_post_lighting_processing(pbr,").count(), 3);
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
        assert!(shader.contains("const NO_SAMPLES_CUTOFF: f32 = 0.35;"));
        assert!(shader.contains("card_alpha(pbr.material, colour, fwidth(colour.a))"));
        // The colour passes sample one mip sharper, the depth pass does not.
        assert!(shader.contains("const ATLAS_BIAS: f32 = -1.0;"));
        assert!(shader.contains("const ATLAS_BIAS: f32 = 0.0;"));
    }
}
