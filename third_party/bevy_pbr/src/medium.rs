use bevy_color::ColorToComponents;
use bevy_light::atmosphere::{ScatteringMedium, ScatteringTerm};

use bevy_app::{App, Plugin};
use bevy_asset::AssetId;
use bevy_ecs::{
    resource::Resource,
    system::{Commands, Res, SystemParamItem},
};
use bevy_math::{ops, Vec4};
use bevy_render::{
    render_asset::{PrepareAssetError, RenderAsset, RenderAssetPlugin},
    render_resource::{
        Extent3d, FilterMode, Sampler, SamplerDescriptor, Texture, TextureDataOrder,
        TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureView,
        TextureViewDescriptor,
    },
    renderer::{RenderDevice, RenderQueue},
    settings::WgpuFeatures,
    RenderApp, RenderStartup,
};
use smallvec::SmallVec;

#[doc(hidden)]
pub struct ScatteringMediumPlugin;

impl Plugin for ScatteringMediumPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(RenderAssetPlugin::<GpuScatteringMedium>::default());

        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.add_systems(RenderStartup, init_scattering_medium_sampler);
        }
    }
}

/// The GPU representation of a [`ScatteringMedium`].
pub struct GpuScatteringMedium {
    /// The terms of the scattering medium.
    pub terms: SmallVec<[ScatteringTerm; 1]>,
    /// The resolution at which to sample the falloff distribution of each
    /// scattering term.
    pub falloff_resolution: u32,
    /// The resolution at which to sample the phase function of each
    /// scattering term.
    pub phase_resolution: u32,
    /// The `density_lut`, a 2D `falloff_resolution x 2` LUT which contains the
    /// medium's optical density with respect to the atmosphere's "falloff parameter",
    /// a linear value which is 1.0 at the planet's surface and 0.0 at the edge of
    /// space. The first and second rows correspond to absorption density and
    /// scattering density respectively.
    pub density_lut: Texture,
    /// The default [`TextureView`] of the `density_lut`
    pub density_lut_view: TextureView,
    /// The `scattering_lut`, a 2D `falloff_resolution x phase_resolution` LUT which
    /// contains the medium's scattering density multiplied by the phase function, with
    /// the U axis corresponding to the falloff parameter and the V axis corresponding
    /// to a nonlinear mapping of `neg_LdotV`, where `neg_LdotV` is the dot product of
    /// the light direction and the incoming view vector.
    pub scattering_lut: Texture,
    /// The default [`TextureView`] of the `scattering_lut`
    pub scattering_lut_view: TextureView,
}

impl RenderAsset for GpuScatteringMedium {
    type SourceAsset = ScatteringMedium;

    type Param = (Res<'static, RenderDevice>, Res<'static, RenderQueue>);

    fn prepare_asset(
        source_asset: Self::SourceAsset,
        _asset_id: AssetId<Self::SourceAsset>,
        (render_device, render_queue): &mut SystemParamItem<Self::Param>,
        _previous_asset: Option<&Self>,
    ) -> Result<Self, PrepareAssetError<Self::SourceAsset>> {
        let mut density: Vec<Vec4> =
            Vec::with_capacity(2 * source_asset.falloff_resolution as usize);

        density.extend((0..source_asset.falloff_resolution).map(|i| {
            let falloff = (i as f32 + 0.5) / source_asset.falloff_resolution as f32;

            source_asset
                .terms
                .iter()
                .map(|term| term.absorption.extend(0.0) * term.falloff.sample(falloff))
                .sum::<Vec4>()
        }));

        density.extend((0..source_asset.falloff_resolution).map(|i| {
            let falloff = (i as f32 + 0.5) / source_asset.falloff_resolution as f32;

            source_asset
                .terms
                .iter()
                .map(|term| term.scattering.extend(0.0) * term.falloff.sample(falloff))
                .sum::<Vec4>()
        }));

        let mut scattering: Vec<Vec4> = Vec::with_capacity(
            source_asset.falloff_resolution as usize * source_asset.phase_resolution as usize,
        );

        // Define the power curve parameter for the nonlinear phase mapping
        const PHASE_MAPPING_N: f32 = 0.5;
        let inv_n = 1.0 / PHASE_MAPPING_N;

        scattering.extend(
            (0..source_asset.falloff_resolution * source_asset.phase_resolution).map(|raw_i| {
                let i = raw_i % source_asset.phase_resolution;
                let j = raw_i / source_asset.phase_resolution;
                let falloff = (i as f32 + 0.5) / source_asset.falloff_resolution as f32;
                let phase = (j as f32 + 0.5) / source_asset.phase_resolution as f32;

                // Nonlinear phase mapping to mitigate banding in low-resolution LUTs.
                // Phase functions peak at forward/backward scattering. Linearly
                // sampling these regions causes banding. The power curve (n < 1)
                // allocates more texels near the peaks.
                let s = 2.0 * phase - 1.0;
                let neg_l_dot_v = s.signum() * (1.0 - ops::powf(1.0 - s.abs(), inv_n));

                source_asset
                    .terms
                    .iter()
                    .filter_map(|term| {
                        let f = term.falloff.sample(falloff);
                        term.phase
                            .sample(neg_l_dot_v)
                            .map(|phase| (term.scattering * phase.to_vec3() * f).extend(0.0))
                    })
                    .sum::<Vec4>()
            }),
        );

        // DRIG patch (row 506): these LUTs are sampled with a linear sampler, and
        // Adreno cannot filter 32-bit floats.
        let half = half_float_luts(render_device);
        let format = if half {
            TextureFormat::Rgba16Float
        } else {
            TextureFormat::Rgba32Float
        };

        let density_lut = render_device.create_texture_with_data(
            render_queue,
            &TextureDescriptor {
                label: source_asset
                    .label
                    .as_deref()
                    .map(|label| format!("{}_density_lut", label))
                    .as_deref()
                    .or(Some("scattering_medium_density_lut")),
                size: Extent3d {
                    width: source_asset.falloff_resolution,
                    height: 2,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format,
                usage: TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            TextureDataOrder::LayerMajor,
            &lut_bytes(&density, half),
        );

        let density_lut_view = density_lut.create_view(&TextureViewDescriptor {
            label: source_asset
                .label
                .as_deref()
                .map(|label| format!("{}_density_lut_view", label))
                .as_deref()
                .or(Some("scattering_medium_density_lut_view")),
            ..Default::default()
        });

        let scattering_lut = render_device.create_texture_with_data(
            render_queue,
            &TextureDescriptor {
                label: source_asset
                    .label
                    .as_deref()
                    .map(|label| format!("{}_scattering_lut", label))
                    .as_deref()
                    .or(Some("scattering_medium_scattering_lut")),
                size: Extent3d {
                    width: source_asset.falloff_resolution,
                    height: source_asset.phase_resolution,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format,
                usage: TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            TextureDataOrder::LayerMajor,
            &lut_bytes(&scattering, half),
        );

        let scattering_lut_view = scattering_lut.create_view(&TextureViewDescriptor {
            label: source_asset
                .label
                .as_deref()
                .map(|label| format!("{}_scattering_lut", label))
                .as_deref()
                .or(Some("scattering_medium_scattering_lut_view")),
            ..Default::default()
        });

        Ok(Self {
            terms: source_asset.terms,
            falloff_resolution: source_asset.falloff_resolution,
            phase_resolution: source_asset.phase_resolution,
            density_lut,
            density_lut_view,
            scattering_lut,
            scattering_lut_view,
        })
    }
}

/// DRIG patch (row 506): the LUTs hold their values times this power of two and
/// `atmosphere/functions.wgsl` (`MEDIUM_LUT_SCALE`) divides it out. Densities are
/// around 1e-6 per metre, where a half float keeps only a few bits; a power of
/// two leaves the 32-bit LUT's values exact.
const MEDIUM_LUT_SCALE: f32 = 65536.0;

/// Whether the LUTs use half floats: the device cannot filter 32-bit floats, or
/// `GRID_BEVY_ATMOSPHERE_HALF=1` asks for it (to compare the two on one device).
fn half_float_luts(render_device: &RenderDevice) -> bool {
    !render_device
        .features()
        .contains(WgpuFeatures::FLOAT32_FILTERABLE)
        || std::env::var("GRID_BEVY_ATMOSPHERE_HALF").is_ok_and(|value| value.trim() == "1")
}

/// The scaled texels as `Rgba16Float` (`half`) or `Rgba32Float` bytes.
fn lut_bytes(texels: &[Vec4], half: bool) -> Vec<u8> {
    let values = texels
        .iter()
        .flat_map(|texel| (*texel * MEDIUM_LUT_SCALE).to_array());
    if half {
        values.flat_map(|v| half_bits(v).to_ne_bytes()).collect()
    } else {
        values.flat_map(f32::to_ne_bytes).collect()
    }
}

/// `value` as IEEE half-float bits, rounded to nearest even and clamped to the
/// largest finite half.
fn half_bits(value: f32) -> u16 {
    let sign = ((value.to_bits() >> 16) & 0x8000) as u16;
    let magnitude = value.abs().min(65504.0);
    if magnitude < 1.0 / 16384.0 {
        // Subnormal: a count of 2^-24 steps.
        return sign | (magnitude * 16_777_216.0).round_ties_even() as u16;
    }
    let bits = magnitude.to_bits();
    let rounded = bits + 0x0fff + ((bits >> 13) & 1);
    sign | ((rounded - (112 << 23)) >> 13) as u16
}

/// The default sampler for all scattering media LUTs.
///
/// Just a bilinear clamp-to-edge sampler, nothing fancy.
#[derive(Resource)]
pub struct ScatteringMediumSampler(Sampler);

impl ScatteringMediumSampler {
    pub fn sampler(&self) -> &Sampler {
        &self.0
    }
}

fn init_scattering_medium_sampler(mut commands: Commands, render_device: Res<RenderDevice>) {
    let sampler = render_device.create_sampler(&SamplerDescriptor {
        label: Some("scattering_medium_sampler"),
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..Default::default()
    });

    commands.insert_resource(ScatteringMediumSampler(sampler));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_floats_round_to_nearest_and_clamp() {
        for (value, bits) in [
            (0.0, 0),
            (1.0, 0x3c00),
            (-2.0, 0xc000),
            (65504.0, 0x7bff),
            (1e9, 0x7bff),
            (1.0 / 16384.0, 0x0400),
            (1.0 / 16_777_216.0, 0x0001),
            (1.0 + 1.0 / 2048.0, 0x3c00),
            (1.0 + 3.0 / 2048.0, 0x3c02),
        ] {
            assert_eq!(half_bits(value), bits, "{value}");
        }
    }

    #[test]
    fn earth_densities_keep_their_precision_as_half_floats() {
        // Rayleigh, Mie and ozone coefficients per metre, and 1 % of each.
        for v in [5.802e-6, 33.1e-6, 3.996e-6, 0.650e-6, 5.802e-8, 0.650e-8_f32] {
            let bytes = lut_bytes(&[Vec4::splat(v)], true);
            let bits = u32::from(u16::from_ne_bytes([bytes[0], bytes[1]]));
            let stored = f32::from_bits((bits << 13) + (112 << 23)) / MEDIUM_LUT_SCALE;
            assert!((stored / v - 1.0).abs() < 1.0 / 2048.0, "{v} -> {stored}");
        }
    }
}
