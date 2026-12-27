//! `grid::display_blend`: the shader functions that blend a transparent card on
//! display values, as the original does (docs/LIGHT_SHAFTS.md "Blending"), and
//! the material of the particles that need nothing else ([`CardMaterial`]).
use bevy::{
    asset::uuid_handle,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};

const SHADER: Handle<Shader> = uuid_handle!("0d5b7c1e-94a2-4f38-8e61-b3f0c27a9d54");
const CARD: Handle<Shader> = uuid_handle!("5e0f2a9b-7c36-4d18-a4f7-6b1d93c8e270");

/// Makes the functions importable. Every material that uses them calls this.
pub(crate) fn install(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let shader = Shader::from_wgsl(include_str!("display_blend.wgsl"), "grid_display_blend.wgsl");
    app.world_mut().resource_mut::<Assets<Shader>>().insert(SHADER.id(), shader)?;
    Ok(())
}

/// Registers [`CardMaterial`] (once).
pub(crate) fn install_cards(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    if app.is_plugin_added::<MaterialPlugin<CardMaterial>>() {
        return Ok(());
    }
    install(app)?;
    let shader = Shader::from_wgsl(include_str!("display_card.wgsl"), "grid_display_card.wgsl");
    app.world_mut().resource_mut::<Assets<Shader>>().insert(CARD.id(), shader)?;
    app.add_plugins(MaterialPlugin::<CardMaterial>::default());
    Ok(())
}

/// A particle card: a standard material, lit or not, whose result is blended
/// (or added) on display values.
pub(crate) type CardMaterial = ExtendedMaterial<StandardMaterial, Card>;

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub(crate) struct Card {
    /// x: 1 adds (SRC_ALPHA, ONE), 0 blends; y and z: the display values of
    /// the background the result is right for.
    #[uniform(100)]
    controls: Vec4,
}

impl MaterialExtension for Card {
    fn fragment_shader() -> ShaderRef {
        CARD.into()
    }
}

/// The card of a standard particle material: `Add` adds, everything else
/// blends by the source's alpha. The road, grass and barriers behind a
/// particle lie between 0.1 and 0.6; light is added over a dark car or road.
pub(crate) fn card(mut base: StandardMaterial) -> CardMaterial {
    let adds = base.alpha_mode == AlphaMode::Add;
    base.alpha_mode = AlphaMode::Premultiplied;
    let controls = if adds { Vec4::new(1., 0.2, 0., 0.) } else { Vec4::new(0., 0.1, 0.6, 0.) };
    CardMaterial { base, extension: Card { controls } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_keeps_its_light_and_hands_its_blending_to_the_shader() {
        let of = |alpha_mode, unlit| card(StandardMaterial { alpha_mode, unlit, ..default() });
        let (flame, chip) = (of(AlphaMode::Add, true), of(AlphaMode::Blend, false));
        for c in [&flame, &chip] {
            assert_eq!(c.base.alpha_mode, AlphaMode::Premultiplied);
        }
        assert!(flame.base.unlit && !chip.base.unlit);
        assert_eq!((flame.extension.controls.x, chip.extension.controls.x), (1., 0.));
    }
}
