//! MetalFX runs between the viewer's final sRGB pass and the
//! full-resolution UI camera. Keep the ordinary display until a frame is ready.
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
        render_resource::{Texture, TextureFormat, TextureId, TextureUsages},
        renderer::{RenderContext, ViewQuery},
        texture::GpuImage,
        view::ExtractedView,
    },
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
                let (Some(z), Some(v)) = (
                    depth.texture.texture.as_hal::<wgpu::hal::api::Metal>(),
                    motion.texture.texture.as_hal::<wgpu::hal::api::Metal>(),
                ) else {
                    return false;
                };
                drig_temporal_encode(
                    self.handle.as_ptr(),
                    buffer,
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
    ready: Arc<AtomicBool>,
    unsupported: Arc<AtomicBool>,
    cut: bool,
    temporal: bool,
    sharpen: bool,
}

impl Spatial {
    /// Developer experiment for Spatial. Finishing commands earlier also
    /// increased drawable waits, so leave normal frame scheduling alone.
    pub(crate) fn split_commands(&self) -> bool {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        !self.temporal
            && !self.unsupported.load(Ordering::Acquire)
            && *ENABLED.get_or_init(|| crate::dev::var("GRID_METAL_SPLIT").as_deref() == Ok("1"))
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
        Self {
            input,
            output,
            ready: default(),
            unsupported: default(),
            cut: true,
            temporal,
            sharpen: temporal && crate::dev::var("GRID_METALFX_SHARPEN").as_deref() != Ok("0"),
        }
    }

    pub(crate) fn presentation(&self) -> (&Handle<Image>, bool) {
        if self.ready.load(Ordering::Acquire) {
            (&self.output, self.sharpen)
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

struct Cached {
    textures: (TextureId, TextureId),
    scaler: Option<Scaler>,
    last: Option<GlobalTransform>,
    sampled: bool,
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
) {
    let (spatial, prepass, jitter, view) = view.into_inner();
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
        });
    }
    let cache = cache.as_mut().unwrap();
    if cache.scaler.is_none() {
        spatial.unsupported.store(true, Ordering::Release);
    }
    let reset = spatial.cut
        || cache
            .last
            .is_none_or(|last| camera_cut(last, view.world_from_view));
    let encoded = cache.scaler.as_ref().is_some_and(|s| {
        s.encode(
            &mut ctx,
            prepass,
            jitter.map_or(Vec2::ZERO, |j| j.offset),
            reset,
        )
    });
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

pub(crate) fn install(app: &mut App) {
    app.add_plugins((
        ExtractComponentPlugin::<Spatial>::default(),
        ExtractComponentPlugin::<OriginalView>::default(),
    ));
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(Core3d, encode.after(upscaling));
    }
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

type CameraInputs = (
    Entity,
    Option<&'static mut Spatial>,
    Option<&'static OriginalView>,
    &'static Msaa,
    Has<DepthPrepass>,
    Has<MotionVectorPrepass>,
    Has<TemporalJitter>,
    Option<&'static Smaa>,
    Option<&'static MipBias>,
);

// wgpu 29 on Metal loops over every draw in a multi-draw indirect
// command. For Spatial races keep Bevy's GPU instance preparation, but
// submit the batches directly. Choose once per viewer, before extraction.
// Shadow views live with this camera, even across render target changes.
pub(crate) fn select_draw_path(
    mut commands: Commands,
    adapter: Option<Res<bevy::render::renderer::RenderAdapterInfo>>,
    viewers: Query<(Entity, &Spatial), Added<crate::ViewerCamera>>,
) {
    for (entity, fx) in &viewers {
        if fx.temporal || adapter.as_ref().is_none_or(|info| info.backend != wgpu::Backend::Metal) {
            continue;
        }
        let direct = crate::dev::var("GRID_METAL_DIRECT_DRAWS").as_deref() != Ok("0");
        if direct {
            commands.entity(entity).insert(bevy::render::view::NoIndirectDrawing);
        }
        println!("metalfx spatial_direct_draws={direct}");
    }
}

// Only change the race camera. Keep existing prepasses and restore MSAA
// when the player switches back to native resolution.
pub(crate) fn prepare_camera(
    mut commands: Commands,
    driving: Option<Res<crate::Driving>>,
    views: Option<Res<crate::camera::Cameras>>,
    mut last: Local<(String, u64)>,
    mut cameras: Query<CameraInputs, With<crate::ViewerCamera>>,
    mut frame: Local<u32>,
) {
    for (entity, fx, original, msaa, depth, motion, jitter, smaa, mip_bias) in &mut cameras {
        let mut camera = commands.entity(entity);
        if let Some(mut fx) = fx.filter(|f| f.temporal && !f.unsupported.load(Ordering::Acquire)) {
            let view = views.as_ref().map_or("", |c| c.ident());
            let tick = driving.as_ref().map_or(0, |d| d.runtime.ticks);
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
                        msaa: *msaa,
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_restores_the_original_camera_and_only_its_prepasses() {
        let mut app = App::new();
        app.add_systems(PostUpdate, prepare_camera);
        let fx = Spatial {
            input: default(),
            output: default(),
            ready: default(),
            unsupported: default(),
            cut: true,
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
            ready: default(),
            unsupported: default(),
            cut: true,
            temporal: false,
            sharpen: false,
        };
        let temporal = Spatial { temporal: true, ..fx.clone() };
        assert!(!temporal.split_commands());
        let unsupported = fx.unsupported.clone();
        world.entity_mut(id).insert(fx);
        assert!(uses_scene_sample(&world, id));
        unsupported.store(true, Ordering::Release);
        assert!(!uses_scene_sample(&world, id));
        assert!(!world.get::<Spatial>(id).unwrap().split_commands());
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
