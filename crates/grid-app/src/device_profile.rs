//! Runs the desktop build on a graphics device cut down to what a weaker GPU
//! offers (`[diagnostics] device_profile`, legacy `GRID_DEVICE_PROFILE`).
//!
//! A phone GPU differs from the desktop in the features and limits of its
//! device, and in the path Bevy picks from them. Below a driver version Bevy
//! builds mesh data on the CPU, and then whole groups of render resources do
//! not exist. No desktop run reached that path, so a race that panicked on
//! every such phone passed all checks here (row 494, GitHub issue 102).
//!
//! A profile reproduces those three things on any desktop GPU that has at
//! least the same capabilities. It does not reproduce the driver itself: its
//! bugs, its speed and its shader compiler still need the phone.

use bevy::prelude::*;
use bevy::render::{RenderApp, RenderStartup};
use bevy::render::batching::gpu_preprocessing::{DrigGpuPreprocessingCap, GpuPreprocessingMode, GpuPreprocessingSupport};
use bevy::render::settings::{WgpuFeatures, WgpuLimits, WgpuSettings};

/// The names the setting accepts.
pub(crate) const NAMES: &[&str] = &["mali-g68-r32", "cpu-mesh"];

struct Profile {
    name: &'static str,
    /// The only features the device may have; `None` leaves them all.
    features: Option<WgpuFeatures>,
    /// Upper bounds for the device's limits.
    limits: Option<WgpuLimits>,
    /// The most GPU preprocessing Bevy may choose.
    preprocessing: GpuPreprocessingMode,
}

fn profile(name: &str) -> Option<Profile> {
    match name {
        "mali-g68-r32" => Some(Profile {
            name: "mali-g68-r32",
            features: Some(mali_g68_features()),
            limits: Some(mali_g68_limits()),
            // Bevy needs Mali driver 48 or newer for GPU preprocessing.
            preprocessing: GpuPreprocessingMode::None,
        }),
        // The full device, with only the mesh data built on the CPU: tells a
        // fault of that path from a missing feature or limit.
        "cpu-mesh" => Some(Profile {
            name: "cpu-mesh",
            features: None,
            limits: None,
            preprocessing: GpuPreprocessingMode::None,
        }),
        _ => None,
    }
}

fn active() -> Option<Profile> {
    profile(crate::settings::diagnostics().device_profile.as_deref()?)
}

pub(crate) fn is_active() -> bool { active().is_some() }

/// The features a Mali-G68 MC4 with driver r32p1 reported in the player log
/// of GitHub issue 102.
fn mali_g68_features() -> WgpuFeatures {
    use WgpuFeatures as F;
    F::TEXTURE_FORMAT_16BIT_NORM
        | F::TEXTURE_COMPRESSION_ASTC_HDR
        | F::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES
        | F::TIMESTAMP_QUERY_INSIDE_ENCODERS
        | F::TIMESTAMP_QUERY_INSIDE_PASSES
        | F::MAPPABLE_PRIMARY_BUFFERS
        | F::TEXTURE_BINDING_ARRAY
        | F::BUFFER_BINDING_ARRAY
        | F::STORAGE_RESOURCE_BINDING_ARRAY
        | F::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING
        | F::STORAGE_TEXTURE_ARRAY_NON_UNIFORM_INDEXING
        | F::PARTIALLY_BOUND_BINDING_ARRAY
        | F::ADDRESS_MODE_CLAMP_TO_ZERO
        | F::ADDRESS_MODE_CLAMP_TO_BORDER
        | F::CLEAR_TEXTURE
        | F::MULTIVIEW
        | F::TEXTURE_ATOMIC
        | F::TEXTURE_FORMAT_NV12
        | F::SHADER_I16
        | F::SHADER_EARLY_DEPTH_TEST
        | F::SUBGROUP
        | F::SUBGROUP_BARRIER
        | F::PIPELINE_CACHE
        | F::VULKAN_GOOGLE_DISPLAY_TIMING
        | F::PASSTHROUGH_SHADERS
        | F::SELECTIVE_MULTIVIEW
        | F::MULTISAMPLE_ARRAY
        | F::SHADER_DRAW_INDEX
        | F::MEMORY_DECORATION_COHERENT
        | F::MEMORY_DECORATION_VOLATILE
        | F::DEPTH_CLIP_CONTROL
        | F::DEPTH32FLOAT_STENCIL8
        | F::TEXTURE_COMPRESSION_ETC2
        | F::TEXTURE_COMPRESSION_ASTC
        | F::TEXTURE_COMPRESSION_ASTC_SLICED_3D
        | F::TIMESTAMP_QUERY
        | F::INDIRECT_FIRST_INSTANCE
        | F::SHADER_F16
        | F::RG11B10UFLOAT_RENDERABLE
        | F::FLOAT32_FILTERABLE
        | F::IMMEDIATES
        | F::PRIMITIVE_INDEX
}

/// The Vulkan limits of a Mali-G68 with driver r32p1, as wgpu derives them
/// (public report https://vulkan.gpuinfo.org/displayreport.php?id=51501: the
/// same driver generation in another phone). Limits not named keep wgpu's
/// defaults, which are 0 for ray tracing and mesh shaders.
fn mali_g68_limits() -> WgpuLimits {
    WgpuLimits {
        max_texture_dimension_1d: 16384,
        max_texture_dimension_2d: 16384,
        max_texture_dimension_3d: 16384,
        max_texture_array_layers: 4096,
        max_bind_groups: 4,
        max_bindings_per_bind_group: 500_000,
        max_dynamic_uniform_buffers_per_pipeline_layout: 32,
        max_dynamic_storage_buffers_per_pipeline_layout: 32,
        max_sampled_textures_per_shader_stage: 500_000,
        max_samplers_per_shader_stage: 500_000,
        max_storage_buffers_per_shader_stage: 500_000,
        max_storage_textures_per_shader_stage: 500_000,
        max_uniform_buffers_per_shader_stage: 36,
        max_binding_array_elements_per_shader_stage: 500_000,
        max_binding_array_sampler_elements_per_shader_stage: 500_000,
        max_uniform_buffer_binding_size: 65536,
        max_storage_buffer_binding_size: 256 << 20,
        max_vertex_buffers: 32,
        max_buffer_size: i32::MAX as u64,
        max_vertex_attributes: 32,
        max_vertex_buffer_array_stride: 2048,
        max_inter_stage_shader_variables: 31,
        min_uniform_buffer_offset_alignment: 16,
        min_storage_buffer_offset_alignment: 64,
        max_color_attachments: 8,
        max_color_attachment_bytes_per_sample: 128,
        max_compute_workgroup_storage_size: 32768,
        max_compute_invocations_per_workgroup: 512,
        max_compute_workgroup_size_x: 512,
        max_compute_workgroup_size_y: 512,
        max_compute_workgroup_size_z: 512,
        max_compute_workgroups_per_dimension: u32::MAX,
        max_immediate_size: 256,
        max_multiview_view_count: 8,
        ..WgpuLimits::default()
    }
}

/// Cuts the device settings down to the profile. Without one, nothing changes.
pub(crate) fn restrict(settings: &mut WgpuSettings) {
    let Some(profile) = active() else { return };
    if let Some(allowed) = profile.features {
        let removed = WgpuFeatures::all().difference(allowed);
        settings.disabled_features = Some(settings.disabled_features.unwrap_or(WgpuFeatures::empty()) | removed);
    }
    if let Some(limits) = profile.limits {
        settings.constrained_limits = Some(limits);
    }
    println!("device_profile name={} (diagnostic: a weaker GPU's features, limits and mesh path)", profile.name);
}

/// Logs the GPU preprocessing Bevy chooses in the render app of `app`, and
/// caps it when a profile is on. Call after the renderer plugin and before
/// the plugins finish.
pub(crate) fn install(app: &mut App) {
    let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
    if let Some(profile) = active() {
        render.insert_resource(DrigGpuPreprocessingCap(profile.preprocessing));
    }
    render.add_systems(RenderStartup, report);
}

/// Bevy says this only through `info!`, which a player's log does not carry.
fn report(support: Option<Res<GpuPreprocessingSupport>>, cap: Option<Res<DrigGpuPreprocessingCap>>) {
    let Some(support) = support else { return };
    let mode = match support.max_supported_mode {
        GpuPreprocessingMode::None => "none (mesh data built on the CPU)",
        GpuPreprocessingMode::PreprocessingOnly => "preprocessing",
        GpuPreprocessingMode::Culling => "culling",
    };
    println!("gpu_preprocessing mode={mode} capped={}", cap.is_some());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_has_a_profile_without_gpu_preprocessing() {
        for name in NAMES {
            let profile = profile(name).unwrap();
            assert_eq!(profile.name, *name);
            assert!(profile.preprocessing == GpuPreprocessingMode::None);
        }
        assert!(profile("adreno").is_none());
    }

    #[test]
    fn the_mali_profile_lacks_what_the_phone_lacks() {
        let features = mali_g68_features();
        for absent in [
            WgpuFeatures::TEXTURE_COMPRESSION_BC,
            WgpuFeatures::MULTI_DRAW_INDIRECT_COUNT,
            WgpuFeatures::FLOAT32_BLENDABLE,
            WgpuFeatures::DUAL_SOURCE_BLENDING,
            WgpuFeatures::CLIP_DISTANCES,
            WgpuFeatures::CONSERVATIVE_RASTERIZATION,
            WgpuFeatures::PIPELINE_STATISTICS_QUERY,
            WgpuFeatures::EXPERIMENTAL_RAY_QUERY,
        ] {
            assert!(!features.intersects(absent), "{absent:?}");
        }
    }
}
