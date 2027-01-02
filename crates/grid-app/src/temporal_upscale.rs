//! Temporal upscaler for the phone (row 464, docs/ANDROID_PLAN.md "A temporal
//! upscaler"): Snapdragon Game Super Resolution 2, the two-pass fragment
//! variant. Off by default (Q67); `[video] upscaler`, the Graphics page's
//! "Upscaling", turns it on or off on a phone, `GRID_UPSCALER=gsr2` on any
//! machine.
//!
//! The camera is jittered by less than a texel each frame. The first pass
//! writes motion and depth edges at render size, the second resolves the scene
//! against the last output at screen size. Both run after the grade and the
//! motion blur and before the HUD.
//!
//! The still world's motion comes from the depth of the main pass and the
//! camera's last position. A car moves as one body: a box around it is drawn
//! over the motion target, and the pixels whose depth lies inside the box take
//! the car's own motion, so no body mesh is drawn a second time. Loose panels
//! count as the body; a rolling wheel takes no old colour. Car glass writes no
//! depth, so where one looks through a car the depth is the road's; there the
//! panes of the near cars are drawn into the motion target, or the lettering
//! on the glass would take the road's motion.
use crate::render_scale::{Filter, SceneDisplay};
use crate::settings::PhoneUpscaler;
use bevy::{
    anti_alias::smaa::Smaa,
    asset::{AssetId, uuid_handle},
    core_pipeline::{FullscreenShader, schedule::Core3d, upscaling::upscaling},
    math::{DMat4, DVec3},
    mesh::{MeshVertexBufferLayoutRef, VertexBufferLayout},
    pbr::JitterKeepsPipelines,
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        camera::{MipBias, TemporalJitter},
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        mesh::{RenderMesh, RenderMeshBufferInfo, allocator::MeshAllocator},
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{sampler, texture_2d, texture_depth_2d, uniform_buffer},
            *,
        },
        renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
        texture::GpuImage,
        view::ViewDepthTexture,
    },
    shader::ShaderDefVal,
    transform::TransformSystems,
};
use grid_tools::source_vehicle::WheelPose;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

const SHADER: Handle<Shader> = uuid_handle!("3c1de0b7-64a5-4f0c-9b52-8a7e2f5d1960");
const MAX_CARS: usize = 16;
const MOTION_FORMAT: TextureFormat = TextureFormat::Rgba16Float;
/// Square roots of the display colours: half the size of 16-bit floats.
const OUTPUT_FORMAT: TextureFormat = TextureFormat::Rgb10a2Unorm;
/// The box that takes a car's motion, in the car's frame (metres; AUTHORED:
/// a saloon with room for wings and mirrors).
const CAR_BOX: Vec3 = Vec3::new(1.2, 0.95, 2.7);
const CAR_BOX_CENTRE_Y: f32 = 0.75;
/// How far from the eye a car's panes are drawn into the motion (metres;
/// AUTHORED: beyond it a side window is about 20 rows high at 540 rows).
const PANE_REACH: f64 = 40.;
/// The tread speed from which a wheel is drawn from this frame alone (m/s; AUTHORED).
const LOOSE_TREAD: f32 = 1.5;
/// GSR 2's least share of old colour under a still camera (AUTHORED).
const STILL_KEEP: f32 = 0.3;

#[derive(Clone, Copy, Default, ShaderType)]
struct CarBox {
    clip_from_box: Mat4,
    box_from_clip: Mat4,
    previous_from_clip: Mat4,
    /// Each wheel's centre in the car's frame, and its radius.
    wheels: [Vec4; 4],
    /// How much of each wheel comes from this frame alone.
    spin: Vec4,
}

#[derive(Clone, Copy, Default, ShaderType)]
struct Frame {
    previous_from_clip: Mat4,
    box_size: Vec4,
    blend: Vec4,
    jitter: Vec4,
    boxes: [CarBox; MAX_CARS],
}

/// Whether the scene is scaled with it: the developer switch decides, else the
/// player's setting on a phone.
pub(crate) fn wanted(setting: PhoneUpscaler) -> bool {
    wanted_for(crate::dev::var("GRID_UPSCALER").ok().as_deref(), setting, crate::mobile::enabled())
}

fn wanted_for(switch: Option<&str>, setting: PhoneUpscaler, phone: bool) -> bool {
    match switch {
        Some(switch) => switch.eq_ignore_ascii_case("gsr2"),
        None => phone && setting == PhoneUpscaler::Gsr2,
    }
}

/// A Halton (2, 3) sequence, 32 long: 8 samples per screen pixel at half the
/// rows. In texels, x right and y down.
fn jitter(frame: u32) -> Vec2 {
    fn radical(mut n: u32, base: u32) -> f32 {
        let (mut f, mut value) = (1., 0.);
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

/// On the scene camera: the image it draws, and the two outputs that take
/// turns as the history.
#[derive(Component, Clone, ExtractComponent)]
pub(crate) struct History {
    input: Handle<Image>,
    outputs: [Handle<Image>; 2],
    screen: UVec2,
    write: usize,
    ready: Arc<AtomicBool>,
    count: u32,
    boxes: u32,
    frame: Box<Frame>,
    panes: Vec<Pane>,
}

/// A window of a near car.
#[derive(Clone, Copy)]
struct Pane {
    mesh: AssetId<Mesh>,
    clip_from_local: Mat4,
    car: u32,
}

/// The layout of a [`Pane`] in the instance buffer: the matrix and the car.
const PANE_STRIDE: u64 = 80;

/// What this module puts on the scene camera.
pub(crate) type Owned = (History, TemporalJitter, MipBias, JitterKeepsPipelines);

impl History {
    pub(crate) fn new(input: Handle<Image>, screen: UVec2, images: &mut Assets<Image>) -> Self {
        let mut output = || images.add(Image::new_target_texture(screen.x, screen.y, OUTPUT_FORMAT, None));
        Self {
            input,
            outputs: [output(), output()],
            screen,
            write: 0,
            ready: default(),
            count: 0,
            boxes: 0,
            frame: default(),
            panes: default(),
        }
    }

    /// Takes the scene from an image of another size. The outputs have the
    /// screen's size, so they and what they gathered stay; making them anew at
    /// every step of the dynamic height cost the phone about 26 ms. False when
    /// the screen itself changed.
    pub(crate) fn rescale(&mut self, input: &Handle<Image>, screen: UVec2) -> bool {
        let fits = self.screen == screen;
        if fits {
            self.input = input.clone();
        }
        fits
    }
}

/// What the last frame was drawn with.
#[derive(Default)]
struct Last {
    clip_from_world: Option<DMat4>,
    eye: Option<GlobalTransform>,
    cars: Vec<DMat4>,
}

/// A step of the camera that no drive makes in one frame.
fn camera_cut(a: &GlobalTransform, b: &GlobalTransform) -> bool {
    a.translation().distance(b.translation()) > 6. || a.forward().dot(*b.forward()) < 0.85
}

/// The rolling wheels of a car. Their spokes move against the body, and at
/// speed more than a spoke's gap in a frame, so no motion leads back to their
/// old picture: the faster the tread, the less of the history they take.
fn wheels(poses: &[WheelPose; 4], ground: &[crate::wheel_ground::Wheel; 4]) -> ([Vec4; 4], Vec4) {
    let tread = ground.map(|w| (w.longitudinal + w.velocity.dot(w.forward)).abs());
    let places = std::array::from_fn(|k| {
        let pose = &poses[k];
        let centre = Vec3::from_array(pose.anchor)
            + Vec3::from_array(pose.deformation_translation)
            + Vec3::from_array(pose.axis) * pose.displacement
            + Vec3::X * pose.shift;
        centre.extend(ground[k].radius)
    });
    (places, Vec4::from_array(tread.map(|speed| (speed / LOOSE_TREAD).min(1.))))
}

fn car_box(pose: DMat4, before: DMat4, clip_from_world: DMat4, previous: DMat4) -> CarBox {
    let world_from_box = pose
        * DMat4::from_translation(Vec3::new(0., CAR_BOX_CENTRE_Y, 0.).as_dvec3())
        * DMat4::from_scale(CAR_BOX.as_dvec3());
    let clip_from_box = clip_from_world * world_from_box;
    CarBox {
        clip_from_box: clip_from_box.as_mat4(),
        box_from_clip: clip_from_box.inverse().as_mat4(),
        previous_from_clip: (previous * before * pose.inverse() * clip_from_world.inverse()).as_mat4(),
        ..default()
    }
}

/// Whether the panes of a car at `pose` go into the motion: near, ahead of the
/// camera, and seen from outside (from inside, the glass shows the road).
fn panes_wanted(pose: &DMat4, eye: &GlobalTransform) -> bool {
    let at = eye.translation().as_dvec3();
    let to = pose.w_axis.truncate() - at;
    let local = (pose.inverse().transform_point3(at) - DVec3::Y * f64::from(CAR_BOX_CENTRE_Y)).abs();
    let inside = local.cmplt(CAR_BOX.as_dvec3()).all();
    !inside && to.length() < PANE_REACH && to.dot(eye.forward().as_dvec3()) > -f64::from(CAR_BOX.z)
}

type PaneQuery<'w, 's> = Query<
    'w,
    's,
    (&'static Mesh3d, &'static GlobalTransform, &'static InheritedVisibility, Option<&'static crate::OpponentPart>),
    (With<crate::car_reflection_overlay::ExteriorWindow>, Without<crate::car_batch::LodPart>),
>;

type SceneCamera<'a> =
    (Entity, &'a Camera, &'a GlobalTransform, &'a mut History, &'a mut Camera3d, Has<Smaa>);

fn update(
    mut commands: Commands,
    mut views: Query<SceneCamera>,
    (driving, replay): (Option<Res<crate::Driving>>, Option<Res<crate::replay::Replay>>),
    ground: Option<Res<crate::wheel_ground::WheelGround>>,
    windows: PaneQuery,
    mut last: Local<Last>,
) {
    let Ok((entity, camera, transform, mut history, mut camera_3d, smaa)) = views.single_mut() else {
        *last = default();
        return;
    };
    let usage = TextureUsages::from(camera_3d.depth_texture_usages);
    if !usage.contains(TextureUsages::TEXTURE_BINDING) {
        camera_3d.depth_texture_usages = (usage | TextureUsages::TEXTURE_BINDING).into();
    }
    let clip_from_world = camera.clip_from_view().as_dmat4() * transform.to_matrix().as_dmat4().inverse();
    let previous = last.clip_from_world.unwrap_or(clip_from_world);
    let reset = !history.ready.load(Ordering::Acquire)
        || last.eye.as_ref().is_none_or(|eye| camera_cut(eye, transform));
    let mut poses = Vec::new();
    if let Some(driving) = &driving {
        let pose = |car| crate::replay::drawn_pose(replay.as_deref(), driving, car);
        poses.extend((0..MAX_CARS).map_while(pose).map(|pose| pose.as_dmat4()));
    }
    // Bevy samples at the texel centre plus this offset.
    let offset = jitter(history.count);
    history.count = history.count.wrapping_add(1);
    // The filter smooths the edges itself.
    if smaa {
        commands.entity(entity).remove::<Smaa>();
    }
    // Finer texture levels, for the detail the jitter gathers.
    let rows = camera.physical_target_size().map_or(1., |s| s.y as f32);
    let bias = (rows / history.screen.y as f32).log2().min(0.);
    commands.entity(entity).insert((TemporalJitter { offset }, MipBias(bias), JitterKeepsPipelines));
    history.boxes = poses.len() as u32;
    let frame = &mut history.frame;
    frame.box_size = CAR_BOX.extend(CAR_BOX_CENTRE_Y);
    frame.previous_from_clip = (previous * clip_from_world.inverse()).as_mat4();
    frame.blend = Vec4::new(f32::from(reset), 0., 0., 0.);
    let still = previous.abs_diff_eq(clip_from_world, 1e-5);
    let half_width = 1. / camera.clip_from_view().x_axis.x;
    frame.jitter = Vec4::new(-offset.x, -offset.y, half_width, if still { STILL_KEEP } else { 0. });
    for (k, (slot, pose)) in frame.boxes.iter_mut().zip(&poses).enumerate() {
        let before = last.cars.get(k).copied().unwrap_or(*pose);
        *slot = car_box(*pose, before, clip_from_world, previous);
        let runtime = driving.as_ref().and_then(|d| match k {
            0 => Some(&d.runtime),
            k => d.opponents.as_ref()?.multi.cars.get(k),
        });
        if let (Some(runtime), Some(ground)) = (runtime, ground.as_ref().and_then(|g| g.cars.get(k))) {
            (slot.wheels, slot.spin) = wheels(&runtime.drawn_wheels(), ground);
        }
    }
    history.panes.clear();
    let wanted: Vec<bool> = poses.iter().map(|pose| panes_wanted(pose, transform)).collect();
    for (mesh, place, visible, part) in &windows {
        let car = part.map_or(0, |part| part.car);
        if visible.get() && wanted.get(car) == Some(&true) {
            history.panes.push(Pane {
                mesh: mesh.id(),
                clip_from_local: (clip_from_world * place.to_matrix().as_dmat4()).as_mat4(),
                car: car as u32,
            });
        }
    }
    *last = Last { clip_from_world: Some(clip_from_world), eye: Some(*transform), cars: poses };
}

/// Picks this frame's output and shows it, or the plain image until the passes run.
/// Runs before the UI, so the material change is drawn in the same frame.
fn present(
    mut views: Query<&mut History>,
    shown: Query<&MaterialNode<SceneDisplay>>,
    mut displays: ResMut<Assets<SceneDisplay>>,
) {
    let Ok(mut history) = views.single_mut() else { return };
    history.write ^= 1;
    let (image, filter) = if history.ready.load(Ordering::Acquire) {
        (&history.outputs[history.write], Filter::Reconstructed)
    } else {
        (&history.input, Filter::Bilinear)
    };
    for node in &shown {
        if displays.get(&node.0).is_some_and(|d| &d.image != image)
            && let Some(mut display) = displays.get_mut(&node.0)
        {
            display.image = image.clone();
            display.filter = filter;
        }
    }
}

/// The two passes; the GPU split counts them as the 3D camera's post work.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Passes;

#[derive(Resource)]
struct Pipelines {
    motion_layout: BindGroupLayoutDescriptor,
    resolve_layout: BindGroupLayoutDescriptor,
    convert: CachedRenderPipelineId,
    cars: CachedRenderPipelineId,
    resolve: CachedRenderPipelineId,
    point: Sampler,
    linear: Sampler,
}

/// Draws a [`Pane`] into the motion target.
#[derive(Resource)]
struct PanePipeline(BindGroupLayoutDescriptor);

impl SpecializedMeshPipeline for PanePipeline {
    type Key = ();

    fn specialize(
        &self,
        (): (),
        layout: &MeshVertexBufferLayoutRef,
    ) -> Result<RenderPipelineDescriptor, SpecializedMeshPipelineError> {
        let mut attributes: Vec<_> = (0..4)
            .map(|i| VertexAttribute {
                format: VertexFormat::Float32x4,
                offset: 16 * u64::from(i),
                shader_location: 1 + i,
            })
            .collect();
        attributes.push(VertexAttribute { format: VertexFormat::Uint32, offset: 64, shader_location: 5 });
        Ok(RenderPipelineDescriptor {
            label: Some("Temporal upscale pane_motion".into()),
            layout: vec![self.0.clone()],
            vertex: VertexState {
                shader: SHADER,
                shader_defs: Vec::new(),
                entry_point: Some("pane_vertex".into()),
                buffers: vec![
                    layout.0.get_layout(&[Mesh::ATTRIBUTE_POSITION.at_shader_location(0)])?,
                    VertexBufferLayout { array_stride: PANE_STRIDE, step_mode: VertexStepMode::Instance, attributes },
                ],
            },
            fragment: Some(FragmentState {
                shader: SHADER,
                shader_defs: Vec::new(),
                entry_point: Some("pane_motion".into()),
                targets: vec![Some(ColorTargetState {
                    format: MOTION_FORMAT,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
            }),
            ..default()
        })
    }
}

fn initialize(
    mut commands: Commands,
    device: Res<RenderDevice>,
    fullscreen: Res<FullscreenShader>,
    cache: Res<PipelineCache>,
) {
    let motion_layout = BindGroupLayoutDescriptor::new(
        "Temporal upscale motion",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::VERTEX_FRAGMENT,
            (uniform_buffer::<Frame>(false), sampler(SamplerBindingType::NonFiltering), texture_depth_2d()),
        ),
    );
    let image = || texture_2d(TextureSampleType::Float { filterable: true });
    let resolve_layout = BindGroupLayoutDescriptor::new(
        "Temporal upscale resolve",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                uniform_buffer::<Frame>(false),
                sampler(SamplerBindingType::NonFiltering),
                sampler(SamplerBindingType::Filtering),
                image(),
                image(),
                image(),
            ),
        ),
    );
    let queue = |entry: &'static str, layout: &BindGroupLayoutDescriptor, vertex, format, defs: Vec<ShaderDefVal>| {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(format!("Temporal upscale {entry}").into()),
            layout: vec![layout.clone()],
            vertex,
            fragment: Some(FragmentState {
                shader: SHADER,
                entry_point: Some(entry.into()),
                shader_defs: defs,
                targets: vec![Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })],
            }),
            // The far sides of a box, so it also covers a camera inside it.
            primitive: PrimitiveState {
                cull_mode: (entry == "car_motion").then_some(Face::Front),
                ..default()
            },
            ..default()
        })
    };
    let car_vertex = VertexState {
        shader: SHADER,
        entry_point: Some("car_vertex".into()),
        ..default()
    };
    let make = |filter| device.create_sampler(&SamplerDescriptor { mag_filter: filter, min_filter: filter, ..default() });
    commands.insert_resource(PanePipeline(motion_layout.clone()));
    commands.insert_resource(Pipelines {
        convert: queue("convert", &motion_layout, fullscreen.to_vertex_state(), MOTION_FORMAT, Vec::new()),
        cars: queue("car_motion", &motion_layout, car_vertex, MOTION_FORMAT, Vec::new()),
        resolve: queue("resolve", &resolve_layout, fullscreen.to_vertex_state(), OUTPUT_FORMAT, vec!["RESOLVE".into()]),
        motion_layout,
        resolve_layout,
        point: make(FilterMode::Nearest),
        linear: make(FilterMode::Linear),
    });
}

#[allow(clippy::too_many_arguments)]
fn draw(
    view: ViewQuery<(&History, &ViewDepthTexture)>,
    pipelines: Res<Pipelines>,
    cache: Res<PipelineCache>,
    images: Res<RenderAssets<GpuImage>>,
    queue: Res<RenderQueue>,
    mut uniform: Local<UniformBuffer<Frame>>,
    mut motion: Local<Option<(Texture, TextureView)>>,
    (meshes, allocator, pane): (Res<RenderAssets<RenderMesh>>, Res<MeshAllocator>, Res<PanePipeline>),
    mut variants: ResMut<SpecializedMeshPipelines<PanePipeline>>,
    mut instances: Local<Option<RawBufferVec<[u32; PANE_STRIDE as usize / 4]>>>,
    mut ctx: RenderContext,
) {
    let (history, depth) = view.into_inner();
    let (Some(convert), Some(cars), Some(resolve)) = (
        cache.get_render_pipeline(pipelines.convert),
        cache.get_render_pipeline(pipelines.cars),
        cache.get_render_pipeline(pipelines.resolve),
    ) else {
        return;
    };
    let (Some(input), Some(output), Some(old)) = (
        images.get(&history.input),
        images.get(&history.outputs[history.write]),
        images.get(&history.outputs[history.write ^ 1]),
    ) else {
        return;
    };
    let size = input.texture.size();
    if !depth.texture.usage().contains(TextureUsages::TEXTURE_BINDING) || depth.texture.size() != size {
        return;
    }
    if motion.as_ref().is_none_or(|(texture, _)| texture.size() != size) {
        let texture = ctx.render_device().create_texture(&TextureDescriptor {
            label: Some("Temporal upscale motion"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: MOTION_FORMAT,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&default());
        *motion = Some((texture, view));
    }
    let Some((_, motion)) = motion.as_ref() else { return };
    uniform.set(*history.frame);
    uniform.write_buffer(ctx.render_device(), &queue);
    let Some(frame) = uniform.binding() else { return };
    let instances = instances.get_or_insert_with(|| RawBufferVec::new(BufferUsages::VERTEX));
    instances.clear();
    let mut panes = Vec::with_capacity(history.panes.len());
    for draw in &history.panes {
        let Some(mesh) = meshes.get(draw.mesh) else { continue };
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
            continue;
        }
        let Ok(id) = variants.specialize(&cache, &pane, (), &mesh.layout) else { continue };
        let (Some(pipeline), Some(vertices)) =
            (cache.get_render_pipeline(id), allocator.mesh_vertex_slice(&draw.mesh))
        else {
            continue;
        };
        let indices = match mesh.buffer_info {
            RenderMeshBufferInfo::NonIndexed => None,
            RenderMeshBufferInfo::Indexed { count, index_format } => {
                let Some(slice) = allocator.mesh_index_slice(&draw.mesh) else { continue };
                Some((slice, count, index_format))
            }
        };
        let mut instance = [0; PANE_STRIDE as usize / 4];
        for (slot, value) in instance.iter_mut().zip(draw.clip_from_local.to_cols_array()) {
            *slot = value.to_bits();
        }
        instance[16] = draw.car;
        instances.push(instance);
        panes.push((pipeline, vertices, mesh.vertex_count, indices));
    }
    instances.write_buffer(ctx.render_device(), &queue);
    let motion_group = ctx.render_device().create_bind_group(
        "Temporal upscale motion",
        &cache.get_bind_group_layout(&pipelines.motion_layout),
        &BindGroupEntries::sequential((frame.clone(), &pipelines.point, depth.view())),
    );
    let resolve_group = ctx.render_device().create_bind_group(
        "Temporal upscale resolve",
        &cache.get_bind_group_layout(&pipelines.resolve_layout),
        &BindGroupEntries::sequential((
            frame,
            &pipelines.point,
            &pipelines.linear,
            &input.texture_view,
            motion,
            &old.texture_view,
        )),
    );
    // Both passes write every pixel, so a tile GPU need not load the target.
    let clear = Operations { load: LoadOp::Clear(default()), store: StoreOp::Store };
    for (label, target, group) in [
        ("Temporal upscale motion", motion, &motion_group),
        ("Temporal upscale resolve", &output.texture_view, &resolve_group),
    ] {
        let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: clear,
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, group, &[]);
        if std::ptr::eq(group, &resolve_group) {
            pass.set_pipeline(resolve);
            pass.draw(0..3, 0..1);
        } else {
            pass.set_pipeline(convert);
            pass.draw(0..3, 0..1);
            if history.boxes > 0 {
                pass.set_pipeline(cars);
                pass.draw(0..36, 0..history.boxes);
            }
            if let Some(buffer) = instances.buffer().filter(|_| !panes.is_empty()) {
                pass.set_vertex_buffer(1, *buffer.slice(..));
                for (i, (pipeline, vertices, count, indices)) in panes.iter().enumerate() {
                    let instance = i as u32..i as u32 + 1;
                    let first = vertices.range.start;
                    pass.set_pipeline(pipeline);
                    pass.set_vertex_buffer(0, *vertices.buffer.slice(..));
                    if let Some((indices, count, format)) = indices {
                        let start = indices.range.start;
                        pass.set_index_buffer(*indices.buffer.slice(..), *format);
                        pass.draw_indexed(start..start + count, first as i32, instance);
                    } else {
                        pass.draw(first..first + count, instance);
                    }
                }
            }
        }
    }
    if !history.ready.swap(true, Ordering::AcqRel) {
        println!(
            "temporal_upscale active input={}x{} output={}x{} mode=Gsr2",
            size.width,
            size.height,
            output.texture.width(),
            output.texture.height()
        );
    }
}

/// Installed on phones and with the developer switch; does nothing, and builds
/// no pipeline, until the scene camera has a [`History`].
pub(crate) fn install(app: &mut App) {
    let shader = Shader::from_wgsl(include_str!("temporal_upscale.wgsl"), "grid_temporal_upscale.wgsl");
    let _ = app.world_mut().resource_mut::<Assets<Shader>>().insert(SHADER.id(), shader);
    app.add_plugins((
        ExtractComponentPlugin::<History>::default(),
        ExtractComponentPlugin::<JitterKeepsPipelines>::default(),
    ));
    schedule(app);
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render
            .init_resource::<SpecializedMeshPipelines<PanePipeline>>()
            .add_systems(
                Render,
                initialize
                    .in_set(RenderSystems::PrepareResources)
                    .run_if(any_with_component::<History>.and_then(not(resource_exists::<Pipelines>))),
            )
            .add_systems(Core3d, draw.in_set(Passes).after(upscaling).run_if(resource_exists::<Pipelines>));
    }
}

fn schedule(app: &mut App) {
    app.add_systems(
        PostUpdate,
        // After `apply`, which gives and takes the history: what these two did
        // for one it has just taken would stay on the camera and the screen.
        (
            present.after(crate::render_scale::apply).before(bevy::ui::UiSystems::Prepare),
            update.after(crate::render_scale::apply).after(TransformSystems::Propagate),
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(previous: Mat4, ndc: Vec3) -> Vec2 {
        let before = previous * ndc.extend(1.);
        ndc.truncate() - before.truncate().truncate() / before.w
    }

    /// Q67: a phone's player turns it on; the developer switch wins.
    #[test]
    fn a_phone_scales_with_gsr2_when_its_player_chose_it() {
        use PhoneUpscaler::*;
        assert!(!wanted_for(None, PhoneUpscaler::default(), true));
        assert!(wanted_for(None, Gsr2, true));
        assert!(!wanted_for(None, Gsr2, false));
        assert!(wanted_for(Some("gsr2"), Bilinear, false));
        assert!(!wanted_for(Some("bilinear"), Gsr2, true));
    }

    /// Turned off in a race, the camera stands still again and the screen shows
    /// the scene, not the last picture of GSR 2; and it can be turned on again.
    #[test]
    fn switching_off_in_a_race_leaves_nothing_behind() {
        use crate::render_scale::{RenderScale, apply};
        use bevy::{camera::RenderTarget, window::PrimaryWindow};
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<SceneDisplay>>()
            .init_resource::<UiScale>()
            .insert_resource(RenderScale::at_rows(540))
            .add_systems(PostUpdate, apply.before(bevy::ui::UiSystems::Prepare));
        schedule(&mut app);
        app.world_mut().spawn((Window { resolution: (1920, 1080).into(), ..default() }, PrimaryWindow));
        let camera = app.world_mut().spawn((crate::ViewerCamera, Camera3d::default())).id();
        let turn = |app: &mut App, on| {
            app.world_mut().resource_mut::<RenderScale>().set_temporal(on);
            app.update();
        };
        let owns = |app: &App| {
            let camera = app.world().entity(camera);
            [camera.contains::<History>(), camera.contains::<TemporalJitter>(), camera.contains::<MipBias>()]
        };
        // Whether the screen shows the image the scene is drawn to.
        let plain = |app: &App| {
            let Some(RenderTarget::Image(target)) = app.world().get::<RenderTarget>(camera) else { return false };
            let mut shown = app.world().resource::<Assets<SceneDisplay>>().iter();
            shown.all(|(_, d)| d.image == target.handle && d.filter == Filter::Bilinear)
        };
        for _ in 0..2 {
            turn(&mut app, true);
            app.world().get::<History>(camera).unwrap().ready.store(true, Ordering::Release);
            app.update();
            assert_eq!((owns(&app), plain(&app)), ([true; 3], false));
            turn(&mut app, false);
            assert_eq!((owns(&app), plain(&app)), ([false; 3], true));
            app.update();
            assert_eq!((owns(&app), plain(&app)), ([false; 3], true));
        }
    }

    /// A step of the dynamic height keeps the outputs and their content; a
    /// new screen size does not.
    #[test]
    fn another_render_height_keeps_the_history() {
        let mut images = Assets::<Image>::default();
        let mut image = |rows| images.add(Image::new_target_texture(2 * rows, rows, OUTPUT_FORMAT, None));
        let (first, second) = (image(72), image(54));
        let mut history = History::new(first, UVec2::new(240, 108), &mut images);
        history.ready.store(true, Ordering::Release);
        let outputs = history.outputs.clone();
        assert!(history.rescale(&second, UVec2::new(240, 108)));
        assert_eq!((&history.input, &history.outputs), (&second, &outputs));
        assert!(history.ready.load(Ordering::Acquire));
        assert!(!history.rescale(&second, UVec2::new(108, 240)));
    }

    #[test]
    fn a_car_box_gives_the_cars_own_motion() {
        let clip = DMat4::perspective_infinite_reverse_rh(1., 16. / 9., 0.1);
        let eye = |x: f64| DMat4::from_translation(DVec3::new(x, 1.5, 6.));
        let (now, before) = (clip * eye(2.).inverse(), clip * eye(1.2).inverse());
        let car = |x: f64, yaw: f64| {
            DMat4::from_rotation_translation(
                bevy::math::DQuat::from_rotation_y(yaw),
                DVec3::new(x, 0., -4.),
            )
        };
        let (pose, old) = (car(2.5, 0.1), car(1.5, 0.05));
        let point = DVec3::new(0.4, 0.6, 1.1);
        let ndc = now.project_point3(pose.transform_point3(point)).as_vec3();
        let was = before.project_point3(old.transform_point3(point)).as_vec3();
        let slot = car_box(pose, old, now, before);
        assert!((moved(slot.previous_from_clip, ndc) - (ndc - was).truncate()).length() < 1e-4);
        let local = slot.box_from_clip * ndc.extend(1.);
        assert!((local.truncate() / local.w).abs().max_element() < 1.);
        let outside = now.project_point3(pose.transform_point3(point + DVec3::X * 3.)).as_vec3();
        let local = slot.box_from_clip * outside.extend(1.);
        assert!((local.truncate() / local.w).abs().max_element() > 1.);
    }

    #[test]
    fn rolling_wheels_take_no_old_colour() {
        let pose = WheelPose {
            anchor: [0.7, 0.3, 1.2],
            axis: [0., 1., 0.],
            displacement: 0.05,
            steering: [1., 0.],
            phase: 0.,
            shift: 0.,
            camber: 0.,
            wobble: 0.,
            deformation_translation: [0.; 3],
            deformation_orientation: Mat4::IDENTITY.to_cols_array_2d(),
        };
        let at = |speed: f32, slip: f32| crate::wheel_ground::Wheel {
            forward: Vec3::Z,
            velocity: Vec3::Z * speed,
            longitudinal: slip,
            radius: 0.33,
            ..default()
        };
        // Parked, rolling, locked while sliding, spinning on the spot.
        let (places, spin) = wheels(&[pose; 4], &[at(0., 0.), at(30., 0.), at(30., -30.), at(0., 9.)]);
        assert!(places[0].abs_diff_eq(Vec4::new(0.7, 0.35, 1.2, 0.33), 1e-6));
        assert!(spin.abs_diff_eq(Vec4::new(0., 1., 0., 1.), 1e-6));
    }

    #[test]
    fn panes_are_drawn_for_near_cars_seen_from_outside() {
        let eye = GlobalTransform::from_translation(Vec3::new(0., 1.2, 0.));
        let car = |x: f64, z: f64| DMat4::from_translation(DVec3::new(x, 0., z));
        assert!(panes_wanted(&car(1., -8.), &eye));
        assert!(!panes_wanted(&car(0., 0.3), &eye), "the driver looks through the glass");
        assert!(!panes_wanted(&car(0., -60.), &eye));
        assert!(!panes_wanted(&car(0., 9.), &eye));
    }

    /// The text one shader variant compiles to.
    fn variant(source: &str, defs: &[&str]) -> String {
        // Per open block: whether it and all around it are kept, and around it.
        let mut open: Vec<(bool, bool)> = Vec::new();
        let mut text = String::new();
        for line in source.lines() {
            let kept = open.last().is_none_or(|block| block.0);
            let line = line.trim_end();
            if let Some(name) = line.strip_prefix("#ifdef ") {
                open.push((kept && defs.contains(&name), kept));
            } else if let Some(name) = line.strip_prefix("#ifndef ") {
                open.push((kept && !defs.contains(&name), kept));
            } else if line == "#else" {
                let block = open.last_mut().unwrap();
                block.0 = block.1 && !block.0;
            } else if line == "#endif" {
                open.pop().unwrap();
            } else if kept {
                text.push_str(line);
                text.push('\n');
            }
        }
        assert!(open.is_empty());
        text
    }

    #[test]
    fn every_shader_variant_validates() {
        for defs in [&[][..], &["RESOLVE"]] {
            let text = variant(include_str!("temporal_upscale.wgsl"), defs);
            let module = naga::front::wgsl::parse_str(&text)
                .unwrap_or_else(|e| panic!("{defs:?}: {}", e.emit_to_string(&text)));
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::empty(),
            )
            .validate(&module)
            .unwrap_or_else(|e| panic!("{defs:?}: {e:?}"));
        }
    }
}
