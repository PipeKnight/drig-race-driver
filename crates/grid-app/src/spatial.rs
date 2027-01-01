//! Temporal can reconstruct the linear scene before Type2. The late path scales
//! the final sRGB pass before the full-resolution UI camera.
use crate::render_scale::{DisplayImage, SceneDisplay};
use bevy::{
    anti_alias::smaa::Smaa,
    core_pipeline::{
        Core3d,
        prepass::{DepthPrepass, MotionVectorPrepass, ViewPrepassTextures},
        upscaling::upscaling,
    },
    prelude::*,
    render::{
        RenderApp,
        camera::{MipBias, TemporalJitter},
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        render_asset::RenderAssets,
        render_resource::{OwnedBindingResource, Texture, TextureFormat, TextureId, TextureUsages},
        renderer::{RenderContext, ViewQuery},
        texture::GpuImage,
        view::ExtractedView,
    },
    ui_render::{PreparedUiMaterial, prelude::MaterialNode},
};
use std::{
    ffi::c_void,
    ptr::NonNull,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[link(name = "drig_spatial", kind = "static")]
unsafe extern "C" {
    fn drig_spatial_create(source: *const c_void, target: *const c_void) -> *mut c_void;
    fn drig_spatial_encode(handle: *mut c_void, buffer: *const c_void);
    fn drig_temporal_create(source: *const c_void, target: *const c_void) -> *mut c_void;
    fn drig_temporal_encode(
        handle: *mut c_void,
        buffer: *const c_void,
        source: *const c_void,
        depth: *const c_void,
        motion: *const c_void,
        x: f32,
        y: f32,
        reset: bool,
    ) -> bool;
    fn drig_spatial_release(handle: *mut c_void);
}

struct Scaler {
    handle: NonNull<c_void>,
    temporal: bool,
}

// Exclusive ownership in a render system Local. Metal objects are not bound
// to the worker thread that created them.
unsafe impl Send for Scaler {}

impl Drop for Scaler {
    fn drop(&mut self) {
        // SAFETY: balance the retained reference returned by either create function.
        unsafe { drig_spatial_release(self.handle.as_ptr()) }
    }
}

impl Scaler {
    fn new(input: &Texture, output: &Texture, temporal: bool) -> Option<Self> {
        // SAFETY: the HAL guards cover the call. The scaler retains views of
        // both textures, and neither wgpu resource is destroyed by the bridge.
        unsafe {
            let source = input.as_hal::<wgpu::hal::api::Metal>()?;
            let target = output.as_hal::<wgpu::hal::api::Metal>()?;
            let create = if temporal {
                drig_temporal_create
            } else {
                drig_spatial_create
            };
            NonNull::new(create(
                std::ptr::from_ref(source.raw_handle()).cast(),
                std::ptr::from_ref(target.raw_handle()).cast(),
            ))
            .map(|handle| Self { handle, temporal })
        }
    }

    fn encode(
        &self,
        ctx: &mut RenderContext,
        input: &Texture,
        prepass: Option<&ViewPrepassTextures>,
        jitter: Vec2,
        reset: bool,
    ) -> bool {
        // wgpu forbids mixing raw and ordinary commands in one encoder.
        let mut encoder =
            ctx.render_device()
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("MetalFX"),
                });
        // SAFETY: borrow only the open buffer. Bevy submits it in order after
        // the scene write and before UI sampling, on the same Metal queue.
        let encoded = unsafe {
            encoder.as_hal_mut::<wgpu::hal::api::Metal, _, _>(|hal| {
                let Some(buffer) = hal.and_then(|h| h.raw_command_buffer()) else {
                    return false;
                };
                let buffer = std::ptr::from_ref(buffer).cast();
                if !self.temporal {
                    drig_spatial_encode(self.handle.as_ptr(), buffer);
                    return true;
                }
                // The prepass pool can rotate textures without changing the view.
                let Some((depth, motion)) =
                    prepass.and_then(|p| p.depth.as_ref().zip(p.motion_vectors.as_ref()))
                else {
                    return false;
                };
                let (Some(c), Some(z), Some(v)) = (
                    input.as_hal::<wgpu::hal::api::Metal>(),
                    depth.texture.texture.as_hal::<wgpu::hal::api::Metal>(),
                    motion.texture.texture.as_hal::<wgpu::hal::api::Metal>(),
                ) else {
                    return false;
                };
                drig_temporal_encode(
                    self.handle.as_ptr(),
                    buffer,
                    std::ptr::from_ref(c.raw_handle()).cast(),
                    std::ptr::from_ref(z.raw_handle()).cast(),
                    std::ptr::from_ref(v.raw_handle()).cast(),
                    jitter.x,
                    jitter.y,
                    reset,
                )
            })
        };
        if encoded {
            ctx.add_command_buffer(encoder.finish());
        }
        encoded
    }
}

#[derive(Component, Clone, ExtractComponent)]
pub(crate) struct Spatial {
    input: Handle<Image>,
    output: Handle<Image>,
    packed: Option<PackedGrade>,
    ready: Arc<AtomicBool>,
    unsupported: Arc<AtomicBool>,
    cut: bool,
    interior: bool,
    temporal: bool,
    sharpen: bool,
}

// Early Type2 already rounds RGB to display codes. Write those bytes through
// a UNORM view and let the display material sample the default sRGB view.
// The late MetalFX path still needs its writable floating-point target.
#[derive(Clone)]
struct PackedGrade {
    image: Handle<Image>,
    active: Arc<AtomicBool>,
}

impl PackedGrade {
    fn new(screen: UVec2, images: &mut Assets<Image>, previous: Option<&Self>) -> Self {
        let image = match previous {
            Some(old) => old.image.clone(),
            None => {
                let mut image = Image::new_target_texture(
                    screen.x,
                    screen.y,
                    TextureFormat::Rgba8UnormSrgb,
                    None,
                );
                image.texture_descriptor.view_formats = &[TextureFormat::Rgba8Unorm];
                images.add(image)
            }
        };
        Self {
            image,
            active: default(),
        }
    }
}

impl Spatial {
    // The prepass can finish in parallel in every packed Temporal view.
    // Re-evaluate the view on each frame to respect runtime fallback.
    pub(crate) fn overlap_prepass(&self) -> bool {
        self.temporal && self.packed.is_some() && !self.unsupported.load(Ordering::Acquire)
    }

    // One additional deferred split before transparency in the cockpit.
    // Keep the original three-boundary Spatial trial opt-in.
    fn split_at(&self, before_transparent: bool, setting: Option<&str>) -> bool {
        if self.unsupported.load(Ordering::Acquire) {
            return false;
        }
        if self.temporal {
            self.interior && self.packed.is_some() && before_transparent && setting != Some("0")
        } else {
            setting == Some("1")
        }
    }

    fn split_setting() -> Option<&'static str> {
        static SETTING: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        SETTING.get_or_init(|| crate::dev::var("GRID_METAL_SPLIT").ok()).as_deref()
    }

    pub(crate) fn split_commands(&self, before_transparent: bool) -> bool {
        self.split_at(before_transparent, Self::split_setting())
    }

    pub(crate) fn overlap_opaque(&self) -> bool {
        self.overlap_prepass() && Self::split_setting() != Some("0")
    }

    pub(crate) fn temporal_ready(&self) -> bool {
        self.temporal && self.ready.load(Ordering::Acquire) && !self.temporal_failed()
    }

    pub(crate) fn temporal_failed(&self) -> bool {
        self.temporal && self.unsupported.load(Ordering::Acquire)
    }

    pub(crate) fn new(
        input: Handle<Image>,
        screen: UVec2,
        images: &mut Assets<Image>,
        previous: Option<&Self>,
        temporal: bool,
    ) -> Self {
        // Dynamic resolution changes only the input. Reuse the full-screen
        // allocation when the display has not changed.
        let output = match previous {
            Some(old)
                if temporal == old.temporal
                    && images
                        .get(&old.output)
                        .is_some_and(|image| image.size() == screen) =>
            {
                old.output.clone()
            }
            _ => {
                let format = if temporal {
                    TextureFormat::Rgba16Float
                } else {
                    TextureFormat::Rgba8UnormSrgb
                };
                let mut target = Image::new_target_texture(screen.x, screen.y, format, None);
                if temporal {
                    target.texture_descriptor.usage |= TextureUsages::STORAGE_BINDING;
                }
                images.add(target)
            }
        };
        let packed = (temporal && packed_grade() && !late_temporal()).then(|| {
            let old = previous.filter(|old| old.output == output);
            PackedGrade::new(screen, images, old.and_then(|fx| fx.packed.as_ref()))
        });
        Self {
            input,
            output,
            packed,
            ready: default(),
            unsupported: default(),
            cut: true,
            interior: false,
            temporal,
            sharpen: temporal && crate::dev::var("GRID_METALFX_SHARPEN").as_deref() != Ok("0"),
        }
    }

    pub(crate) fn presentation(&self) -> (&Handle<Image>, bool) {
        if self.ready.load(Ordering::Acquire) {
            let image = self
                .packed
                .as_ref()
                .filter(|grade| grade.active.load(Ordering::Acquire))
                .map_or(&self.output, |grade| &grade.image);
            (image, self.sharpen)
        } else {
            (&self.input, false)
        }
    }
}

// These views already have a centre sample from the primary scene.
// Native views and unavailable scalers retain the ordinary quality path.
pub(crate) fn uses_scene_sample(world: &World, entity: Entity) -> bool {
    world
        .get::<Spatial>(entity)
        .is_some_and(|s| !s.unsupported.load(Ordering::Acquire))
}

// Shared completion stamp prevents the late scaler from overwriting the grade.
#[derive(Resource, Default)]
pub(crate) struct Early {
    done: Option<(Entity, u32)>,
}

// Read the actual UI material rather than a prediction from ready/active.
// The main world can still be extracting the previous image during a cut.
#[derive(Resource, Default)]
struct DisplayBinding(Option<AssetId<SceneDisplay>>);

fn extract_display(
    shown: bevy::render::Extract<Query<&MaterialNode<SceneDisplay>, With<DisplayImage>>>,
    mut binding: ResMut<DisplayBinding>,
) {
    binding.0 = shown.single().ok().map(|node| node.0.id());
}

fn current_grade<T: Eq>(
    reset: bool,
    ready: bool,
    expected: Option<T>,
    bound: Option<T>,
) -> bool {
    !reset && ready && expected.is_some() && expected == bound
}

struct LinearScene {
    packed_id: Option<TextureId>,
    codes: Option<bevy::render::render_resource::TextureView>,
    output: TextureId,
    input_size: wgpu::Extent3d,
    scaler: Scaler,
    resolved: bevy::render::render_resource::TextureView,
    last: GlobalTransform,
}

#[derive(Default)]
struct LinearCache(Option<LinearScene>);

type Camera<'a> = (&'a Spatial, Option<&'a TemporalJitter>, &'a ExtractedView);

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Reconstruct<'w, 's> {
    cameras: Query<'w, 's, Camera<'static>>,
    display: Option<Res<'w, DisplayBinding>>,
    materials: Option<Res<'w, RenderAssets<PreparedUiMaterial<SceneDisplay>>>>,
    outputs: Query<'w, 's, &'static mut bevy::render::camera::ExtractedCamera>,
    gpu: Res<'w, RenderAssets<GpuImage>>,
    state: ResMut<'w, Early>,
    cache: Local<'s, LinearCache>,
}

impl Reconstruct<'_, '_> {
    pub(crate) fn before_grade(
        &mut self,
        ctx: &mut RenderContext,
        entity: Entity,
        frame: u32,
        input: &Texture,
        prepass: Option<&ViewPrepassTextures>,
        pack: bool,
    ) -> Option<(
        bevy::render::render_resource::TextureView,
        bevy::render::render_resource::TextureView,
        UVec2,
    )> {
        let Ok((fx, jitter, view)) = self.cameras.get(entity) else {
            self.cache.0 = None;
            return None;
        };
        if !fx.temporal || late_temporal() {
            self.cache.0 = None;
            return None;
        }
        let output = self.gpu.get(&fx.output)?;
        let packed = match &fx.packed {
            Some(grade) => Some(self.gpu.get(&grade.image)?),
            None => None,
        };
        let size = output.texture.size();
        let packed_id = packed.map(|gpu| gpu.texture.id());
        let create = self.cache.0.as_ref().is_none_or(|s| {
            s.output != output.texture.id()
                || s.input_size != input.size()
                || s.packed_id != packed_id
        });
        if create {
            let resolved = ctx
                .render_device()
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("MetalFX linear scene"),
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: TextureFormat::Rgba16Float,
                    usage: TextureUsages::STORAGE_BINDING
                        | TextureUsages::TEXTURE_BINDING
                        | TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                });
            // Mark the surface initialized before the raw command encoder writes it.
            let surface = resolved.create_view(&default());
            ctx.command_encoder()
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("MetalFX linear initialization"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &surface,
                        depth_slice: None,
                        resolve_target: None,
                        ops: default(),
                    })],
                    ..default()
                });
            self.cache.0 = Some(LinearScene {
                packed_id,
                output: output.texture.id(),
                input_size: input.size(),
                scaler: Scaler::new(input, &resolved, true)?,
                resolved: surface,
                codes: packed.map(|image| {
                    image.texture.create_view(&wgpu::TextureViewDescriptor {
                        format: Some(TextureFormat::Rgba8Unorm),
                        ..default()
                    })
                }),
                last: view.world_from_view,
            });
        }
        let scene = self.cache.0.as_mut()?;
        let reset = create
            || fx.cut
            || self.state.done != Some((entity, frame.wrapping_sub(1)))
            || camera_cut(scene.last, view.world_from_view);
        if !scene
            .scaler
            .encode(ctx, input, prepass, metal_offset(jitter), reset)
        {
            return None;
        }
        if create {
            println!(
                "metalfx temporal=active input={}x{} output={}x{} order=before_type2",
                input.width(),
                input.height(),
                size.width,
                size.height
            );
        }
        // A successful early resolve writes its own display-sized target.
        // Skip the ordinary output only when this frame's prepared UI binds
        // that very image. Extraction restores output_mode on every frame.
        static SKIP: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *SKIP.get_or_init(|| {
            cfg!(target_arch = "aarch64")
                && crate::dev::var("GRID_METAL_SKIP_FALLBACK").as_deref() != Ok("0")
        }) && pack
            && scene.codes.is_some()
            && fx.packed.as_ref().is_some_and(|p| p.active.load(Ordering::Acquire))
            && let Some(display) = self.display.as_ref().and_then(|b| b.0)
            && let Some(material) = self.materials.as_ref().and_then(|m| m.get(display))
            && current_grade(
                reset,
                fx.temporal_ready(),
                packed.map(|gpu| gpu.texture_view.id()),
                material.bindings.0.iter().find_map(|(slot, binding)| match binding {
                    OwnedBindingResource::TextureView(_, v) if *slot == 0 => Some(v.id()),
                    _ => None,
                }),
            )
            && let Ok(mut camera) = self.outputs.get_mut(entity)
            && matches!(&camera.target,
                Some(bevy::camera::NormalizedRenderTarget::Image(i)) if i.handle == fx.input)
        {
            static FIRST: std::sync::Once = std::sync::Once::new();
            FIRST.call_once(|| println!("metalfx omitted_fallback_copy=true"));
            camera.output_mode = bevy::camera::CameraOutputMode::Skip;
        }
        self.state.done = Some((entity, frame));
        scene.last = view.world_from_view;
        let codes = scene.codes.as_ref().filter(|_| pack);
        if let Some(grade) = &fx.packed {
            let was_active = grade.active.swap(codes.is_some(), Ordering::AcqRel);
            if codes.is_some() && !was_active {
                println!("metalfx temporal_grade packed=true");
            }
        }
        Some((
            scene.resolved.clone(),
            codes.unwrap_or(&output.texture_view).clone(),
            UVec2::new(size.width, size.height),
        ))
    }
}

struct Cached {
    textures: (TextureId, TextureId),
    scaler: Option<Scaler>,
    last: Option<GlobalTransform>,
    sampled: bool,
    failures: u8,
}

fn encode(
    view: ViewQuery<(
        &Spatial,
        Option<&ViewPrepassTextures>,
        Option<&TemporalJitter>,
        &ExtractedView,
    )>,
    images: Res<RenderAssets<GpuImage>>,
    mut ctx: RenderContext,
    mut cache: Local<Option<Cached>>,
    early: Res<Early>,
    frame: Res<bevy::diagnostic::FrameCount>,
) {
    let entity = view.entity();
    let (spatial, prepass, jitter, view) = view.into_inner();
    if spatial.temporal && early.done == Some((entity, frame.0)) {
        *cache = None;
        spatial.ready.store(true, Ordering::Release);
        return;
    }
    if let Some(grade) = &spatial.packed {
        grade.active.store(false, Ordering::Release);
    }
    let (Some(input), Some(output)) = (images.get(&spatial.input), images.get(&spatial.output))
    else {
        return;
    };
    let (input, output) = (&input.texture, &output.texture);
    let textures = (input.id(), output.id());
    let changed = cache.as_ref().is_none_or(|old| old.textures != textures);
    if changed {
        *cache = Some(Cached {
            textures,
            scaler: Scaler::new(input, output, spatial.temporal),
            last: None,
            sampled: false,
            failures: 0,
        });
    }
    let cache = cache.as_mut().unwrap();
    let reset = spatial.cut
        || cache
            .last
            .is_none_or(|last| camera_cut(last, view.world_from_view));
    let encoded = cache
        .scaler
        .as_ref()
        .is_some_and(|s| s.encode(&mut ctx, input, prepass, metal_offset(jitter), reset));
    // A rotating prepass can be absent while the view initializes. Only a
    // missing scaler is definitive on the first frame.
    cache.failures = if encoded {
        0
    } else {
        cache.failures.saturating_add(1)
    };
    if cache.scaler.is_none() || (spatial.temporal && cache.failures >= 3) {
        spatial.unsupported.store(true, Ordering::Release);
    }
    if spatial.temporal && encoded && !reset && jitter.is_some() && !cache.sampled {
        println!(
            "metalfx_history jitter=true depth=true motion=true input={}x{}",
            input.width(),
            input.height()
        );
        cache.sampled = true;
    }
    cache.last = encoded.then_some(view.world_from_view);
    let was_ready = spatial.ready.swap(encoded, Ordering::AcqRel);
    if changed || encoded != was_ready {
        println!(
            "metalfx {}={} input={}x{} output={}x{}",
            if spatial.temporal {
                "temporal"
            } else {
                "spatial"
            },
            if encoded { "active" } else { "fallback" },
            input.width(),
            input.height(),
            output.width(),
            output.height()
        );
    }
}

type ViewerAa = (Has<Smaa>, Has<Spatial>);

// Scaled SMAA keeps the independent crowd and lens samples. On Apple
// silicon the extra passes can drain the Immediate drawable pool in bursts.
fn immediate_overlap(
    windows: bevy::render::Extract<Query<(Entity, &Window), With<bevy::window::PrimaryWindow>>>,
    viewers: bevy::render::Extract<Query<ViewerAa, With<crate::ViewerCamera>>>,
    driving: bevy::render::Extract<Option<Res<crate::Driving>>>,
    scale: bevy::render::Extract<Option<Res<crate::render_scale::RenderScale>>>,
    surfaces: Option<Res<bevy::render::view::window::WindowSurfaces>>,
) {
    let (Ok((entity, window)), Some(surfaces)) = (windows.single(), surfaces) else {
        return;
    };
    let active = window.focused
        && window.present_mode == bevy::window::PresentMode::AutoNoVsync
        && driving.is_some()
        && matches!(viewers.single(), Ok((true, false)))
        && scale.as_ref().is_some_and(|s| s.render.y > 0 && s.render.y < s.screen.y);
    surfaces.set_immediate_overlap(entity, active);
}

// Match the existing automatic half-refresh pace. Never impose a new cap.
fn paired_presentation(
    windows: bevy::render::Extract<Query<(Entity, &Window), With<bevy::window::PrimaryWindow>>>,
    cameras: bevy::render::Extract<Query<&Spatial>>,
    pace: bevy::render::Extract<Option<Res<crate::refresh_pace::RefreshPace>>>,
    surfaces: Option<Res<bevy::render::view::window::WindowSurfaces>>,
) {
    let (Ok((entity, window)), Some(surfaces)) = (windows.single(), surfaces) else {
        return;
    };
    let active = window.focused
        && matches!(window.present_mode, bevy::window::PresentMode::AutoVsync | bevy::window::PresentMode::Fifo)
        && cameras.single().is_ok_and(Spatial::temporal_ready)
        && pace.as_ref().is_some_and(|p| p.paired_clock());
    surfaces.set_paired_presentation(entity, active);
}

pub(crate) fn install(app: &mut App) {
    app.add_plugins((
        ExtractComponentPlugin::<Spatial>::default(),
        ExtractComponentPlugin::<OriginalView>::default(),
    ));
    app.insert_resource(configured());
    app.add_systems(PostUpdate, select_aerial.after(prepare_camera));
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        if cfg!(target_arch = "aarch64")
            && crate::dev::var("GRID_METAL_IMMEDIATE_OVERLAP").as_deref() != Ok("0")
        {
            render.add_systems(bevy::render::ExtractSchedule, immediate_overlap);
        }
        if crate::dev::var("GRID_METAL_PAIRED_PRESENT").as_deref() != Ok("0") {
            render.add_systems(bevy::render::ExtractSchedule, paired_presentation);
        }
        render
            .init_resource::<DisplayBinding>()
            .add_systems(bevy::render::ExtractSchedule, extract_display)
            .init_resource::<Early>()
            .add_systems(Core3d, encode.after(upscaling));
    }
}

pub(crate) fn packed_grade() -> bool {
    static PACKED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PACKED.get_or_init(|| crate::dev::var("GRID_PACKED_GRADE").as_deref() != Ok("0"))
}

// Keep the previous ordering available for developer comparisons. A view
// without the Type2 motion path always uses the late encoder.
fn late_temporal() -> bool {
    static LATE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *LATE.get_or_init(|| crate::dev::var("GRID_TEMPORAL_ORDER").as_deref() == Ok("late"))
}

// Bevy samples at pixel centre + offset (right-handed perspective,
// w = -z). MetalFX expects the displacement back to the pixel centre.
fn metal_offset(jitter: Option<&TemporalJitter>) -> Vec2 {
    jitter.map_or(Vec2::ZERO, |j| -j.offset)
}

fn camera_cut(a: GlobalTransform, b: GlobalTransform) -> bool {
    a.translation().distance_squared(b.translation()) > 36. || a.forward().dot(*b.forward()) < 0.85
}

// A 32-sample Halton sequence covers a 2x enlargement on each axis.
fn offset(frame: u32) -> Vec2 {
    fn radical(mut n: u32, base: u32) -> f32 {
        let mut f = 1.;
        let mut value = 0.;
        while n > 0 {
            f /= base as f32;
            value += f * (n % base) as f32;
            n /= base;
        }
        value - 0.5
    }
    let i = frame % 32 + 1;
    Vec2::new(radical(i, 2), radical(i, 3))
}

#[derive(Component, Clone, ExtractComponent)]
pub(crate) struct OriginalView {
    smaa: Option<Smaa>,
    mip_bias: Option<MipBias>,
    msaa: Msaa,
    depth: bool,
    motion: bool,
}

impl OriginalView {
    fn restore_detail(&self, camera: &mut EntityCommands) {
        if let Some(smaa) = self.smaa {
            camera.insert(smaa);
        }
        if let Some(bias) = &self.mip_bias {
            camera.insert(bias.clone());
        } else {
            camera.remove::<MipBias>();
        }
    }
}

use crate::render_scale::SpatialCoverage;
use crate::track_grade::thin;

/// Keep both experiments opt-in until their quality and frame costs are acceptable.
#[derive(Resource, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Coverage {
    Single,
    Thin,
    Full,
}

fn configured() -> Coverage {
    static MODE: std::sync::OnceLock<Coverage> = std::sync::OnceLock::new();
    *MODE.get_or_init(
        || match crate::dev::var("GRID_SPATIAL_COVERAGE").as_deref() {
            Ok("thin") => Coverage::Thin,
            Ok("4") => Coverage::Full,
            _ => Coverage::Single,
        },
    )
}

pub(crate) fn selective() -> bool {
    configured() == Coverage::Thin
}

// A 3.18 mm roof wire spans roughly 0.74 scene pixels in the 945p
// chase view (docs/ANTENNA_TEMPORAL.md). Preserve its centre line and
// give this isolated, rigid draw just over one pixel of lateral coverage.
// All passes use the same mesh, including depth and motion vectors.
#[derive(Component)]
pub(crate) struct AerialCoverage {
    original: Handle<Mesh>,
    covered: Handle<Mesh>,
}

fn widen_wire(points: &mut [[f32; 3]]) -> bool {
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for &p in points.iter() {
        let v = Vec3::from_array(p);
        if !v.is_finite() {
            return false;
        }
        lo = lo.min(v);
        hi = hi.max(v);
    }
    let size = hi - lo;
    if !(0.001..0.0055).contains(&size.x) || size.y.max(size.z) < 0.1 {
        return false;
    }
    let mid = (lo.x + hi.x) * 0.5;
    let scale = (0.0055 / size.x).min(2.);
    for p in points {
        p[0] = mid + (p[0] - mid) * scale;
    }
    true
}

impl AerialCoverage {
    pub(crate) fn new(original: &Handle<Mesh>, meshes: &mut Assets<Mesh>) -> Option<Self> {
        let mut mesh = meshes.get(original)?.clone();
        let bevy::mesh::VertexAttributeValues::Float32x3(points) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)?
        else {
            return None;
        };
        widen_wire(points).then(|| Self {
            original: original.clone(),
            covered: meshes.add(mesh),
        })
    }
}

// OriginalView is held only while Temporal owns the scaled camera. The
// coverage mesh must be restored on native rendering or scaler fallback.
type CoveredCamera = (
    With<crate::ViewerCamera>,
    Or<(With<SpatialCoverage>, With<OriginalView>)>,
);

fn select_aerial(
    active: Query<(), CoveredCamera>,
    mut wires: Query<(&AerialCoverage, &mut Mesh3d)>,
) {
    for (wire, mut mesh) in &mut wires {
        let handle = if active.is_empty() {
            &wire.original
        } else {
            &wire.covered
        };
        if mesh.0 != *handle && (mesh.0 == wire.original || mesh.0 == wire.covered) {
            mesh.0 = handle.clone();
        }
    }
}

type RaceCameras<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Option<&'static mut Spatial>,
        Option<&'static OriginalView>,
        Has<thin::Frame>,
        Has<SpatialCoverage>,
        &'static Msaa,
        Has<DepthPrepass>,
        Has<MotionVectorPrepass>,
        Has<TemporalJitter>,
        Option<&'static Smaa>,
        Option<&'static MipBias>,
    ),
    With<crate::ViewerCamera>,
>;

// Keep the float-only Temporal comparison on its original indirect path.
// The packed path and Spatial both use direct draws by default.
fn direct_draws(temporal: bool, packed: bool, setting: Option<&str>) -> bool {
    match setting {
        Some("0") => false,
        Some("1") => true,
        _ => !temporal || packed,
    }
}

// wgpu 29 on Metal loops over every draw in a multi-draw indirect
// command. For scaled MetalFX races keep Bevy's GPU instance preparation, but
// submit the batches directly. Choose once per viewer, before extraction.
// Shadow views live with this camera, even across render target changes.
pub(crate) fn select_draw_path(
    mut commands: Commands,
    adapter: Option<Res<bevy::render::renderer::RenderAdapterInfo>>,
    viewers: Query<(Entity, &Spatial), Added<crate::ViewerCamera>>,
) {
    for (entity, fx) in &viewers {
        if adapter
            .as_ref()
            .is_none_or(|info| info.backend != wgpu::Backend::Metal)
        {
            continue;
        }
        let setting = crate::dev::var("GRID_METAL_DIRECT_DRAWS").ok();
        let direct = direct_draws(fx.temporal, fx.packed.is_some(), setting.as_deref());
        if direct {
            commands
                .entity(entity)
                .insert(bevy::render::view::NoIndirectDrawing);
        }
        let mode = if fx.temporal { "temporal" } else { "spatial" };
        println!("metalfx {mode}_direct_draws={direct}");
    }
}

// Only change the race camera. Keep existing prepasses and restore MSAA
// when the player switches back to native resolution.
pub(crate) fn prepare_camera(
    mut commands: Commands,
    driving: Option<Res<crate::Driving>>,
    views: Option<Res<crate::camera::Cameras>>,
    mut last: Local<(String, u64)>,
    mut cameras: RaceCameras,
    mode: Res<Coverage>,
    mut frame: Local<u32>,
) {
    for (entity, fx, original, masked, owned, msaa, depth, motion, jitter, smaa, mip_bias) in
        &mut cameras
    {
        let mut camera = commands.entity(entity);
        let spatial = fx
            .as_ref()
            .is_some_and(|s| !s.temporal && !s.unsupported.load(Ordering::Acquire));
        let base = if owned { Msaa::Off } else { *msaa };
        let eligible = spatial && smaa.is_some() && !jitter && base == Msaa::Off;
        if masked && (!eligible || *mode != Coverage::Thin) {
            camera.remove::<thin::Frame>();
        }
        if let Some(mut fx) = fx.filter(|f| f.temporal && !f.unsupported.load(Ordering::Acquire)) {
            if owned {
                camera.remove::<SpatialCoverage>().insert(base);
            }
            let view = views.as_ref().map_or("", |c| c.ident());
            let tick = driving.as_ref().map_or(0, |d| d.runtime.ticks);
            // Use the displayed rig, including a reverse view or an unfinished blend.
            fx.interior = views.as_ref().is_some_and(|c| c.own_car() == crate::camera::OwnCar::Interior);
            fx.cut = view != last.0 || tick < last.1;
            if view != last.0 {
                last.0 = view.to_owned();
            }
            last.1 = tick;
            if original.is_none() {
                if jitter {
                    continue;
                }
                camera.insert((
                    OriginalView {
                        smaa: smaa.copied(),
                        mip_bias: mip_bias.cloned(),
                        msaa: base,
                        depth,
                        motion,
                    },
                    Msaa::Off,
                    DepthPrepass,
                    MotionVectorPrepass,
                ));
                // Resolve unfiltered edges. Remove SMAA before its first render-world
                // extraction so no stale intermediate passes survive a resize.
                camera.remove::<Smaa>().insert(MipBias::default());
                println!("metalfx_detail smaa=off mip_bias=-1 sharpen={}", fx.sharpen);
            }
            if fx.ready.load(Ordering::Acquire) {
                camera.insert(TemporalJitter {
                    offset: offset(*frame),
                });
                *frame = frame.wrapping_add(1);
            } else if jitter {
                camera.remove::<TemporalJitter>();
            }
        } else if let Some(old) = original {
            old.restore_detail(&mut camera);
            camera
                .insert(old.msaa)
                .remove::<(OriginalView, TemporalJitter)>();
            if !old.depth {
                camera.remove::<DepthPrepass>();
            }
            if !old.motion {
                camera.remove::<MotionVectorPrepass>();
            }
        } else if eligible && *mode == Coverage::Thin {
            if !masked {
                camera.insert(thin::Frame::default());
            }
        } else if eligible && *mode == Coverage::Full {
            if !owned {
                camera.insert((SpatialCoverage, Msaa::Sample4));
                println!("metalfx spatial_geometry_samples=4 smaa=on");
            }
        } else if owned {
            camera.remove::<SpatialCoverage>().insert(base);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_copy_survives_cuts_unready_and_stale_bindings() {
        for reset in [false, true] {
            for ready in [false, true] {
                for expected in [None, Some(1), Some(2)] {
                    for bound in [None, Some(1), Some(2)] {
                        let safe = matches!(
                            (reset, ready, expected, bound),
                            (false, true, Some(1), Some(1)) | (false, true, Some(2), Some(2))
                        );
                        assert_eq!(super::current_grade(reset, ready, expected, bound), safe);
                    }
                }
            }
        }
    }

    #[test]
    fn prepass_overlap_follows_temporal_fallback_in_both_camera_modes() {
        let mut images = Assets::<Image>::default();
        let size = UVec2::splat(32);
        let mut fx = Spatial::new(default(), size, &mut images, None, true);
        for interior in [false, true] {
            fx.interior = interior;
            fx.temporal = true;
            fx.packed = None;
            assert!(!fx.overlap_prepass());
            fx.packed = Some(PackedGrade::new(size, &mut images, None));
            assert!(fx.overlap_prepass());
            fx.unsupported.store(true, Ordering::Release);
            assert!(!fx.overlap_prepass());
            fx.unsupported.store(false, Ordering::Release);
            fx.temporal = false;
            assert!(!fx.overlap_prepass());
        }
    }

    #[test]
    fn only_a_supported_packed_temporal_interior_defers_a_split_by_default() {
        let mut images = Assets::<Image>::default();
        let size = UVec2::splat(32);
        let mut fx = Spatial::new(default(), size, &mut images, None, true);
        fx.packed = Some(PackedGrade::new(size, &mut images, None));
        assert!(!fx.split_at(true, None));
        fx.interior = true;
        assert!(fx.split_at(true, None));
        assert!(!fx.split_at(false, None));
        assert!(!fx.split_at(true, Some("0")));
        fx.unsupported.store(true, Ordering::Release);
        assert!(!fx.split_at(true, Some("1")));
        fx.unsupported.store(false, Ordering::Release);
        fx.packed = None;
        assert!(!fx.split_at(true, None));
        fx.temporal = false;
        for boundary in [false, true] {
            assert!(!fx.split_at(boundary, None));
            assert!(fx.split_at(boundary, Some("1")));
        }
    }

    #[test]
    fn direct_draws_default_to_spatial_and_packed_temporal() {
        for (temporal, packed, expected) in [
            (true, false, false),
            (true, true, true),
            (false, false, true),
        ] {
            assert_eq!(direct_draws(temporal, packed, None), expected);
            assert!(direct_draws(temporal, packed, Some("1")));
            assert!(!direct_draws(temporal, packed, Some("0")));
        }
    }

    #[test]
    fn failed_temporal_replaces_float_output_and_restores_smaa() {
        let mut app = App::new();
        app.insert_resource(Coverage::Single)
            .add_systems(PostUpdate, prepare_camera);
        let mut images = Assets::<Image>::default();
        let size = UVec2::new(32, 32);
        let fx = Spatial::new(default(), size, &mut images, None, true);
        let id = app
            .world_mut()
            .spawn((crate::ViewerCamera, fx.clone(), Smaa::default(), Msaa::Off))
            .id();
        app.update();
        assert!(app.world().get::<Smaa>(id).is_none());
        assert!(!fx.temporal_failed());
        fx.unsupported.store(true, Ordering::Release);
        assert!(fx.temporal_failed());
        let next = Spatial::new(fx.input.clone(), size, &mut images, Some(&fx), false);
        assert_ne!(fx.output, next.output);
        assert_eq!(
            images.get(&next.output).unwrap().texture_descriptor.format,
            TextureFormat::Rgba8UnormSrgb
        );
        app.world_mut().entity_mut(id).insert(next.clone());
        app.update();
        assert!(app.world().get::<Smaa>(id).is_some());
        assert!(app.world().get::<TemporalJitter>(id).is_none());
        next.unsupported.store(true, Ordering::Release);
        assert!(!next.temporal_failed());
        assert_eq!(next.presentation(), (&next.input, false));
    }

    #[test]
    fn packed_grade_only_presents_completed_codes_and_reuses_storage() {
        let mut images = Assets::<Image>::default();
        let size = UVec2::new(32, 32);
        let mut fx = Spatial::new(default(), size, &mut images, None, true);
        let grade = PackedGrade::new(size, &mut images, None);
        fx.packed = Some(grade.clone());
        let desc = &images.get(&grade.image).unwrap().texture_descriptor;
        assert_eq!(desc.format, TextureFormat::Rgba8UnormSrgb);
        assert_eq!(desc.view_formats, &[TextureFormat::Rgba8Unorm]);
        assert_eq!(fx.presentation(), (&fx.input, false));
        fx.ready.store(true, Ordering::Release);
        assert_eq!(fx.presentation().0, &fx.output);
        grade.active.store(true, Ordering::Release);
        assert_eq!(fx.presentation().0, &grade.image);
        let next = PackedGrade::new(size, &mut images, Some(&grade));
        assert_eq!(next.image, grade.image);
        assert!(!next.active.load(Ordering::Acquire));
        grade.active.store(false, Ordering::Release);
        assert_eq!(fx.presentation().0, &fx.output);
        let spatial = Spatial::new(default(), size, &mut images, Some(&fx), false);
        assert!(spatial.packed.is_none());
    }

    #[test]
    fn temporal_offsets_follow_bevy_perspective_in_pixels() {
        let size = Vec2::new(1512., 945.);
        let projection = Mat4::perspective_infinite_reverse_rh(1.0, 1.6, 0.1);
        let point = Vec3::new(0.7, -0.5, -4.);
        let centre = projection.project_point3(point);
        assert_eq!(metal_offset(None), Vec2::ZERO);
        for frame in 0..32 {
            let jitter = TemporalJitter {
                offset: offset(frame),
            };
            let mut shifted = projection;
            jitter.jitter_projection(&mut shifted, size);
            let delta =
                (shifted.project_point3(point) - centre).truncate() * size * Vec2::new(0.5, -0.5);
            assert!(delta.abs_diff_eq(metal_offset(Some(&jitter)), 0.0001));
        }
    }

    #[test]
    fn aerial_preserves_centre_and_leaves_thick_or_short_parts_alone() {
        let mut wire = [[0.0084, 0., 0.], [0.0116, 0.24, 0.02]];
        assert!(widen_wire(&mut wire));
        assert!((wire[1][0] - wire[0][0] - 0.0055).abs() < 1e-6);
        assert!((wire[1][0] + wire[0][0] - 0.02).abs() < 1e-6);
        assert_eq!(&wire[1][1..], &[0.24, 0.02]);
        for x in [[0., 0.2, 0.], [0.003, 0.01, 0.], [0.01, 0.24, 0.]] {
            let mut other = [[0.; 3], x];
            assert!(!widen_wire(&mut other));
            assert_eq!(other[1], x);
        }
    }
    #[test]
    fn selective_coverage_leaves_scene_single_sample_and_detaches_on_fallback() {
        let mut app = App::new();
        app.insert_resource(Coverage::Thin)
            .add_systems(PostUpdate, prepare_camera);
        let fx = Spatial {
            input: default(),
            output: default(),
            packed: None,
            ready: default(),
            unsupported: default(),
            cut: true,
            interior: false,
            temporal: false,
            sharpen: false,
        };
        let id = app
            .world_mut()
            .spawn((crate::ViewerCamera, fx.clone(), Smaa::default(), Msaa::Off))
            .id();
        app.update();
        assert!(app.world().get::<thin::Frame>(id).is_some());
        assert_eq!(app.world().get::<Msaa>(id), Some(&Msaa::Off));
        assert!(app.world().get::<SpatialCoverage>(id).is_none());
        fx.unsupported.store(true, Ordering::Release);
        app.update();
        assert!(app.world().get::<thin::Frame>(id).is_none());
        fx.unsupported.store(false, Ordering::Release);
        app.update();
        app.world_mut().entity_mut(id).remove::<Smaa>();
        app.update();
        assert!(app.world().get::<thin::Frame>(id).is_none());
    }
    #[test]
    fn spatial_coverage_follows_smaa_and_restores_the_original_sample_count() {
        let mut app = App::new();
        app.insert_resource(Coverage::Full);
        app.add_systems(PostUpdate, prepare_camera);
        let fx = Spatial {
            input: default(),
            output: default(),
            packed: None,
            ready: default(),
            unsupported: default(),
            cut: true,
            interior: false,
            temporal: false,
            sharpen: false,
        };
        let id = app
            .world_mut()
            .spawn((crate::ViewerCamera, fx.clone(), Msaa::Off))
            .id();
        let other = app
            .world_mut()
            .spawn((fx.clone(), Msaa::Off, Smaa::default()))
            .id();
        app.update();
        assert_eq!(app.world().get::<Msaa>(id), Some(&Msaa::Off));
        app.world_mut().entity_mut(id).insert(Smaa::default());
        app.update();
        assert_eq!(app.world().get::<Msaa>(id), Some(&Msaa::Sample4));
        assert_eq!(app.world().get::<Msaa>(other), Some(&Msaa::Off));
        assert!(app.world().get::<Smaa>(id).is_some());
        assert!(app.world().get::<TemporalJitter>(id).is_none());
        fx.unsupported.store(true, Ordering::Release);
        app.update();
        assert_eq!(app.world().get::<Msaa>(id), Some(&Msaa::Off));
        fx.unsupported.store(false, Ordering::Release);
        app.update();
        app.world_mut().get_mut::<Spatial>(id).unwrap().temporal = true;
        app.update();
        assert_eq!(app.world().get::<Msaa>(id), Some(&Msaa::Off));
        assert!(app.world().get::<SpatialCoverage>(id).is_none());
        assert!(app.world().get::<Smaa>(id).is_none());
        app.world_mut().entity_mut(id).remove::<Spatial>();
        app.update();
        assert_eq!(app.world().get::<Msaa>(id), Some(&Msaa::Off));
        assert!(app.world().get::<Smaa>(id).is_some());
    }
    #[test]
    fn native_restores_the_original_camera_and_only_its_prepasses() {
        let mut app = App::new();
        app.insert_resource(Coverage::Full);
        app.add_systems(PostUpdate, prepare_camera);
        let fx = Spatial {
            input: default(),
            output: default(),
            packed: None,
            ready: default(),
            unsupported: default(),
            cut: true,
            interior: false,
            temporal: true,
            sharpen: true,
        };
        let ready = fx.ready.clone();
        let id = app
            .world_mut()
            .spawn((
                crate::ViewerCamera,
                fx,
                Msaa::Sample4,
                DepthPrepass,
                Smaa::default(),
                MipBias(-0.25),
            ))
            .id();
        app.update();
        let camera = app.world().entity(id);
        assert_eq!(camera.get::<Msaa>(), Some(&Msaa::Off));
        assert!(camera.contains::<MotionVectorPrepass>());
        assert!(!camera.contains::<TemporalJitter>());
        assert!(!camera.contains::<Smaa>());
        ready.store(true, Ordering::Release);
        app.update();
        assert!(app.world().entity(id).contains::<TemporalJitter>());
        assert!(!app.world().entity(id).contains::<Smaa>());
        assert_eq!(app.world().entity(id).get::<MipBias>().unwrap().0, -1.);
        assert!(
            app.world()
                .entity(id)
                .get::<Spatial>()
                .unwrap()
                .presentation()
                .1
        );
        app.world_mut().entity_mut(id).remove::<Spatial>();
        app.update();
        let camera = app.world().entity(id);
        assert_eq!(camera.get::<Msaa>(), Some(&Msaa::Sample4));
        assert!(camera.contains::<Smaa>());
        assert_eq!(camera.get::<MipBias>().unwrap().0, -0.25);
        assert!(camera.contains::<DepthPrepass>());
        assert!(!camera.contains::<MotionVectorPrepass>());
        assert!(!camera.contains::<TemporalJitter>());
    }
    #[test]
    fn only_scaled_supported_views_reuse_the_scene_sample() {
        let mut world = World::new();
        let id = world.spawn_empty().id();
        assert!(!uses_scene_sample(&world, id));
        let fx = Spatial {
            input: default(),
            output: default(),
            packed: None,
            ready: default(),
            unsupported: default(),
            cut: true,
            interior: false,
            temporal: false,
            sharpen: false,
        };
        let unsupported = fx.unsupported.clone();
        world.entity_mut(id).insert(fx);
        assert!(uses_scene_sample(&world, id));
        unsupported.store(true, Ordering::Release);
        assert!(!uses_scene_sample(&world, id));
    }

    #[test]
    fn bounded_subpixel_sequence() {
        for n in 0..32 {
            assert!(offset(n).abs().max_element() < 0.5);
            assert_eq!(offset(n), offset(n + 32));
            assert_ne!(offset(n), offset(n + 1));
        }
    }
    #[test]
    fn reset_on_cut() {
        let origin = GlobalTransform::IDENTITY;
        assert!(!camera_cut(origin, GlobalTransform::from_xyz(0., 0., -2.)));
        assert!(camera_cut(origin, GlobalTransform::from_xyz(0., 0., -12.)));
        assert!(camera_cut(
            origin,
            GlobalTransform::from_rotation(Quat::from_rotation_y(3.))
        ));
    }
}
