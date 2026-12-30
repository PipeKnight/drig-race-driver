//! DDS texture upload for GPUs with and without BC compression (P8,
//! docs/PLATFORMS_AND_INPUT_RESEARCH.md 7.2). Most Mali, Xclipse and
//! PowerVR phones lack `TEXTURE_COMPRESSION_BC`. The path is chosen once:
//! - `bc`: the image is exactly Bevy's DDS image, as before;
//! - `etc2`: BC1/BC3 textures come from the private ETC2 KTX2 cache
//!   (`texture_cache`), encoded on first use, same GPU memory as BC;
//! - `rgba8`: BC1/BC3 levels are decoded to RGBA8 at load (mips kept).
//!
//! Without BC the order is ETC2, then RGBA8. Diagnostics `texture_fallback`
//! `on`/`rgba8` forces RGBA8, `etc2` forces ETC2 (when the GPU has it); the
//! legacy `GRID_TEXTURE_FALLBACK` takes the same values. A forced value also
//! leaves BC off the device ([`render_creation`]), so the desktop fails like
//! a phone without BC whenever a BC texture slips through.
//!
//! The device, and so the path, exists only once the app runs; loaders that
//! build images while the app is assembled (the OSD scene) get the image of
//! the last path chosen, BC before any. Every app the game opens (the race,
//! the menu, the career screen and the loading screen, each with its own
//! device) adds [`UploadPlugin`] through `with_profile`: before the first frame
//! it chooses the path from that app's own device and puts the BC images
//! already made on it, and later any BC image added by any loader (F603;
//! GitHub issue 102: the loading screen's own app uploaded BC on a Mali GPU).
use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, ImageSampler, ImageType, TextureError},
    prelude::*,
    render::{
        render_resource::{TextureFormat, WgpuFeatures},
        renderer::RenderDevice,
    },
};
use std::{
    sync::atomic::{AtomicU8, AtomicU64, Ordering},
    time::Instant,
};

const BC: u8 = 0;
const ETC2: u8 = 1;
const RGBA8: u8 = 2;

static PATH: AtomicU8 = AtomicU8::new(BC);
static IMAGES: AtomicU64 = AtomicU64::new(0);
static DECODED: AtomicU64 = AtomicU64::new(0);
static UPLOAD_BYTES: AtomicU64 = AtomicU64::new(0);
static SOURCE_BYTES: AtomicU64 = AtomicU64::new(0);
static DECODE_NANOS: AtomicU64 = AtomicU64::new(0);
static LATE: AtomicU64 = AtomicU64::new(0);

fn choose(bc: bool, etc2: bool, forced: Option<&str>) -> (u8, &'static str) {
    match forced {
        Some("rgba8") => (RGBA8, "rgba8-cpu-decode (forced by texture_fallback)"),
        Some("etc2") if etc2 => (ETC2, "etc2-cache (forced by texture_fallback)"),
        Some("etc2") => (
            RGBA8,
            "rgba8-cpu-decode (etc2 forced but the GPU lacks ETC2)",
        ),
        _ if bc => (BC, "bc"),
        _ if etc2 => (ETC2, "etc2-cache (no BC support)"),
        _ => (RGBA8, "rgba8-cpu-decode (no BC or ETC2 support)"),
    }
}

/// The same finalized colour texels and sampler, viewed as encoded UNORM data
/// by an independent material consumer. Do not transcode the DDS a second time.
pub(crate) fn encoded_colour_copy(image: &Image) -> Option<Image> {
    let descriptor = &image.texture_descriptor;
    if descriptor.dimension != bevy::render::render_resource::TextureDimension::D2
        || descriptor.size.depth_or_array_layers != 1
        || descriptor.sample_count != 1
        || image.texture_view_descriptor.is_some()
        || !descriptor.view_formats.is_empty()
        || !image.data.as_ref().is_some_and(|bytes| !bytes.is_empty())
    {
        return None;
    }
    let format = match descriptor.format {
        TextureFormat::Bc1RgbaUnormSrgb if PATH.load(Ordering::Relaxed) == BC => TextureFormat::Bc1RgbaUnorm,
        TextureFormat::Bc3RgbaUnormSrgb if PATH.load(Ordering::Relaxed) == BC => TextureFormat::Bc3RgbaUnorm,
        TextureFormat::Rgba8UnormSrgb => TextureFormat::Rgba8Unorm,
        TextureFormat::Bgra8UnormSrgb => TextureFormat::Bgra8Unorm,
        TextureFormat::Etc2Rgb8UnormSrgb => TextureFormat::Etc2Rgb8Unorm,
        TextureFormat::Etc2Rgba8UnormSrgb => TextureFormat::Etc2Rgba8Unorm,
        _ => return None,
    };
    let mut encoded = image.clone();
    encoded.texture_descriptor.format = format;
    Some(encoded)
}

/// The renderer's device settings. A forced `texture_fallback` also leaves
/// `TEXTURE_COMPRESSION_BC` off the device, so a desktop GPU rejects every BC
/// texture as a Mali or Xclipse phone does (F603: the OSD's 48 BC3 textures
/// were only caught on a friend's Mali-G77). `GRID_NO_BINDLESS=1` leaves the
/// binding-array features off, so every bindless material (the car reflection
/// overlay, F865) takes its non-bindless bind group and shader path, as on a
/// GPU without descriptor indexing.
pub(crate) fn render_creation() -> bevy::render::settings::RenderCreation {
    let forced = crate::settings::diagnostics().texture_fallback.is_some();
    let no_bindless = crate::dev::var("GRID_NO_BINDLESS").is_ok_and(|v| v == "1");
    let mut disabled = WgpuFeatures::empty();
    disabled.set(WgpuFeatures::TEXTURE_COMPRESSION_BC, forced);
    disabled.set(
        WgpuFeatures::TEXTURE_BINDING_ARRAY | WgpuFeatures::BUFFER_BINDING_ARRAY,
        no_bindless,
    );
    let mut settings = bevy::render::settings::WgpuSettings {
        disabled_features: (!disabled.is_empty()).then_some(disabled),
        ..default()
    };
    crate::device_profile::restrict(&mut settings);
    device_policy(&mut settings);
    if let Some(dir) = pipeline_cache_dir(crate::dev::var("GRID_PIPELINE_CACHE").ok().as_deref()) {
        bevy::render::render_resource::drig_set_pipeline_cache_dir(dir);
    }
    bevy::render::settings::RenderCreation::Automatic(Box::new(settings))
}

/// What every GPU device of the game shares, the race's and the screens'
/// ([`ui_device`]): after a lost device, only the backends that were not lost
/// (row 198, `gpu_recovery`); DX12 left out where wgpu would not choose it
/// ([`drop_unreachable_dx12`]); and DRED switched on before a DX12 device
/// exists, because it records only for devices created after that (row 198).
fn device_policy(settings: &mut bevy::render::settings::WgpuSettings) {
    if let crate::gpu_recovery::Recovery::Avoid { backends, .. } =
        crate::gpu_recovery::recovery(crate::settings::data_dir())
    {
        settings.backends = Some(*backends);
    }
    drop_unreachable_dx12(settings);
    if settings.backends.is_none_or(|b| b.contains(wgpu::Backends::DX12)) {
        crate::gpu_dred::enable();
    }
}

/// The persistent pipeline cache's folder (F1111 step 5, patched
/// `bevy_render`, docs/PIPELINE_WARMUP.md 2.4): `<data dir>/pipeline-cache`;
/// `GRID_PIPELINE_CACHE=0` turns it off and any other value names the folder
/// (for cold and warm timing runs). Only backends with a wgpu pipeline cache
/// (Vulkan) use it.
fn pipeline_cache_dir(var: Option<&str>) -> Option<std::path::PathBuf> {
    match var {
        Some("0") => None,
        Some(dir) if !dir.is_empty() => Some(dir.into()),
        _ => Some(crate::settings::data_dir().join("pipeline-cache")),
    }
}

/// Leaves DX12 out of the backends when wgpu would not choose a DX12 adapter
/// anyway, so release builds lose wgpu's `VALIDATION_INDIRECT_CALL` (F868).
/// Bevy keeps that flag whenever DX12 is among the backends, because the
/// D3D12 backend needs it for its draw built-ins; `Backends::all()` always
/// contains DX12, even on Android. The flag adds a validation compute pass
/// per command buffer and per-draw tracking of every indirect draw to
/// `CommandEncoder::finish` (docs/PERFORMANCE.md, F868).
///
/// The chosen adapter stays the same: DX12 exists only on Windows, and there
/// wgpu sorts the adapters of all backends by device type with a stable sort
/// and lists Vulkan before DX12, so a Vulkan adapter of the best-ranked type
/// can never lose to a DX12 one. The probe enumerates only Vulkan (DX12
/// enumeration is what makes a full probe slow) and drops DX12 only when such
/// an adapter exists. `WGPU_BACKEND`, `WGPU_ADAPTER_NAME` and
/// `WGPU_VALIDATION_INDIRECT_CALL` keep Bevy's behaviour, and debug builds
/// keep the validation.
///
/// Those three are wgpu's own variables, which Bevy reads in every build, so
/// they are read here directly and not through `crate::dev`, which hides
/// developer variables in player builds. Through `crate::dev`, a player's
/// `WGPU_BACKEND=dx12` on a PC with a discrete Vulkan GPU removed the only
/// backend and the game stopped with "Unable to find a GPU" (GitHub issue 103).
/// DX12 also stays whenever Vulkan is not among the backends.
fn drop_unreachable_dx12(settings: &mut bevy::render::settings::WgpuSettings) {
    use wgpu::{Backends, InstanceFlags};
    let Some(backends) = settings.backends else {
        return;
    };
    let env_set = |name| std::env::var_os(name).is_some();
    if cfg!(debug_assertions)
        || !backends.contains(Backends::DX12)
        || !backends.contains(Backends::VULKAN)
        || env_set("WGPU_BACKEND")
        || env_set("WGPU_ADAPTER_NAME")
        || env_set("WGPU_VALIDATION_INDIRECT_CALL")
    {
        return;
    }
    let started = std::time::Instant::now();
    if cfg!(windows) && !vulkan_cannot_lose(vulkan_adapter_types(), settings.power_preference) {
        println!("render backends: no top-ranked Vulkan adapter, DX12 and indirect-call validation kept");
        return;
    }
    settings.backends = Some(backends - Backends::DX12);
    settings
        .instance_flags
        .remove(InstanceFlags::VALIDATION_INDIRECT_CALL);
    if cfg!(windows) {
        println!(
            "render backends: DX12 left out (top-ranked Vulkan adapter), probe {:.0} ms",
            started.elapsed().as_secs_f64() * 1000.0
        );
    }
}

/// Device types of this machine's Vulkan adapters, in wgpu's enumeration
/// order; probed once per process (the backend choice above and the car
/// reflections' default level, [`crate::car_reflections::Level::automatic`]).
pub(crate) fn vulkan_adapter_types() -> &'static [wgpu::DeviceType] {
    static TYPES: std::sync::OnceLock<Vec<wgpu::DeviceType>> = std::sync::OnceLock::new();
    TYPES.get_or_init(|| {
        let _turn = crate::start_watch::turn("graphics adapters");
        crate::start_watch::simulate("adapters");
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = wgpu::Backends::VULKAN;
        let instance = wgpu::Instance::new(desc);
        bevy::tasks::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN))
            .iter()
            .map(|a| a.get_info().device_type)
            .collect()
    })
}

/// The device type of the adapter `request_adapter` picks when a Vulkan
/// adapter wins whatever the later backends offer ([`vulkan_cannot_lose`]):
/// the type ranked first for the power preference, or the first adapter for
/// `None`. Otherwise another backend may win, and the type is not certain.
pub(crate) fn certain_vulkan_choice(
    vulkan: &[wgpu::DeviceType],
    power: wgpu::PowerPreference,
) -> Option<wgpu::DeviceType> {
    use wgpu::{DeviceType, PowerPreference};
    if !vulkan_cannot_lose(vulkan, power) {
        return None;
    }
    match power {
        PowerPreference::None => vulkan.first().copied(),
        PowerPreference::HighPerformance => Some(DeviceType::DiscreteGpu),
        PowerPreference::LowPower => Some(DeviceType::IntegratedGpu),
    }
}

/// wgpu-core `Instance::request_adapter` without a surface lists Vulkan
/// adapters before DX12 ones and stable-sorts them by device type for the
/// power preference (no sort for `None`); the first one wins. A Vulkan adapter
/// of the type ranked first therefore wins whatever DX12 offers.
fn vulkan_cannot_lose(vulkan: &[wgpu::DeviceType], power: wgpu::PowerPreference) -> bool {
    use wgpu::{DeviceType, PowerPreference};
    match power {
        PowerPreference::None => !vulkan.is_empty(),
        PowerPreference::HighPerformance => vulkan.contains(&DeviceType::DiscreteGpu),
        PowerPreference::LowPower => vulkan.contains(&DeviceType::IntegratedGpu),
    }
}

/// The upload path every app of the game takes ([`UploadPlugin`]).
pub(crate) struct UploadPlugin;

impl Plugin for UploadPlugin {
    fn build(&self, app: &mut App) {
        crate::device_profile::install(app);
        app.add_systems(PreStartup, configure)
            .add_systems(Last, convert_added);
    }
}

/// The path chosen from this app's own render device. Conversion in an app
/// follows it, never the process-wide [`PATH`]: the loading screen's app can
/// run while the race app is built, and each has its own device.
#[derive(Resource, Clone, Copy)]
struct AppPath(u8);

/// PreStartup, before any Startup system creates images: chooses the path
/// from this app's device and puts the BC images made while the app was built
/// on it. The process-wide [`PATH`], which loaders read while they make
/// images, follows the last device: every device of the process comes from
/// the same adapter with the same BC setting ([`ui_device`]), so they agree.
/// An app without a renderer (headless) uploads nothing.
fn configure(world: &mut World) {
    let Some(device) = world.get_resource::<RenderDevice>() else {
        return;
    };
    let path = device_path(device);
    PATH.store(path, Ordering::Relaxed);
    world.insert_resource(AppPath(path));
    convert_prebuilt(&mut world.resource_mut::<Assets<Image>>(), path);
}

/// The plugins of an app that renders only screen art (menu, career screen,
/// loading screen) and so does not take [`render_creation`]: Bevy's default
/// device settings with the [`device_policy`] every device shares, so a
/// device lost in the menu or on the loading screen is reported with DRED and
/// the next start avoids its backend here too (row 198). A forced
/// `texture_fallback` leaves BC off this device too, so a desktop run fails
/// like a phone without BC wherever a BC texture reaches any device; a
/// `device_profile` restricts this device as well. A hosted
/// app that reuses a kept device (`front_end_host::hosted`, applied after
/// this) keeps that one.
pub(crate) fn ui_device(plugins: bevy::app::PluginGroupBuilder) -> bevy::app::PluginGroupBuilder {
    let render_creation = if crate::settings::diagnostics().texture_fallback.is_some()
        || crate::device_profile::is_active()
    {
        render_creation()
    } else {
        let mut settings = bevy::render::settings::WgpuSettings::default();
        device_policy(&mut settings);
        bevy::render::settings::RenderCreation::Automatic(Box::new(settings))
    };
    crate::start_watch::around(plugins.set(bevy::render::RenderPlugin {
        render_creation,
        ..default()
    }))
}

fn device_path(device: &RenderDevice) -> u8 {
    let features = device.features();
    let bc = features.contains(WgpuFeatures::TEXTURE_COMPRESSION_BC);
    let etc2 = features.contains(WgpuFeatures::TEXTURE_COMPRESSION_ETC2);
    let forced = crate::settings::diagnostics().texture_fallback.as_deref();
    let (path, text) = choose(bc, etc2, forced);
    println!("texture upload: gpu_bc={bc} gpu_etc2={etc2} path={text}");
    if path == ETC2 {
        println!("texture cache: {}", crate::texture_cache::dir().display());
    }
    path
}

/// The original crowd loader retains the complete BC-block prefix of these
/// rectangular atlases. Their declared full mip chains have a trailing payload
/// that is larger than the tightly packed chain would be.
pub(crate) fn crowd_billboard_dds(texture: &grid_formats::texture::Texture<'_>) -> Vec<u8> {
    use grid_formats::texture::Format::{Bc1, Bc3};

    let (base, levels) = texture.validated_dds();
    if levels > 1
        || !matches!(texture.format, Bc1 | Bc3)
        || texture.width == texture.height
        || !texture.width.is_power_of_two()
        || !texture.height.is_power_of_two()
        || texture.declared_mip_levels != texture.width.max(texture.height).ilog2()
    {
        return base;
    }

    rectangular_bc_prefix(texture).unwrap_or(base)
}

/// Packed 2:1 vehicle banks reserve `width / 8 - 1` extra BC blocks
/// after the full chain. The allocation tail need not be zero.
fn vehicle_chain_size(texture: &grid_formats::texture::Texture<'_>) -> Option<usize> {
    use grid_formats::texture::Format::{Bc1, Bc2, Bc3, Bgra8};
    let block_bytes = match texture.format {
        Bc1 => 8,
        Bc2 | Bc3 => 16,
        Bgra8 => return None,
    };
    if texture.height >= 8
        && texture.width.is_power_of_two()
        && texture.width / 2 == texture.height
        && texture.declared_mip_levels == texture.width.ilog2()
    {
        let packed_size = (0..=texture.declared_mip_levels)
            .map(|i| texture.format.level_size((texture.width >> i).max(1), (texture.height >> i).max(1)))
            .sum::<usize>();
        let allocation_tail = (texture.width as usize / 8 - 1) * block_bytes;
        if texture.base_blocks.len() == texture.format.level_size(texture.width, texture.height)
            && texture.base_blocks.len() + texture.remaining_data.len() == packed_size + allocation_tail
        {
            return Some(packed_size);
        }
    }
    None
}

/// Vehicle lights and exterior glass dust use the original sampler's
/// tightly packed levels through 8×4.
pub(crate) fn packed_lamp_dds(texture: &grid_formats::texture::Texture<'_>) -> Vec<u8> {
    if vehicle_chain_size(texture).is_some()
        && let Some(dds) = rectangular_bc_prefix(texture)
    {
        return dds;
    }
    texture.validated_dds().0
}

/// Instrument BC1 banks contain the same levels through 1×1 with or
/// without nonzero allocation bytes. Validate only the measured chain.
pub(crate) fn packed_display_dds(texture: &grid_formats::texture::Texture<'_>) -> Vec<u8> {
    if texture.format == grid_formats::texture::Format::Bc1
        && let Some(size) = vehicle_chain_size(texture)
    {
        return grid_formats::texture::Texture {
            remaining_data: &texture.remaining_data[..size - texture.base_blocks.len()],
            ..*texture
        }
        .validated_dds().0;
    }
    texture.validated_dds().0
}

/// A rectangular BC animation can have allocated slots at the end of
/// its chain. Only complete blocks, down to a four-texel short axis,
/// belong to the colour sampler. Never feed the padded slots to Bevy.
pub(crate) fn animated_bc_prefix(texture: &grid_formats::texture::Texture<'_>) -> Option<Vec<u8>> {
    allocation_prefix(texture, true)
}

/// Planar scenery uploads stop at the last full block on the short axis.
/// The unused allocation can contain nonzero bytes. Require its exact
/// extent, and never expose that tail to the sampler or the decoder.
pub(crate) fn planar_bc_prefix(texture: &grid_formats::texture::Texture<'_>) -> Option<Vec<u8>> {
    use grid_formats::texture::Format::{Bc1, Bc3};
    if !matches!(texture.format, Bc1 | Bc3) {
        return None;
    }
    allocation_prefix(texture, false)
}

fn allocation_prefix(texture: &grid_formats::texture::Texture<'_>, check_padding: bool) -> Option<Vec<u8>> {
    use grid_formats::texture::Format::{Bc1, Bc2, Bc3, Bgra8};
    let block = match texture.format {
        Bc1 => 8,
        Bc2 | Bc3 => 16,
        Bgra8 => return None,
    };
    let short = texture.width.min(texture.height);
    let long = texture.width.max(texture.height);
    if short < 8 || short == long || !short.is_power_of_two() || !long.is_power_of_two()
        || texture.declared_mip_levels != long.ilog2()
    {
        return None;
    }

    // Validate the entire allocation, even though no texel in the last
    // slots is sampled. Distinguish it from a truncated or unrecognised tail.
    let mut tail = texture.remaining_data;
    let stride = short as usize / 4 * block;
    for level in 1..=texture.declared_mip_levels {
        let w = texture.width >> level;
        let h = texture.height >> level;
        let size = texture.format.level_size(w.max(1), h.max(1));
        let occupied = if w == 0 || h == 0 { stride } else { size };
        if occupied < size {
            return None;
        }
        let (slot, rest) = tail.split_at_checked(occupied)?;
        if check_padding && slot.get(size..)?.iter().any(|&v| v != 0) {
            return None;
        }
        tail = rest;
    }
    if !tail.is_empty() {
        return None;
    }
    rectangular_bc_prefix(texture)
}

#[test]
fn animated_atlas_rejects_bad_slots_and_stops_at_complete_blocks() {
    use grid_formats::texture::{Format, Texture};
    for (width, height, format, block) in [
        (64, 16, Format::Bc1, 8),
        (16, 64, Format::Bc3, 16),
    ] {
        // 64×16 → 32×8 → 16×4, two more short levels and two
        // separately allocated four-block slots. The last slot is nonzero.
        let base = vec![3; 64 * block];
        let mut tail = vec![0; (16 + 4 + 2 + 1 + 4 + 4) * block];
        tail[..16 * block].fill(5);
        tail[16 * block..20 * block].fill(7);
        tail[27 * block] = 9;
        let source = |bytes: &[u8], declared| {
            let texture = Texture {
                id: b"atlas", width, height, format, declared_mip_levels: declared,
                base_blocks: &base, remaining_data: bytes,
            };
            assert_eq!(texture.validated_dds().1, 1);
            animated_bc_prefix(&texture)
        };
        let dds = source(&tail, 6).unwrap();
        assert_eq!(u32::from_le_bytes(dds[28..32].try_into().unwrap()), 3);
        assert_eq!(&dds[128..128 + base.len()], &base);
        assert_eq!(&dds[128 + base.len()..], &tail[..20 * block]);
        assert!(source(&tail, 5).is_none());
        assert!(source(&tail[..tail.len() - 1], 6).is_none());
        tail[24 * block] = 1;
        assert!(source(&tail, 6).is_none());
    }
}

#[test]
fn planar_stops_before_nonzero_allocation_slots() {
    use grid_formats::texture::{Format, Texture};
    for (width, height) in [(32, 16), (16, 32)] {
        let base = [1; 32 * 8];
        let mut tail = [2; (8 + 2 + 1 + 1 + 4) * 8];
        let prefix = |bytes: &[u8], declared| planar_bc_prefix(&Texture {
            id: b"test", width, height, format: Format::Bc1, declared_mip_levels: declared,
            base_blocks: &base, remaining_data: bytes,
        });
        let dds = prefix(&tail, 5).unwrap();
        assert_eq!(u32::from_le_bytes(dds[28..32].try_into().unwrap()), 3);
        assert_eq!(&dds[128 + base.len()..], &tail[..80]);
        tail[80..].fill(97);
        assert_eq!(prefix(&tail, 5).unwrap(), dds);
        assert!(prefix(&tail[..tail.len()-1], 5).is_none());
        assert!(prefix(&tail, 4).is_none());
    }
}

fn rectangular_bc_prefix(texture: &grid_formats::texture::Texture<'_>) -> Option<Vec<u8>> {
    let mut width = texture.width / 2;
    let mut height = texture.height / 2;
    let mut mip_levels = 0;
    let mut used = 0;
    while width.min(height) >= 4 {
        used += texture.format.level_size(width, height);
        mip_levels += 1;
        width /= 2;
        height /= 2;
    }
    if mip_levels == 0 || texture.remaining_data.len() <= used {
        return None;
    }

    let (dds, levels) = grid_formats::texture::Texture {
        declared_mip_levels: mip_levels,
        remaining_data: &texture.remaining_data[..used],
        ..*texture
    }
    .validated_dds();
    (levels == mip_levels + 1).then_some(dds)
}

#[test]
fn display_bank_keeps_all_bc1_levels_without_uploading_allocation_bytes() {
    use grid_formats::texture::{Format, Texture};

    let mut bytes = vec![0x4a; 22_112];
    bytes[21_856..21_864].fill(0x71); // final 1×1 block
    bytes[21_864..].fill(0xc5);
    let texture = Texture {
        id: b"display",
        width: 256,
        height: 128,
        format: Format::Bc1,
        declared_mip_levels: 8,
        base_blocks: &bytes[..16_384],
        remaining_data: &bytes[16_384..],
    };
    assert_eq!(texture.validated_dds().1, 1);
    let dds = packed_display_dds(&texture);
    assert_eq!(u32::from_le_bytes(dds[28..32].try_into().unwrap()), 9);
    assert_eq!(&dds[128..], &bytes[..21_864]);
    let malformed = Texture { remaining_data: &bytes[16_384..22_111], ..texture };
    assert_eq!(packed_display_dds(&malformed), malformed.base_dds());
}

#[test]
fn packed_vehicle_bc3_banks_keep_the_source_mip_prefix() {
    use grid_formats::texture::{Format, Texture};

    for (width, height, levels, allocation_bytes) in [
        (512_u32, 256, 7, 175_808),
        (256, 128, 6, 44_224),
    ] {
        let packed_bytes: usize = (0..levels)
            .map(|level| Format::Bc3.level_size(width >> level, height >> level))
            .sum();
        let base_len = Format::Bc3.level_size(width, height);
        let mut bytes = vec![0x4a; allocation_bytes];
        bytes[packed_bytes..].fill(0xc5);
        let texture = Texture {
            id: b"glass_m1.tga",
            width,
            height,
            format: Format::Bc3,
            declared_mip_levels: width.ilog2(),
            base_blocks: &bytes[..base_len],
            remaining_data: &bytes[base_len..],
        };
        assert_eq!(texture.validated_dds().1, 1);
        let dds = packed_lamp_dds(&texture);
        assert_eq!(u32::from_le_bytes(dds[28..32].try_into().unwrap()), levels);
        assert_eq!(&dds[128..], &bytes[..packed_bytes]);
    }
}

#[test]
fn rectangular_crowd_atlas_retains_only_the_authored_bc_prefix() {
    use grid_formats::texture::{Format, Texture};

    for (width, height, format, expected_levels, surplus) in [
        (512, 256, Format::Bc3, 7, 1056),
        (512, 256, Format::Bc1, 7, 528),
    ] {
        let base_bytes = format.level_size(width, height);
        let tail_bytes = (1..expected_levels)
            .map(|i| format.level_size(width >> i, height >> i))
            .sum::<usize>();
        let base_blocks = vec![0x12; base_bytes];
        let mut remaining = vec![0x5a; tail_bytes + surplus];
        remaining[tail_bytes - 1] = 0x23;
        remaining[tail_bytes..].fill(0xcd);
        let texture = Texture {
            id: b"crowd.tga",
            width,
            height,
            format,
            declared_mip_levels: width.ilog2(),
            base_blocks: &base_blocks,
            remaining_data: &remaining,
        };
        assert_eq!(texture.validated_dds().1, 1);

        let dds = crowd_billboard_dds(&texture);
        assert_eq!(u32::from_le_bytes(dds[28..32].try_into().unwrap()), expected_levels);
        assert_eq!(&dds[128 + base_bytes..], &remaining[..tail_bytes]);

        let incomplete = Texture {
            remaining_data: &remaining[..tail_bytes - 1],
            ..texture
        };
        assert_eq!(crowd_billboard_dds(&incomplete), incomplete.base_dds());
    }
}

/// The sRGB image of one validated DDS (BC1, BC3 or BGRA8, with mips).
pub(crate) fn image(
    dds: &[u8],
    sampler: ImageSampler,
    usage: RenderAssetUsages,
) -> Result<Image, TextureError> {
    image_with_color_space(dds, sampler, usage, true, true, PATH.load(Ordering::Relaxed))
}

/// A car's body atlas (`_main.tga`) loses one level at most: the ribs of the
/// bare metal and the livery's letters are one to four texels wide.
const CAR_BODY_LEVELS: u32 = 1;

/// How many levels [`MipSkip`] may take from a car's colour map.
fn car_levels(name: &str) -> u32 {
    if name.ends_with("_main.tga") && crate::car_baked_shading::relief() { CAR_BODY_LEVELS } else { u32::MAX }
}

/// [`image`] for a car's colour map by its name.
pub(crate) fn image_car(
    name: &str,
    dds: &[u8],
    sampler: ImageSampler,
    usage: RenderAssetUsages,
) -> Result<Image, TextureError> {
    image_with_levels(dds, sampler, usage, true, car_levels(name), PATH.load(Ordering::Relaxed))
}

/// Linear data maps (normals and weights) use the same portable upload path.
pub(crate) fn image_linear(
    dds: &[u8],
    sampler: ImageSampler,
    usage: RenderAssetUsages,
) -> Result<Image, TextureError> {
    image_with_color_space(dds, sampler, usage, false, true, PATH.load(Ordering::Relaxed))
}

/// [`image`] for screen art (the HUD, the front end and its 3D worlds),
/// which [`MipSkip`] never shrinks: it is drawn near one texel per pixel.
pub(crate) fn image_ui(
    dds: &[u8],
    sampler: ImageSampler,
    usage: RenderAssetUsages,
) -> Result<Image, TextureError> {
    image_with_color_space(dds, sampler, usage, true, false, PATH.load(Ordering::Relaxed))
}

/// [`image_linear`] for screen art, never shrunk (see [`image_ui`]).
pub(crate) fn image_linear_ui(
    dds: &[u8],
    sampler: ImageSampler,
    usage: RenderAssetUsages,
) -> Result<Image, TextureError> {
    image_with_color_space(dds, sampler, usage, false, false, PATH.load(Ordering::Relaxed))
}

/// The phone mip-skip candidate (docs/ANDROID_GPU.md section 10): the perf
/// test word `mipskipN` drops the top `N` (1-3) mip levels of every world
/// texture at upload; `mipskipN_M` only of those whose larger side is at least
/// `M` texels. Rules combine, either as several words or joined by `+` in one
/// (`mipskip2_1024+1`: two levels from textures of 1024 and more, one from the
/// rest); each texture takes the rule with the largest minimum it reaches.
/// The image keeps its aspect and UVs, so the picture loses only near detail,
/// and the GPU stores and samples a quarter (one level) or a sixteenth (two
/// levels) of the texels. A texture keeps at least [`MIP_SKIP_FLOOR`] texels on
/// its shorter side, so small art is never shrunk. The mobile preset starts
/// from [`MOBILE_MIP_SKIP`] (phone pair neutral, F956); `mipskip0` turns the
/// skip off and `full` drops the mobile default with the rest of lean. The
/// desktop has none unless a word is given. The words are read once, before
/// any upload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MipSkip {
    /// `(levels, min_size)`, largest `min_size` first.
    pub rules: Vec<(u32, u32)>,
}

/// The shortest side, in texels, that the mip skip may leave a texture with.
pub(crate) const MIP_SKIP_FLOOR: u32 = 64;

/// The mobile preset's mip skip (`mipskip2_1024+1`, the owner's phone look of
/// 2026-11-26): two levels from textures of 1024 texels and more, one from the
/// rest.
pub(crate) const MOBILE_MIP_SKIP: [(u32, u32); 2] = [(2, 1024), (1, 0)];

impl MipSkip {
    /// All `mipskip` rules of a perf test value, if any; a later rule with the
    /// same minimum size replaces an earlier one.
    fn parse(words: &str) -> Option<Self> {
        let mut rules: Vec<(u32, u32)> = Vec::new();
        for word in words.split(',').map(str::trim) {
            let Some(rest) = word.strip_prefix("mipskip") else { continue };
            if rest == "0" {
                continue;
            }
            for part in rest.split('+') {
                let (levels, min) = part.split_once('_').unwrap_or((part, "0"));
                match (levels.parse::<u32>(), min.parse::<u32>()) {
                    (Ok(levels @ 1..=3), Ok(min_size)) => {
                        rules.retain(|r| r.1 != min_size);
                        rules.push((levels, min_size));
                    }
                    _ => warn!("perf_test: bad mip skip word {word:?} (mipskipN[_MINSIZE][+N[_MINSIZE]], N 1..3)"),
                }
            }
        }
        rules.sort_by_key(|a| std::cmp::Reverse(a.1));
        (!rules.is_empty()).then_some(Self { rules })
    }

    /// The skip for a perf test value and platform: the value's rules, else
    /// on the mobile preset [`MOBILE_MIP_SKIP`]; `mipskip0` anywhere turns it
    /// off, and `full` (the NORMAL base) drops the mobile default.
    fn resolve(words: Option<&str>, mobile: bool) -> Option<Self> {
        let words = words.unwrap_or("");
        let has = |w: &str| words.split(',').map(str::trim).any(|x| x == w);
        if has("mipskip0") {
            return None;
        }
        Self::parse(words)
            .or_else(|| (mobile && !has("full")).then(|| Self { rules: MOBILE_MIP_SKIP.to_vec() }))
    }

    fn at_most(&self, most: u32) -> Self {
        Self { rules: self.rules.iter().map(|&(levels, size)| (levels.min(most), size)).collect() }
    }

    /// Levels to drop from a texture whose larger side is `size`.
    fn levels_for(&self, size: u32) -> u32 {
        self.rules.iter().find(|r| size >= r.1).map_or(0, |r| r.0)
    }

    /// `2_1024+1_0`: the rules for summaries and run labels.
    pub(crate) fn label(&self) -> String {
        self.rules.iter().map(|(n, m)| format!("{n}_{m}")).collect::<Vec<_>>().join("+")
    }
}

/// The active mip skip, read once from the `perf_test` setting.
pub(crate) fn mip_skip() -> Option<&'static MipSkip> {
    static SKIP: std::sync::OnceLock<Option<MipSkip>> = std::sync::OnceLock::new();
    SKIP.get_or_init(|| {
        let skip = MipSkip::resolve(crate::settings::diagnostics().perf_test.as_deref(), crate::mobile::enabled());
        if let Some(s) = &skip {
            println!("texture upload: mip_skip rules={} floor={MIP_SKIP_FLOOR}", s.label());
        }
        skip
    })
    .as_ref()
}

static SKIPPED: AtomicU64 = AtomicU64::new(0);
static SKIPPED_BYTES: AtomicU64 = AtomicU64::new(0);

/// How many top levels a chain loses to `skip`.
fn levels_to_skip(skip: &MipSkip, (w, h): (u32, u32), levels: u32, (bw, bh): (u32, u32)) -> u32 {
    let mut n = skip.levels_for(w.max(h)).min(levels.saturating_sub(1));
    while n > 0
        && ((w.min(h) >> n) < MIP_SKIP_FLOOR || !(w >> n).is_multiple_of(bw) || !(h >> n).is_multiple_of(bh))
    {
        n -= 1;
    }
    n
}

/// The top levels of a car's colour map ([`image_car`]) that are never uploaded.
pub(crate) fn skipped_car_levels(name: &str, w: u32, h: u32, levels: u32) -> u32 {
    let most = car_levels(name);
    mip_skip().map_or(0, |skip| levels_to_skip(&skip.at_most(most), (w, h), levels, (4, 4)))
}

/// Drops the top mip levels that `skip` gives a single 2D image, as many as
/// its chain, [`MIP_SKIP_FLOOR`] and whole blocks at the new size allow, when
/// the GPU draws it (an image kept only in the main world is read by the CPU
/// at its full size). Returns the bytes dropped, 0 when the image is kept.
fn skip_mips(image: &mut Image, skip: &MipSkip) -> usize {
    let desc = &image.texture_descriptor;
    let size = desc.size;
    let format = desc.format;
    let (bw, bh) = format.block_dimensions();
    let Some(block) = format.block_copy_size(None) else { return 0 };
    if size.depth_or_array_layers != 1
        || desc.dimension != bevy::render::render_resource::TextureDimension::D2
        || image.texture_view_descriptor.is_some()
        || !image.asset_usage.contains(RenderAssetUsages::RENDER_WORLD)
    {
        return 0;
    }
    let n = levels_to_skip(skip, (size.width, size.height), desc.mip_level_count, (bw, bh));
    if n == 0 {
        return 0;
    }
    let (w, h) = (size.width >> n, size.height >> n);
    let dropped: usize = (0..n)
        .map(|l| {
            let (lw, lh) = ((size.width >> l).max(1), (size.height >> l).max(1));
            (lw.div_ceil(bw) * lh.div_ceil(bh) * block) as usize
        })
        .sum();
    let Some(data) = image.data.as_mut().filter(|d| d.len() > dropped) else { return 0 };
    data.drain(..dropped);
    image.texture_descriptor.size.width = w;
    image.texture_descriptor.size.height = h;
    image.texture_descriptor.mip_level_count -= n;
    SKIPPED.fetch_add(1, Ordering::Relaxed);
    SKIPPED_BYTES.fetch_add(dropped as u64, Ordering::Relaxed);
    dropped
}

fn image_with_color_space(
    dds: &[u8],
    sampler: ImageSampler,
    usage: RenderAssetUsages,
    srgb: bool,
    world: bool,
    path: u8,
) -> Result<Image, TextureError> {
    image_with_levels(dds, sampler, usage, srgb, if world { u32::MAX } else { 0 }, path)
}

/// `most`: how many levels [`MipSkip`] may take.
fn image_with_levels(
    dds: &[u8],
    sampler: ImageSampler,
    usage: RenderAssetUsages,
    srgb: bool,
    most: u32,
    path: u8,
) -> Result<Image, TextureError> {
    let _memory_tag = crate::mem_report::enter(crate::mem_report::Tag::Textures);
    let mut image = Image::from_buffer(
        dds,
        ImageType::Extension("dds"),
        CompressedImageFormats::BC,
        srgb,
        sampler,
        usage,
    )?;
    let source = image.data.as_ref().map_or(0, Vec::len) as u64;
    let skipped = match mip_skip() {
        Some(skip) if most > 0 => skip_mips(&mut image, &skip.at_most(most)),
        _ => 0,
    };
    // A shrunk image is not the DDS file any more: its ETC2 cache entry is
    // keyed by its own levels.
    convert(&mut image, (skipped == 0).then_some(dds), path)?;
    IMAGES.fetch_add(1, Ordering::Relaxed);
    SOURCE_BYTES.fetch_add(source, Ordering::Relaxed);
    UPLOAD_BYTES.fetch_add(
        image.data.as_ref().map_or(0, Vec::len) as u64,
        Ordering::Relaxed,
    );
    Ok(image)
}

/// Puts one BC1/BC2/BC3 image on the chosen path; false when nothing changed
/// (the path is BC, or another format). `key` names the ETC2 cache entry:
/// the DDS file, or without one the BC levels themselves.
fn convert(image: &mut Image, key: Option<&[u8]>, path: u8) -> Result<bool, TextureError> {
    if path == BC || !is_bc(image.texture_descriptor.format) {
        return Ok(false);
    }
    let start = Instant::now();
    let etc2 = if path == ETC2 {
        let key = key.unwrap_or_else(|| image.data.as_deref().unwrap_or_default());
        etc2_image(key, image).unwrap_or_else(|error| {
            warn!("ETC2 texture cache failed, using RGBA8: {error}");
            None
        })
    } else {
        None
    };
    let changed = match etc2 {
        Some(etc2) => {
            *image = etc2;
            true
        }
        None => decode_in_place(image)?,
    };
    if changed {
        DECODED.fetch_add(1, Ordering::Relaxed);
    }
    DECODE_NANOS.fetch_add(start.elapsed().as_nanos() as u64, Ordering::Relaxed);
    Ok(changed)
}

fn is_bc(format: TextureFormat) -> bool {
    matches!(
        format,
        TextureFormat::Bc1RgbaUnorm
            | TextureFormat::Bc1RgbaUnormSrgb
            | TextureFormat::Bc2RgbaUnorm
            | TextureFormat::Bc2RgbaUnormSrgb
            | TextureFormat::Bc3RgbaUnorm
            | TextureFormat::Bc3RgbaUnormSrgb
    )
}

/// The BC images already made (while the app was built) on `path`.
fn convert_prebuilt(images: &mut Assets<Image>, path: u8) {
    println!(
        "texture upload: images_before_startup={} bc={}",
        images.len(),
        images.iter().filter(|(_, i)| is_bc(i.texture_descriptor.format)).count()
    );
    let ids: Vec<AssetId<Image>> = images
        .iter()
        .filter(|(_, image)| is_bc(image.texture_descriptor.format))
        .map(|(id, _)| id)
        .collect();
    convert_ids(images, ids, "built", path);
}

/// Last, before extraction: BC images added this frame by any loader.
fn convert_added(
    path: Option<Res<AppPath>>,
    mut events: MessageReader<AssetEvent<Image>>,
    mut images: ResMut<Assets<Image>>,
) {
    let added: Vec<AssetId<Image>> = events
        .read()
        .filter_map(|event| match event {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => Some(*id),
            _ => None,
        })
        .collect();
    let Some(&AppPath(path)) = path.as_deref() else {
        return;
    };
    if path == BC {
        return;
    }
    let ids = added
        .into_iter()
        .filter(|id| images.get(*id).is_some_and(|i| is_bc(i.texture_descriptor.format)))
        .collect();
    convert_ids(&mut images, ids, "added", path);
}

fn convert_ids(images: &mut Assets<Image>, ids: Vec<AssetId<Image>>, when: &str, path: u8) {
    if ids.is_empty() || path == BC {
        return;
    }
    let (mut converted, mut failed) = (0, 0);
    for id in ids {
        let Some(mut image) = images.get_mut(id) else {
            continue;
        };
        match convert(&mut image, None, path) {
            Ok(true) => converted += 1,
            Ok(false) => {}
            Err(error) => {
                failed += 1;
                error!("texture upload: BC image {id:?} cannot be converted: {error}");
            }
        }
    }
    LATE.fetch_add(converted, Ordering::Relaxed);
    println!("texture upload: late_converted={converted} failed={failed} when={when}");
}

/// The ETC2 image of a BC1/BC3 DDS image; `None` for other formats.
fn etc2_image(dds: &[u8], bc: &Image) -> Result<Option<Image>, String> {
    let alpha = match bc.texture_descriptor.format {
        TextureFormat::Bc1RgbaUnormSrgb => false,
        TextureFormat::Bc3RgbaUnormSrgb => true,
        _ => return Ok(None),
    };
    let size = bc.texture_descriptor.size;
    if size.depth_or_array_layers != 1 {
        return Err("ETC2 cache supports single 2D images".into());
    }
    let ktx2 = crate::texture_cache::ktx2(
        dds,
        bc.data.as_deref().unwrap_or_default(),
        size.width,
        size.height,
        bc.texture_descriptor.mip_level_count,
        alpha,
    )?;
    Image::from_buffer(
        &ktx2,
        ImageType::Extension("ktx2"),
        CompressedImageFormats::ETC2,
        true,
        bc.sampler.clone(),
        bc.asset_usage,
    )
    .map(Some)
    .map_err(|e| e.to_string())
}

/// One line with the texel bytes created so far (GPU texture memory, and the
/// same again in the main world for MAIN_WORLD images).
pub(crate) fn summary() -> String {
    format!(
        "texture upload summary: path={} images={} decoded={} late_converted={} source_bytes={} upload_bytes={} decode_ms={:.1}{} {}",
        ["bc", "etc2", "rgba8"][usize::from(PATH.load(Ordering::Relaxed))],
        IMAGES.load(Ordering::Relaxed),
        DECODED.load(Ordering::Relaxed),
        LATE.load(Ordering::Relaxed),
        SOURCE_BYTES.load(Ordering::Relaxed),
        UPLOAD_BYTES.load(Ordering::Relaxed),
        DECODE_NANOS.load(Ordering::Relaxed) as f64 / 1e6,
        mip_skip().map_or_else(String::new, |s| format!(
            " mip_skip={} mip_skipped={} mip_skipped_bytes={}",
            s.label(),
            SKIPPED.load(Ordering::Relaxed),
            SKIPPED_BYTES.load(Ordering::Relaxed)
        )),
        crate::texture_cache::summary()
    )
}

/// Replaces BC1/BC2/BC3 levels by RGBA8 levels; other formats are kept.
pub(crate) fn decode_in_place(image: &mut Image) -> Result<bool, TextureError> {
    let (decoded, kind) = match image.texture_descriptor.format {
        TextureFormat::Bc1RgbaUnormSrgb => (TextureFormat::Rgba8UnormSrgb, Block::Bc1),
        TextureFormat::Bc1RgbaUnorm => (TextureFormat::Rgba8Unorm, Block::Bc1),
        TextureFormat::Bc2RgbaUnormSrgb => (TextureFormat::Rgba8UnormSrgb, Block::Bc2),
        TextureFormat::Bc2RgbaUnorm => (TextureFormat::Rgba8Unorm, Block::Bc2),
        TextureFormat::Bc3RgbaUnormSrgb => (TextureFormat::Rgba8UnormSrgb, Block::Bc3),
        TextureFormat::Bc3RgbaUnorm => (TextureFormat::Rgba8Unorm, Block::Bc3),
        _ => return Ok(false),
    };
    let size = image.texture_descriptor.size;
    if size.depth_or_array_layers != 1 {
        return Err(TextureError::InvalidData(
            "BC fallback supports single 2D images".into(),
        ));
    }
    let levels = image.texture_descriptor.mip_level_count;
    let data = image.data.take().unwrap_or_default();
    let out = decode_blocks(&data, size.width, size.height, levels, kind)
        .ok_or_else(|| TextureError::InvalidData("truncated BC levels".into()))?;
    image.data = Some(out);
    image.texture_descriptor.format = decoded;
    Ok(true)
}

/// Tightly packed BC1 (`alpha` false) or BC3 levels to tightly packed RGBA8.
pub(crate) fn decode_levels(
    data: &[u8],
    width: u32,
    height: u32,
    levels: u32,
    alpha: bool,
) -> Option<Vec<u8>> {
    decode_blocks(data, width, height, levels, if alpha { Block::Bc3 } else { Block::Bc1 })
}

/// A package texture's tightly packed levels (any [`Format`]) to tightly
/// packed RGBA8.
///
/// [`Format`]: grid_formats::texture::Format
pub(crate) fn decode_format_levels(
    data: &[u8],
    width: u32,
    height: u32,
    levels: u32,
    format: grid_formats::texture::Format,
) -> Option<Vec<u8>> {
    use grid_formats::texture::Format;
    let kind = match format {
        Format::Bc1 => Block::Bc1,
        Format::Bc2 => Block::Bc2,
        Format::Bc3 => Block::Bc3,
        Format::Bgra8 => {
            let size: usize = (0..levels).map(|l| format.level_size((width >> l).max(1), (height >> l).max(1))).sum();
            let data = data.get(..size)?;
            return Some(data.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect());
        }
    };
    decode_blocks(data, width, height, levels, kind)
}

/// The block-compressed layouts: BC1 (8 bytes), BC2 (explicit 4-bit alpha,
/// then a four-colour BC1 block) and BC3 (interpolated alpha, then the same).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    Bc1,
    Bc2,
    Bc3,
}

fn decode_blocks(data: &[u8], width: u32, height: u32, levels: u32, kind: Block) -> Option<Vec<u8>> {
    let block = if kind == Block::Bc1 { 8 } else { 16 };
    let mut out = Vec::new();
    let mut offset = 0;
    for level in 0..levels {
        let w = (width >> level).max(1) as usize;
        let h = (height >> level).max(1) as usize;
        let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
        let level_data = data.get(offset..offset + bw * bh * block)?;
        offset += bw * bh * block;
        let base = out.len();
        out.resize(base + w * h * 4, 0);
        for by in 0..bh {
            for bx in 0..bw {
                let bytes = &level_data[(by * bw + bx) * block..][..block];
                let texels = match kind {
                    Block::Bc1 => colour_block(bytes.try_into().unwrap(), false),
                    Block::Bc2 | Block::Bc3 => {
                        let mut t = colour_block(bytes[8..].try_into().unwrap(), true);
                        let alpha = bytes[..8].try_into().unwrap();
                        let alpha = if kind == Block::Bc2 { explicit_alpha(alpha) } else { alpha_block(alpha) };
                        for (texel, a) in t.iter_mut().zip(alpha) {
                            texel[3] = a;
                        }
                        t
                    }
                };
                for (i, texel) in texels.iter().enumerate() {
                    let (x, y) = (bx * 4 + i % 4, by * 4 + i / 4);
                    if x < w && y < h {
                        let at = base + (y * w + x) * 4;
                        out[at..at + 4].copy_from_slice(texel);
                    }
                }
            }
        }
    }
    Some(out)
}

fn rgb565(c: u16) -> [u32; 3] {
    let (r, g, b) = (
        u32::from(c >> 11),
        u32::from(c >> 5 & 63),
        u32::from(c & 31),
    );
    [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]
}

/// One 4x4 colour block in texel order. BC3 colour blocks always use the
/// four-colour mode; BC1 with `c0 <= c1` has a transparent black index 3.
pub(crate) fn colour_block(bytes: &[u8; 8], opaque: bool) -> [[u8; 4]; 16] {
    let c0 = u16::from_le_bytes([bytes[0], bytes[1]]);
    let c1 = u16::from_le_bytes([bytes[2], bytes[3]]);
    let (p0, p1) = (rgb565(c0), rgb565(c1));
    let mix = |f: fn(u32, u32) -> u32| -> [u8; 4] {
        let c: [u32; 3] = std::array::from_fn(|i| f(p0[i], p1[i]));
        [c[0] as u8, c[1] as u8, c[2] as u8, 255]
    };
    let solid = |p: [u32; 3]| [p[0] as u8, p[1] as u8, p[2] as u8, 255];
    let palette = if opaque || c0 > c1 {
        [
            solid(p0),
            solid(p1),
            mix(|a, b| (2 * a + b + 1) / 3),
            mix(|a, b| (a + 2 * b + 1) / 3),
        ]
    } else {
        [
            solid(p0),
            solid(p1),
            mix(|a, b| (a + b).div_ceil(2)),
            [0; 4],
        ]
    };
    let indices = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    std::array::from_fn(|i| palette[(indices >> (2 * i) & 3) as usize])
}

/// One 4x4 BC2 alpha block in texel order: 4 bits a texel, low nibble first.
fn explicit_alpha(bytes: &[u8; 8]) -> [u8; 16] {
    let bits = u64::from_le_bytes(*bytes);
    std::array::from_fn(|i| (bits >> (4 * i) & 15) as u8 * 17)
}

/// One 4x4 BC3 alpha block in texel order.
fn alpha_block(bytes: &[u8; 8]) -> [u8; 16] {
    let (a0, a1) = (u32::from(bytes[0]), u32::from(bytes[1]));
    let mut palette = [0u32; 8];
    palette[0] = a0;
    palette[1] = a1;
    if a0 > a1 {
        for i in 1..7 {
            palette[i + 1] = ((7 - i as u32) * a0 + i as u32 * a1 + 3) / 7;
        }
    } else {
        for i in 1..5 {
            palette[i + 1] = ((5 - i as u32) * a0 + i as u32 * a1 + 2) / 5;
        }
        palette[7] = 255;
    }
    let mut bits = [0u8; 8];
    bits[..6].copy_from_slice(&bytes[2..8]);
    let indices = u64::from_le_bytes(bits);
    std::array::from_fn(|i| palette[(indices >> (3 * i) & 7) as usize] as u8)
}

#[cfg(test)]
mod tests {
    #[test]
    fn pipeline_cache_dir_can_be_switched_off_or_moved() {
        assert_eq!(super::pipeline_cache_dir(Some("0")), None);
        assert_eq!(super::pipeline_cache_dir(Some("C:/x")), Some("C:/x".into()));
        // The default (`None`) reads the process-wide data dir, left
        // uninitialised here for the tests that set it.
    }

    use super::*;

    #[test]
    fn dx12_is_dropped_only_when_vulkan_would_win() {
        use wgpu::{DeviceType::*, PowerPreference::*};
        assert!(vulkan_cannot_lose(&[IntegratedGpu, DiscreteGpu], HighPerformance));
        // Vulkan only on the integrated GPU: a discrete DX12 adapter could win.
        assert!(!vulkan_cannot_lose(&[IntegratedGpu], HighPerformance));
        assert!(vulkan_cannot_lose(&[IntegratedGpu], LowPower));
        assert!(!vulkan_cannot_lose(&[DiscreteGpu], LowPower));
        assert!(vulkan_cannot_lose(&[Cpu], None));
        assert!(!vulkan_cannot_lose(&[], None));
        assert!(!vulkan_cannot_lose(&[], HighPerformance));
        assert_eq!(certain_vulkan_choice(&[IntegratedGpu, DiscreteGpu], HighPerformance), Some(DiscreteGpu));
        assert_eq!(certain_vulkan_choice(&[IntegratedGpu], HighPerformance), Option::None);
        assert_eq!(certain_vulkan_choice(&[DiscreteGpu, IntegratedGpu], LowPower), Some(IntegratedGpu));
        assert_eq!(certain_vulkan_choice(&[Cpu, DiscreteGpu], None), Some(Cpu));
        assert_eq!(certain_vulkan_choice(&[], None), Option::None);
    }

    /// A player's `WGPU_BACKEND=dx12` makes Bevy ask for DX12 alone. Dropping
    /// DX12 then left no backend and no GPU (GitHub issue 103); a backend set
    /// without Vulkan must come back unchanged, whatever the Vulkan probe finds.
    #[test]
    fn dx12_stays_when_vulkan_is_not_among_the_backends() {
        use bevy::render::settings::WgpuSettings;
        use wgpu::{Backends, InstanceFlags};
        for backends in [Backends::DX12, Backends::DX12 | Backends::GL] {
            let mut settings = WgpuSettings {
                backends: Some(backends),
                instance_flags: InstanceFlags::VALIDATION_INDIRECT_CALL,
                ..Default::default()
            };
            drop_unreachable_dx12(&mut settings);
            assert_eq!(settings.backends, Some(backends));
            assert!(
                settings
                    .instance_flags
                    .contains(InstanceFlags::VALIDATION_INDIRECT_CALL)
            );
        }
    }

    #[test]
    fn linear_normal_upload_and_rgba_fallback_preserve_mips_and_colour_space() {
        let block = [0x10, 0x84, 0, 0, 0, 0, 0, 0];
        let source = grid_formats::texture::Texture {
            id: b"linear-test",
            width: 4,
            height: 4,
            format: grid_formats::texture::Format::Bc1,
            declared_mip_levels: 1,
            base_blocks: &block,
            remaining_data: &block,
        };
        let (dds, levels) = source.validated_dds();
        assert_eq!(levels, 2);
        let mut image =
            image_linear(&dds, ImageSampler::Default, RenderAssetUsages::default()).unwrap();
        assert_eq!(image.texture_descriptor.format, TextureFormat::Bc1RgbaUnorm);
        assert!(decode_in_place(&mut image).unwrap());
        assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba8Unorm);
        assert_eq!(image.texture_descriptor.mip_level_count, 2);
        let pixels = image.data.as_ref().unwrap();
        assert_eq!(pixels.len(), 80);
        assert_eq!(&pixels[..4], &[132, 130, 132, 255]);
        assert_eq!(&pixels[64..68], &[132, 130, 132, 255]);
    }

    #[test]
    fn path_choice() {
        assert_eq!(choose(true, true, None).0, BC);
        assert_eq!(choose(false, true, None).0, ETC2);
        assert_eq!(choose(false, false, None).0, RGBA8);
        assert_eq!(choose(true, true, Some("rgba8")).0, RGBA8);
        assert_eq!(choose(true, true, Some("etc2")).0, ETC2);
        assert_eq!(choose(true, false, Some("etc2")).0, RGBA8);
        assert_eq!(choose(true, true, None).0, BC);
    }

    #[test]
    fn prebuilt_screen_images_follow_the_apps_device() {
        use grid_formats::texture::{Format, Texture};

        for (format, srgb, block, compressed, rgba) in [
            (
                Format::Bc1,
                true,
                &[0xff, 0xff, 0, 0, 0, 0, 0, 0][..],
                TextureFormat::Bc1RgbaUnormSrgb,
                TextureFormat::Rgba8UnormSrgb,
            ),
            (
                Format::Bc2,
                false,
                &[0xff; 16][..],
                TextureFormat::Bc2RgbaUnorm,
                TextureFormat::Rgba8Unorm,
            ),
        ] {
            let texture = Texture {
                id: b"loading",
                width: 4,
                height: 4,
                format,
                declared_mip_levels: 1,
                base_blocks: block,
                remaining_data: &[],
            };
            let (dds, _) = texture.validated_dds();
            let usage = RenderAssetUsages::RENDER_WORLD;
            // Made as BC whatever path another test left in PATH.
            let image =
                image_with_color_space(&dds, ImageSampler::Default, usage, srgb, false, BC).unwrap();
            let mut images = Assets::<Image>::default();
            let handle = images.add(image);

            convert_prebuilt(&mut images, choose(true, false, None).0);
            let image = images.get(&handle).unwrap();
            assert_eq!(image.texture_descriptor.format, compressed);
            assert_eq!(image.data.as_deref(), Some(block));

            // BC2 uses RGBA8 even when ETC2 is available.
            let has_etc2 = format == Format::Bc2;
            convert_prebuilt(&mut images, choose(false, has_etc2, None).0);
            let image = images.get(&handle).unwrap();
            assert_eq!(image.texture_descriptor.format, rgba);
            assert_eq!(image.asset_usage, usage);
            assert_eq!(image.data.as_deref(), Some(&[255; 64][..]));
        }
    }

    #[test]
    fn bc1_four_and_three_colour_modes() {
        // c0 = white, c1 = black, indices 0,1,2,3 in the first row.
        let block = [0xff, 0xff, 0, 0, 0b1110_0100, 0, 0, 0];
        let t = colour_block(&block, false);
        assert_eq!(t[0], [255; 4]);
        assert_eq!(t[1], [0, 0, 0, 255]);
        assert_eq!(t[2], [170, 170, 170, 255]);
        assert_eq!(t[3], [85, 85, 85, 255]);
        assert_eq!(t[4], [255; 4]);
        // c0 <= c1: midpoint and transparent black.
        let block = [0, 0, 0xff, 0xff, 0b1110_0100, 0, 0, 0];
        let t = colour_block(&block, false);
        assert_eq!(t[2], [128, 128, 128, 255]);
        assert_eq!(t[3], [0; 4]);
        // The same colour block inside BC3 stays opaque.
        assert_eq!(colour_block(&block, true)[3], [170, 170, 170, 255]);
    }

    #[test]
    fn bc1_565_expansion() {
        // Pure red, green and blue endpoints expand by bit replication.
        assert_eq!(rgb565(0xf800), [255, 0, 0]);
        assert_eq!(rgb565(0x07e0), [0, 255, 0]);
        assert_eq!(rgb565(0x001f), [0, 0, 255]);
        assert_eq!(rgb565(0x8410), [132, 130, 132]);
    }

    #[test]
    fn bc3_alpha_modes() {
        // Eight-value mode, indices 0..7 in texels 0..7.
        let mut block = [255, 0, 0, 0, 0, 0, 0, 0];
        let indices: u64 = (0..8).map(|i| (i as u64) << (3 * i)).sum();
        block[2..8].copy_from_slice(&indices.to_le_bytes()[..6]);
        let a = alpha_block(&block);
        assert_eq!(&a[..8], &[255, 0, 219, 182, 146, 109, 73, 36]);
        // Six-value mode with explicit 0 and 255.
        block[0] = 0;
        block[1] = 255;
        let a = alpha_block(&block);
        assert_eq!(&a[..8], &[0, 255, 51, 102, 153, 204, 0, 255]);
    }

    #[test]
    fn mip_chain_sizes_and_cropping() {
        // 8x4 BC1: 2 + 1 + 1 + 1 blocks for levels 8x4, 4x2, 2x1, 1x1.
        let data = vec![0xffu8; 5 * 8];
        let out = decode_levels(&data, 8, 4, 4, false).unwrap();
        assert_eq!(out.len(), (32 + 8 + 2 + 1) * 4);
        assert!(decode_levels(&data[..32], 8, 4, 4, false).is_none());
        // 4x4 BC3: alpha from the first half, colour from the second.
        let mut block = [0u8; 16];
        block[0] = 77;
        block[1] = 77;
        block[8..10].copy_from_slice(&0xf800u16.to_le_bytes());
        let out = decode_levels(&block, 4, 4, 1, true).unwrap();
        assert_eq!(&out[..4], &[255, 0, 0, 77]);
    }

    #[test]
    fn bc2_explicit_alpha() {
        // Alpha nibbles 0..15 in texel order, then white over black with
        // c0 <= c1, which BC2 still reads in four-colour mode (index 3 opaque).
        let mut block = [0u8; 16];
        for (i, b) in block[..8].iter_mut().enumerate() {
            *b = (2 * i as u8) | (2 * i as u8 + 1) << 4;
        }
        block[8..].copy_from_slice(&[0, 0, 0xff, 0xff, 0xff, 0, 0, 0]);
        let out = decode_format_levels(&block, 4, 4, 1, grid_formats::texture::Format::Bc2).unwrap();
        let alpha: Vec<u8> = out.chunks(4).map(|t| t[3]).collect();
        assert_eq!(alpha, (0..16).map(|n| n * 17).collect::<Vec<u8>>());
        assert_eq!(&out[..3], &[170, 170, 170]);
        assert!(decode_format_levels(&block[..15], 4, 4, 1, grid_formats::texture::Format::Bc2).is_none());
    }
}

#[cfg(test)]
mod mip_skip_tests {
    use super::*;

    fn rules(r: &[(u32, u32)]) -> Option<MipSkip> {
        Some(MipSkip { rules: r.to_vec() })
    }

    #[test]
    fn mip_skip_words_parse_levels_and_an_optional_minimum_size() {
        assert_eq!(MipSkip::parse("lean,cull100"), None);
        assert_eq!(MipSkip::parse("mipskip1"), rules(&[(1, 0)]));
        assert_eq!(MipSkip::parse("lean, mipskip2_1024"), rules(&[(2, 1024)]));
        assert_eq!(MipSkip::parse("mipskip0"), None);
        assert_eq!(MipSkip::parse("mipskip4"), None);
        assert_eq!(MipSkip::parse("mipskip1_x"), None);
        // Rules combine, largest minimum first, in one word or several.
        let owner = rules(&[(2, 1024), (1, 0)]);
        assert_eq!(MipSkip::parse("mipskip1+2_1024"), owner);
        assert_eq!(MipSkip::parse("mipskip2_1024,lean,mipskip1"), owner);
        assert_eq!(owner.as_ref().unwrap().label(), "2_1024+1_0");
        assert_eq!(MipSkip::parse("mipskip1,mipskip2"), rules(&[(2, 0)]), "same minimum: the later wins");
    }

    #[test]
    fn mobile_preset_defaults_to_the_owner_skip_and_the_desktop_to_none() {
        let owner = rules(&[(2, 1024), (1, 0)]);
        // Desktop: only an explicit word turns it on.
        assert_eq!(MipSkip::resolve(None, false), None);
        assert_eq!(MipSkip::resolve(Some("lean,cull100"), false), None);
        assert_eq!(MipSkip::resolve(Some("mipskip1"), false), rules(&[(1, 0)]));
        // Mobile: the default, replaced by explicit rules, off with mipskip0 or full.
        assert_eq!(MipSkip::resolve(None, true), owner);
        assert_eq!(MipSkip::resolve(Some("hud,cull100"), true), owner);
        assert_eq!(MipSkip::resolve(Some("mipskip1"), true), rules(&[(1, 0)]));
        assert_eq!(MipSkip::resolve(Some("mipskip0"), true), None);
        assert_eq!(MipSkip::resolve(Some("mipskip1, mipskip0"), true), None);
        assert_eq!(MipSkip::resolve(Some("full"), true), None);
        assert_eq!(MipSkip::resolve(Some("full,mipskip2_1024+1"), true), owner);
        assert_eq!(owner.as_ref().unwrap().rules, MOBILE_MIP_SKIP.to_vec());
    }

    /// A BC1 image with a full chain from `w` x `h`; each level's bytes hold
    /// the level number, so the test sees which levels remain.
    fn bc1(w: u32, h: u32, usage: RenderAssetUsages) -> Image {
        let levels = w.max(h).ilog2() + 1;
        let mut data = Vec::new();
        for l in 0..levels {
            let (lw, lh) = ((w >> l).max(1), (h >> l).max(1));
            data.extend(std::iter::repeat_n(l as u8, (lw.div_ceil(4) * lh.div_ceil(4) * 8) as usize));
        }
        let mut image = Image { data: Some(data), asset_usage: usage, ..default() };
        let d = &mut image.texture_descriptor;
        d.format = TextureFormat::Bc1RgbaUnormSrgb;
        d.size = bevy::render::render_resource::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
        d.mip_level_count = levels;
        image
    }

    #[test]
    fn mip_skip_drops_the_top_levels_of_large_gpu_images_only() {
        let all = RenderAssetUsages::default();
        let skip2 = MipSkip { rules: vec![(2, 1024)] };

        let mut big = bc1(1024, 512, all);
        let full = big.data.as_ref().unwrap().len();
        let dropped = skip_mips(&mut big, &skip2);
        assert_eq!(dropped, 1024 * 512 / 2 + 512 * 256 / 2);
        assert_eq!(big.data.as_ref().unwrap().len(), full - dropped);
        assert_eq!(big.data.as_ref().unwrap()[0], 2, "level 2 is the new base");
        let d = &big.texture_descriptor;
        assert_eq!((d.size.width, d.size.height, d.mip_level_count), (256, 128, 9));

        // Below the minimum size or CPU-only: kept.
        let mut small = bc1(512, 512, all);
        assert_eq!(skip_mips(&mut small, &skip2), 0);
        assert_eq!(small.texture_descriptor.size.width, 512);
        let mut cpu = bc1(1024, 1024, RenderAssetUsages::MAIN_WORLD);
        assert_eq!(skip_mips(&mut cpu, &skip2), 0);
    }

    #[test]
    fn mip_skip_combines_rules_and_keeps_the_floor() {
        let all = RenderAssetUsages::default();
        let owner = MipSkip::parse("mipskip2_1024+1").unwrap();
        let shrink = |w, h| {
            let mut image = bc1(w, h, all);
            skip_mips(&mut image, &owner);
            let d = &image.texture_descriptor;
            (d.size.width, d.size.height)
        };
        assert_eq!(shrink(2048, 1024), (512, 256), "large: two levels");
        assert_eq!(shrink(1024, 64), (1024, 64), "short side at the floor: kept");
        assert_eq!(shrink(512, 512), (256, 256), "the rest: one level");
        assert_eq!(shrink(128, 128), (64, 64), "down to the floor");
        assert_eq!(shrink(64, 64), (64, 64), "at the floor: kept");
        assert_eq!(shrink(1024, 128), (512, 64), "two levels capped by the floor");
        // A texture without mips is never shrunk.
        let mut flat = bc1(1024, 1024, all);
        flat.texture_descriptor.mip_level_count = 1;
        flat.data.as_mut().unwrap().truncate(1024 * 1024 / 2);
        assert_eq!(skip_mips(&mut flat, &owner), 0);
    }
}
