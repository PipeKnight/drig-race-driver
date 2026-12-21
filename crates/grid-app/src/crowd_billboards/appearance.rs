//! Installed texture variants and palettes shared by standing meshes and cards.

use super::{
    AnyResult, Image, RenderAssetUsages, Row, Spec, crowd_preview, field, palette_colours,
    population, stance_scale_ranges, variant_spec,
};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

const PALETTE_ROWS: usize = 4096;

pub(super) struct Bank {
    pub(super) texels: Vec<[u8; 4]>,
    pub(super) cards: Vec<Option<Spec>>,
    scale_stream: u32,
}

impl Bank {
    pub(super) fn new() -> Self {
        Self {
            texels: Vec::new(),
            cards: vec![None],
            scale_stream: 1,
        }
    }

    pub(super) fn assign(
        &mut self,
        template: &population::Template,
        rows: &mut [Row],
    ) -> AnyResult<()> {
        // This arm covers the installed implicit variant/palette policy.
        // An unsupported override keeps the group's existing appearance.
        if template
            .map_fields
            .iter()
            .chain(&template.map_reference_fields)
            .any(|(key, _)| matches!(key.as_str(), "textureVariant" | "colourSet"))
        {
            return Err("named standing appearance selection is unsupported".into());
        }
        let mut start = (self.texels.len() / 3).max(1);
        let mut selections = Vec::new();
        let mut texels = Vec::new();
        let mut cards = Vec::new();
        let scale = stance_scale_ranges(template)?;
        for variant in &template.variants {
            let skin = variant
                .skin_fields
                .as_ref()
                .ok_or("standing variant skinData absent")?;
            let page: u32 = field(skin, "textureShift")?.parse()?;
            let count = variant.colour_sets.len();
            if page > 3 || count == 0 || count > PALETTE_ROWS - start {
                return Err("standing atlas page or palette bank out of range".into());
            }
            let card = variant_spec(variant, scale)?;
            for set in &variant.colour_sets {
                for colour in palette_colours(set)? {
                    let rgba = colour.to_array();
                    if !rgba.iter().all(|c| (0. ..=1.).contains(c)) {
                        return Err("standing palette outside normalized RGB".into());
                    }
                    texels.push(rgba.map(|c| (c * 255.) as u8));
                }
                cards.push(card.clone());
            }
            selections.push((page, start, count));
            start += count;
        }
        if selections.is_empty() || rows.is_empty() {
            return Ok(());
        }
        let [height_range, width_range] = scale;
        if self.texels.is_empty() {
            // Index zero selects the existing uniform tints.
            self.texels.extend([[0; 4]; 3]);
        }
        self.texels.extend(texels);
        self.cards.extend(cards);
        // append_group wrote these identities in ascending placement ordinal.
        // Native visits that order in reverse, drawing variant, palette,
        // animation, height and width. Animation still uses the live pose clock.
        // Tag bits 0..7 are reserved for the existing mesh coverage byte.
        for row in rows.iter_mut().rev() {
            // Choose once per scene instance. The original process-owned
            // stream also depends on earlier screens and route loads.
            let identity = row.position.to_array().map(f32::to_bits);
            let [group, ordinal] = row.source.map(|index| index as u32);
            let choice = identity.into_iter().chain([group, ordinal]).fold(
                0x811c_9dc5u32,
                |hash, word| (hash ^ word).wrapping_mul(0x0100_0193),
            );
            let (page, first, count) = selections[(choice >> 16) as usize % selections.len()];
            let palette = first + (choice & 0xffff) as usize % count;
            // Preserve the established scale sequence independently of the
            // representation and appearance picked for this placement.
            for _ in 0..3 {
                draw(&mut self.scale_stream, 1);
            }
            let height = draw(&mut self.scale_stream, 10_000) as u16;
            let width = draw(&mut self.scale_stream, 10_000) as u16;
            row.standing_scale = Some(crowd_preview::source_instance_scale(
                height_range, width_range, height, width,
            ));
            row.standing_appearance = (page << 8) | ((palette as u32) << 10);
        }
        Ok(())
    }
}

pub(super) fn draw(state: &mut u32, count: usize) -> usize {
    *state = state.wrapping_mul(214_013).wrapping_add(2_531_011);
    ((*state >> 16) & 0x7fff) as usize % count
}

pub(super) fn image(texels: &[[u8; 4]]) -> Image {
    Image::new(
        Extent3d {
            width: 3,
            height: (texels.len() / 3) as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        texels.iter().flatten().copied().collect(),
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    )
}
