//! Packed far and near vehicle probes, with optional diagnostic readback.
mod copy;
pub(crate) mod geometry;

use super::{FAR, Selection};
use bevy::{
    camera::{
        Camera3dDepthLoadOp, CameraMainTextureUsages, CameraProjection,
        RenderTarget, SubCameraView, primitives::Frustum, visibility::RenderLayers,
    },
    core_pipeline::{
        Core3d, core_3d::{Transparent3d, main_opaque_pass_3d}, schedule::Core3dSystems, tonemapping::Tonemapping,
        upscaling::upscaling,
    },
    ecs::system::SystemParam,
    math::{Vec3A, primitives::ViewFrustum},
    pbr::{MaterialBindGroupAllocators, PreparedMaterial, RenderMaterialInstances},
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        erased_render_asset::ErasedRenderAssets,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        gpu_readback::{Readback, ReadbackComplete},
        render_asset::RenderAssets,
        render_phase::{PhaseItem, SortedRenderPhase, ViewSortedRenderPhases},
        render_resource::*,
        renderer::{PendingCommandBuffers, RenderContext, RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue, ViewQuery},
        texture::GpuImage,
        view::{ExtractedView, RenderVisibleEntities, ViewTarget},
    },
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

pub(crate) const SKY_LAYER: usize = 22;
const SKY_FACES: [usize; 5] = [0, 1, 2, 4, 5];
const SKY_MASK: u8 = 0b110111;
const ALL_FACES: u8 = 0b111111;
const DOWN: usize = 3;
// The far child uses sky-only face mode 1 except for −Z; −Y has no pass.
const FAR_GEOMETRY_FACE: usize = 5;
pub(super) const CLEAR_RGBA: [u8; 4] = [26, 26, 26, 255];
const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
// The retained far draw matrices use 0.2 m, including the geometry on -Z.
const FAR_NEAR: f32 = 0.2;
const NEAR_FAR: f32 = 300.;

#[derive(Component, Clone, Copy, ExtractComponent)]
pub(super) struct Face {
    index: usize,
    heading: Vec2,
    near: bool,
}

#[derive(Clone, Resource, ExtractResource)]
pub(crate) struct Producer {
    array: Handle<Image>,
    pair: Handle<Image>,
    near_cube: Option<Handle<Image>>,
    snapshot: Option<Handle<Image>>,
    faces: Vec<(usize, bool, Handle<Image>)>,
    size: u32,
    after: Option<u64>,
    copies: Arc<AtomicU64>,
    ordinary: bool,
    timeline: bool,
    published: Arc<AtomicBool>,
    current_frame: Option<CurrentFrame>,
    /// Timeline writers must all be queued and bound before a face counts as
    /// drawn (same check as same-frame validity, also when sliced).
    strict_writers: bool,
    /// The views are drawn over several frames (super::slice): the render
    /// world keeps its capture state between frames and publishes each near
    /// face as it is drawn.
    sliced: bool,
    /// Sliced with the scenery face on its own cadence (slice::Levers::far_geometry_every):
    /// the far faces carry their own headings and every far draw refilters.
    far_independent: bool,
    /// Sliced near faces publish their last near geometry over the current
    /// backgrounds every time the backgrounds change (slice::Levers::compose).
    compose: bool,
}

/// The main world's choice of packed views to draw (super::slice).
#[derive(Resource)]
struct Slicing {
    near: super::slice::Scheduler,
    far: super::slice::FarRound,
    near_per_frame: usize,
    far_every: usize,
    far_geometry_every: usize,
    view_face: super::slice::ViewFace,
    /// The views were drawn last frame; after a pause all are redrawn.
    was_active: bool,
    /// `GRID_REFL_AGE_LOG`: frames between lines with each near face's
    /// longest wait (0: no log).
    age_log: u32,
    /// Sliced frames since the last age line.
    logged: u32,
}

#[derive(Clone)]
struct CurrentFrame {
    validity: Handle<Image>,
    values: Handle<Image>,
    missing_face_frame: Option<u32>,
}

impl CurrentFrame {
    fn images<'a>(&self, images: &'a RenderAssets<GpuImage>) -> Option<(&'a GpuImage, &'a GpuImage)> {
        Some((images.get(&self.values)?, images.get(&self.validity)?))
    }
}

#[derive(Default, Resource)]
struct WrittenFaces(u8);

/// The heading each far face was last drawn with (cube face order).
#[derive(Resource)]
struct FarHeadings([Vec2; 6]);

impl Default for FarHeadings {
    fn default() -> Self {
        Self([Vec2::X; 6])
    }
}

#[derive(Default, Resource)]
struct Capture {
    active: bool,
    backgrounds: u8,
    final_faces: u8,
    published: bool,
    done: bool,
    validity_reset: bool,
    witness_frame: Option<u32>,
}

/// Check the same material binding prerequisites as Bevy's DrawMaterial for
/// the queued writers. This does not measure fragments surviving coverage.
#[derive(SystemParam)]
struct WriterBindings<'w> {
    instances: Res<'w, RenderMaterialInstances>,
    materials: Res<'w, ErasedRenderAssets<PreparedMaterial>>,
    allocators: Res<'w, MaterialBindGroupAllocators>,
}

impl WriterBindings<'_> {
    fn ready(&self, item: &Transparent3d) -> bool {
        self.instances.instances.get(&item.main_entity())
            .and_then(|instance| self.materials.get(instance.asset_id)
                .zip(self.allocators.get(&instance.asset_id.type_id())))
            .and_then(|(material, allocator)| allocator.get(material.binding.group))
            .is_some_and(|slab| slab.bind_group().is_some())
    }

    fn phase_ready(&self, phase: &SortedRenderPhase<Transparent3d>, visible: &RenderVisibleEntities) -> bool {
        // Every mesh on these private camera layers is a transparent packed
        // writer. A visible writer omitted by queueing must not pass an all()
        // check over the retained items alone. Background-only faces are legal.
        if visible.get::<Mesh3d>().is_some_and(|meshes| {
            meshes.iter_visible().any(|(entity, main)| !phase.items.contains_key(&(*entity, *main)))
        }) {
            return false;
        }
        // Follow SortedRenderPhase::render_range's batch traversal. An empty
        // range at a batch head skips the item; covered batch members are fine.
        let mut items = phase.items.values();
        while let Some(item) = items.next() {
            let count = item.batch_range().len();
            if count == 0 || !self.ready(item) {
                return false;
            }
            if count > 1 && items.nth(count - 2).is_none() {
                return false;
            }
        }
        true
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn install(
    app: &mut App,
    size: u32,
    per_frame: usize,
    ordinary: bool,
    visibility: &std::path::Path,
    refmap_size: f32,
    refmap_dist: f32,
    current_frame: bool,
    timeline: bool,
    levers: super::slice::Levers,
) {
    let after = crate::dev::var("GRID_VEHICLE_PACKED_FAR_DUMP")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|&value| value > 0);
    let receiver = ordinary || crate::dev::var("GRID_VEHICLE_PACKED_RECEIVER").as_deref() == Ok("1");
    if after.is_none() && !receiver {
        return;
    }
    if per_frame != 6 || app.get_sub_app(RenderApp).is_none() {
        eprintln!(
            "vehicle_packed_far unsupported: requires a renderer and all six dynamic faces per frame"
        );
        return;
    }

    // Explicit diagnostic geometry modes retain their historical behavior.
    let override_control = geometry::SelectionControl::diagnostic();
    let control = override_control.unwrap_or(if ordinary {
        geometry::SelectionControl::Combined
    } else {
        geometry::SelectionControl::Provisional
    });
    let ordinary = ordinary && override_control.is_none();
    let current_frame = current_frame && ordinary;
    // Every route slices its views, timeline routes included: a sliced face
    // keeps its last complete image, so the per-frame validity reset (which
    // forced all views every frame) is not needed there.
    let sliced = levers.packed_sliced() && ordinary && after.is_none();
    let strict_writers = current_frame;
    let current_frame = current_frame && !sliced;
    let mut images = app.world_mut().resource_mut::<Assets<Image>>();
    let mut array = Image::new_fill(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 6,
        },
        TextureDimension::D2,
        &CLEAR_RGBA,
        FORMAT,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    );
    array.texture_descriptor.usage =
        TextureUsages::COPY_SRC | TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING;
    let array = images.add(array);
    let mut pair = Image::new_fill(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 18,
        },
        TextureDimension::D2,
        &CLEAR_RGBA,
        FORMAT,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    );
    pair.texture_descriptor.usage =
        TextureUsages::COPY_SRC | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT
            | TextureUsages::TEXTURE_BINDING;
    let snapshot = (receiver && after.is_some()).then(|| {
        let mut snapshot = pair.clone();
        snapshot.texture_descriptor.usage = TextureUsages::COPY_SRC | TextureUsages::COPY_DST;
        images.add(snapshot)
    });
    let pair = images.add(pair);
    let near_cube = receiver.then(|| {
        let mut cube = Image::new_fill(
            Extent3d { depth_or_array_layers: 6, ..face_extent(size) },
            TextureDimension::D2,
            &CLEAR_RGBA,
            FORMAT,
            bevy::asset::RenderAssetUsages::RENDER_WORLD,
        );
        cube.texture_descriptor.usage =
            TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT;
        cube.texture_view_descriptor = Some(TextureViewDescriptor {
            dimension: Some(TextureViewDimension::Cube),
            ..default()
        });
        cube.sampler = bevy::image::ImageSampler::linear();
        images.add(cube)
    });
    let current = current_frame.then(|| {
        let mut values = Image::new(
            Extent3d { width: 2, ..face_extent(1) },
            TextureDimension::D2,
            vec![0, 255],
            TextureFormat::R8Unorm,
            bevy::asset::RenderAssetUsages::RENDER_WORLD,
        );
        values.texture_descriptor.usage = TextureUsages::COPY_SRC | TextureUsages::COPY_DST;
        let mut validity = Image::new_fill(
            face_extent(1),
            TextureDimension::D2,
            &[0],
            TextureFormat::R8Unorm,
            bevy::asset::RenderAssetUsages::RENDER_WORLD,
        );
        validity.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
        let missing_face_frame = crate::dev::var("GRID_VEHICLE_PACKED_MISSING_FACE_FRAME")
            .ok()
            .and_then(|value| value.parse::<u32>().ok())
            .filter(|frame| (2..=4096).contains(frame));
        CurrentFrame { validity: images.add(validity), values: images.add(values), missing_face_frame }
    });
    let faces = SKY_FACES
        .into_iter()
        .map(|face| (face, false))
        .chain((0..6).map(|face| (face, true)))
        .map(|(face, near)| {
            (
                face,
                near,
                images.add(Image::new_target_texture(size, size, FORMAT, None)),
            )
        })
        .collect();
    if sliced {
        app.insert_resource(Slicing {
            // The downward near face holds the sky alone.
            near: super::slice::Scheduler::new(0.1),
            far: super::slice::FarRound::default(),
            near_per_frame: levers.near_per_frame,
            far_every: levers.far_every,
            far_geometry_every: levers.far_geometry_every,
            view_face: levers.view_face,
            was_active: false,
            age_log: crate::dev::var("GRID_REFL_AGE_LOG").ok().and_then(|v| v.parse().ok()).unwrap_or(0),
            logged: 0,
        });
    }
    println!(
        "vehicle_packed_slicing sliced={sliced} near_per_frame={} far_every={} far_geometry_every={} compose={}",
        levers.near_per_frame, levers.far_every, levers.far_geometry_every, levers.compose
    );
    let far_independent = sliced && levers.far_geometry_every > 0;
    let compose = sliced && levers.compose && near_cube.is_some();
    app.insert_resource(Producer {
        array,
        pair,
        near_cube,
        snapshot,
        faces,
        size,
        after,
        copies: Arc::default(),
        ordinary,
        timeline: ordinary && timeline,
        published: Arc::default(),
        current_frame: current,
        strict_writers,
        sliced,
        far_independent,
        compose,
    })
    .add_plugins((
        ExtractComponentPlugin::<Face>::default(),
        ExtractResourcePlugin::<Producer>::default(),
    ))
    .add_systems(
        PostUpdate,
        (follow, activate_receiver)
            .chain()
            .after(super::follow)
            .before(bevy::camera::CameraUpdateSystems)
            .before(bevy::transform::TransformSystems::Propagate)
            .before(crate::car_reflection_overlay::Systems),
    );
    if after.is_some() {
        app.add_systems(Last, request_dump);
    }
    copy::install(app);
    geometry::install(app, visibility, refmap_size, refmap_dist, control, ordinary);
    let render = app.sub_app_mut(RenderApp);
    if current_frame {
        // Begin precedes camera_driver (Render). Append a finished buffer:
        // push_encoder would put it after all ordered camera buffers.
        render.add_systems(RenderGraph, reset_validity.in_set(RenderGraphSystems::Begin));
    }
    render
        .init_resource::<WrittenFaces>()
        .init_resource::<FarHeadings>()
        .init_resource::<Capture>()
        .add_systems(
            Core3d,
            seed_near
                .before(main_opaque_pass_3d)
                .in_set(Core3dSystems::MainPass),
        )
        .add_systems(Core3d, pack_face.after(upscaling))
        .add_systems(Core3d, capture_pair.after(pack_face))
        .add_systems(Core3d, capture_near.after(upscaling))
        .add_systems(Render, reset_faces.in_set(RenderSystems::Cleanup));
}

#[allow(clippy::type_complexity)]
fn activate_receiver(
    producer: Res<Producer>,
    fallback: Res<super::Cube>,
    faces: Query<&Camera, With<Face>>,
    mut working: Query<&mut Camera, (With<super::FaceCamera>, Without<Face>)>,
    test: Option<Res<crate::perf_test::PerfTest>>,
    mut environment: ResMut<crate::car_reflection_overlay::Environment>,
) {
    let Some(cube) = producer.near_cube.as_ref() else { return };
    // Back to the working cube: draw its faces this frame, also when they
    // were idle (GRID_REFL_WORKING_IDLE).
    let mut fall_back = |environment: &mut crate::car_reflection_overlay::Environment| {
        *environment = crate::car_reflection_overlay::Environment::working(fallback.image.clone());
        if !test.as_ref().is_some_and(|t| t.active().reflections) {
            for mut camera in &mut working {
                camera.is_active = true;
            }
        }
    };
    // Unsliced, a timeline cube may only reach materials through same-frame
    // validity; sliced, it uses the ready check below like every route.
    if producer.timeline && producer.current_frame.is_none() && !producer.sliced {
        if environment.packed || environment.current_packed.is_some() {
            fall_back(&mut environment);
        }
        return;
    }
    if let Some(current) = &producer.current_frame {
        if environment.current_packed.is_none() && producer.published.load(Ordering::Acquire) {
            environment.current_packed = Some(crate::car_reflection_overlay::CurrentPacked {
                cube: cube.clone(),
                validity: current.validity.clone(),
            });
            println!("vehicle_packed_receiver sampling=current_frame_validity");
        }
        return;
    }
    let ready = if producer.ordinary {
        producer.published.load(Ordering::Acquire) && faces.iter().any(|camera| camera.is_active)
    } else {
        producer.copies.load(Ordering::Acquire) > 0
    };
    if ready && !environment.packed {
        environment.image = cube.clone();
        environment.packed = true;
        println!("vehicle_packed_receiver sampling=near_cube rgba_after_filter=true");
    } else if !ready && environment.packed {
        fall_back(&mut environment);
    }
}

fn reset_validity(
    producer: Res<Producer>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    mut pending: ResMut<PendingCommandBuffers>,
    mut capture: ResMut<Capture>,
) {
    capture.validity_reset = false;
    let Some(current) = &producer.current_frame else { return };
    let Some((values, validity)) = current.images(&images) else { return };
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor {
        label: Some("Packed vehicle: reset current-frame validity"),
    });
    encoder.copy_texture_to_texture(
        values.texture.as_image_copy(),
        validity.texture.as_image_copy(),
        face_extent(1),
    );
    pending.push([encoder.finish()]);
    capture.validity_reset = true;
    if current.missing_face_frame.is_some() {
        if let Some(frame) = &mut capture.witness_frame {
            *frame = frame.saturating_add(1);
        } else if producer.published.load(Ordering::Acquire) {
            capture.witness_frame = Some(1);
        }
    }
}

pub(super) fn spawn_faces(
    commands: &mut Commands,
    producer: &Producer,
    source_sky: bool,
    geometry_ready: bool,
) {
    if !source_sky {
        eprintln!(
            "vehicle_packed_far unsupported: route has no loaded source sky with positive HDRRange"
        );
        return;
    }
    if producer.ordinary && !geometry_ready {
        eprintln!("vehicle_packed_far ordinary unavailable: route has no supported packed scenery inputs");
        return;
    }
    let clear = f32::from(CLEAR_RGBA[0]) / 255.;
    for (face, near, image) in &producer.faces {
        let mut layers = match (*near, *face) {
            (true, DOWN) => RenderLayers::layer(SKY_LAYER),
            (true, _) => RenderLayers::layer(geometry::NEAR_LAYER),
            (false, FAR_GEOMETRY_FACE) => RenderLayers::from_layers(&[SKY_LAYER, geometry::FAR_LAYER]),
            (false, _) => RenderLayers::layer(SKY_LAYER),
        };
        if geometry_face(*near, *face) {
            layers = layers.with(geometry::face_layer(*near, *face));
        }
        commands.spawn((
            Face {
                index: *face,
                heading: Vec2::X,
                near: *near,
            },
            Name::new(format!(
                "packed vehicle {} face {face}",
                if *near { "near" } else { "far" }
            )),
            Camera3d {
                depth_load_op: Camera3dDepthLoadOp::Clear(0.),
                ..default()
            },
            Camera {
                is_active: false,
                order: if *near { -26 } else { -32 } + *face as isize,
                clear_color: ClearColorConfig::Custom(Color::linear_rgb(clear, clear, clear)),
                ..default()
            },
            RenderTarget::Image(image.clone().into()),
            Projection::custom(Projector {
                face: *face,
                heading: Vec2::X,
                size: Vec2::splat(producer.size as f32),
                near: *near,
            }),
            Transform::default(),
            Tonemapping::None,
            Msaa::Off,
            CameraMainTextureUsages::default().with(TextureUsages::COPY_DST),
            layers,
            bevy::light::cluster::ClusterConfig::Single,
        ));
    }
}

fn geometry_face(near: bool, face: usize) -> bool {
    if near { face != DOWN } else { face == FAR_GEOMETRY_FACE }
}

/// The near face that looks from the cube centre toward `toward` (the
/// camera): a body surface seen from the camera reflects mostly that way.
/// None when the camera sits at the centre (inside the car).
fn view_face(toward: Vec3) -> Option<usize> {
    let toward = toward.try_normalize().filter(|_| toward.length() > 0.5)?;
    (0..6).max_by(|&a, &b| {
        let look = |face| Projector { face, heading: Vec2::X, size: Vec2::ONE, near: true }.basis().2.dot(toward);
        look(a).total_cmp(&look(b))
    })
}

#[allow(clippy::type_complexity)]
fn follow(
    selection: Res<Selection>,
    producer: Res<Producer>,
    viewer: Query<&Transform, With<crate::ViewerCamera>>,
    mut views: Query<
        (&mut Face, &mut Camera, &mut Transform, &mut Projection),
        (With<Face>, Without<crate::ViewerCamera>),
    >,
    test: Option<Res<crate::perf_test::PerfTest>>,
    timeline: Option<Res<geometry::timeline::Witness>>,
    mut slicing: Option<ResMut<Slicing>>,
) {
    let off = test.is_some_and(|t| t.active().reflections)
        || (producer.timeline && timeline.is_none_or(|timeline| !timeline.ready()));
    let viewer = viewer.single().ok().filter(|_| !off);
    let heading = viewer
        .map(|viewer| {
            let forward = viewer.forward();
            Vec2::new(-forward.z, forward.x)
        })
        .filter(|axis| axis.length_squared() > 1e-8)
        .and_then(Vec2::try_normalize);
    let pose = selection.centre.filter(|p| p.is_finite()).zip(heading);
    // The near and far faces to draw as masks, with the far faces' heading.
    let (near, far, heading) = match (slicing.as_deref_mut(), pose) {
        (Some(slicing), Some((centre, heading))) => {
            let (step, cut) = slicing.near.moved(Some(centre));
            let all = cut || !slicing.was_active || !producer.published.load(Ordering::Acquire);
            slicing.was_active = true;
            let view = viewer
                .and_then(|viewer| view_face(viewer.translation - centre))
                .map(|face| (face, slicing.view_face));
            let near = slicing.near.pick_viewed(slicing.near_per_frame, step, all, view);
            if slicing.age_log > 0 {
                slicing.logged += 1;
                if slicing.logged >= slicing.age_log {
                    slicing.logged = 0;
                    let worst = slicing.near.take_worst().map(|age| age as u32);
                    println!(
                        "car_reflections near_face_ages frames={} worst={worst:?} view_face={:?}",
                        slicing.age_log,
                        view.map(|(face, _)| face),
                    );
                }
            }
            let (far, heading) =
                slicing.far.step(slicing.far_every, slicing.far_geometry_every, heading, all);
            (near, far, heading)
        }
        (slicing, pose) => {
            if let Some(slicing) = slicing {
                slicing.was_active = false;
            }
            (ALL_FACES, SKY_MASK, pose.map_or(Vec2::X, |(_, heading)| heading))
        }
    };
    let pose = pose.map(|(centre, _)| (centre, heading));
    for (mut face, mut camera, mut transform, mut projection) in &mut views {
        let drawn = if face.near {
            near & 1 << face.index != 0
        } else {
            far & 1 << face.index != 0
        };
        let active = pose.is_some() && drawn;
        if camera.is_active != active {
            camera.is_active = active;
        }
        let Some((centre, heading)) = pose else {
            continue;
        };
        if transform.translation != centre {
            transform.translation = centre;
        }
        if face.near {
            continue;
        }
        if face.heading != heading {
            face.heading = heading;
        }
        if let Projection::Custom(custom) = &*projection
            && custom
                .get::<Projector>()
                .is_some_and(|p| p.heading == heading)
        {
            continue;
        }
        if let Projection::Custom(custom) = &mut *projection
            && let Some(projector) = custom.get_mut::<Projector>()
        {
            projector.heading = heading;
        }
    }
}

#[derive(Clone, Debug)]
struct Projector {
    face: usize,
    heading: Vec2,
    size: Vec2,
    near: bool,
}

impl Projector {
    fn basis(&self) -> (Vec3, Vec3, Vec3) {
        if self.near {
            return match self.face {
                0 => (Vec3::Z, Vec3::Y, Vec3::X),
                1 => (Vec3::NEG_Z, Vec3::Y, Vec3::NEG_X),
                2 => (Vec3::X, Vec3::Z, Vec3::Y),
                3 => (Vec3::X, Vec3::NEG_Z, Vec3::NEG_Y),
                4 => (Vec3::X, Vec3::Y, Vec3::NEG_Z),
                5 => (Vec3::NEG_X, Vec3::Y, Vec3::Z),
                _ => unreachable!("invalid near face"),
            };
        }
        match self.face {
            0 => (Vec3::NEG_Z, Vec3::Y, Vec3::X),
            1 => (Vec3::Z, Vec3::Y, Vec3::NEG_X),
            2 => (Vec3::X, Vec3::NEG_Z, Vec3::Y),
            4 => (Vec3::X, Vec3::Y, Vec3::Z),
            5 => (Vec3::NEG_X, Vec3::Y, Vec3::NEG_Z),
            _ => unreachable!("far face is skipped"),
        }
    }

    /// The same mapping used by the near copy when looking up the far array.
    fn warp(&self) -> Mat3 {
        let Vec2 { x: c, y: s } = self.heading;
        Mat3::from_cols(
            Vec3::new(-c, 0., -1.5 * s),
            Vec3::Y,
            Vec3::new(-s, 0., 1.5 * c),
        )
    }

    fn projection_basis(&self) -> (Vec3, Vec3, Vec3) {
        let (right, up, forward) = self.basis();
        if self.near {
            (right, up, forward)
        } else {
            let basis = self.warp().transpose();
            (basis * right, basis * up, basis * forward)
        }
    }
}

impl CameraProjection for Projector {
    fn get_clip_from_view(&self) -> Mat4 {
        let (right, up, w) = self.projection_basis();
        // Move screen-space projection by half a pixel to reproduce D3D9
        // integer centres with Bevy's half-integer fragment positions.
        let x = right + w / self.size.x;
        let y = up - w / self.size.y;
        let far = self.far();
        let z = w * (-FAR_NEAR / (far - FAR_NEAR));
        Mat4::from_cols(
            x.extend(0.),
            y.extend(0.),
            z.extend(FAR_NEAR * far / (far - FAR_NEAR)),
            w.extend(0.),
        )
        .transpose()
    }

    fn get_clip_from_view_for_sub(&self, _: &SubCameraView) -> Mat4 {
        self.get_clip_from_view()
    }

    fn update(&mut self, width: f32, height: f32) {
        self.size = Vec2::new(width, height).max(Vec2::ONE);
    }

    fn far(&self) -> f32 {
        if self.near { NEAR_FAR } else { FAR }
    }

    fn get_frustum_corners(&self, z_near: f32, z_far: f32) -> [Vec3A; 8] {
        let inverse = self.get_clip_from_view().inverse();
        let screen = [
            Vec2::new(1., -1.),
            Vec2::ONE,
            Vec2::new(-1., 1.),
            Vec2::NEG_ONE,
        ];
        std::array::from_fn(|i| {
            let distance = if i < 4 { z_near.abs() } else { z_far.abs() };
            let far = self.far();
            let z = FAR_NEAR / (far - FAR_NEAR) * (far / distance - 1.);
            inverse.project_point3(screen[i % 4].extend(z)).into()
        })
    }

    fn compute_frustum(&self, camera_transform: &GlobalTransform) -> Frustum {
        // The camera's local -Z is not the far face's depth axis.
        let clip_from_world = self.get_clip_from_view() * camera_transform.affine().inverse();
        Frustum(ViewFrustum::from_clip_from_world(&clip_from_world))
    }
}

#[expect(clippy::too_many_arguments)] // Separate face, pipeline and render-target access.
fn pack_face(
    view: ViewQuery<(&Face, &ViewTarget, &ExtractedView, Option<&RenderVisibleEntities>)>,
    producer: Res<Producer>,
    images: Res<RenderAssets<GpuImage>>,
    mut ctx: RenderContext,
    mut written: ResMut<WrittenFaces>,
    mut headings: ResMut<FarHeadings>,
    mut reported_format: Local<bool>,
    transparent: Res<ViewSortedRenderPhases<Transparent3d>>,
    pipelines: Res<PipelineCache>,
    writers: WriterBindings,
) {
    let (face, target, extracted, visible) = view.into_inner();
    if face.near {
        return;
    }
    let source = target.main_texture();
    if source.format() != FORMAT || !source.usage().contains(TextureUsages::COPY_SRC) {
        if !*reported_format {
            *reported_format = true;
            eprintln!("vehicle_packed_far unsupported: expected non-sRGB RGBA8 view attachments");
        }
        return;
    }
    if producer.ordinary
        && !transparent.get(&extracted.retained_view_entity).is_some_and(|phase| {
            !phase.items.is_empty()
                && phase.items.values().all(|item| pipelines.get_render_pipeline(item.pipeline).is_some())
                && (!producer.strict_writers || visible.is_some_and(|visible| writers.phase_ready(phase, visible)))
        })
    {
        return;
    }
    let heading = face.heading;
    let face = face.index;
    let Some(array) = images.get(&producer.array) else {
        return;
    };
    let mut destination = array.texture.as_image_copy();
    destination.origin.z = face as u32;
    ctx.command_encoder().copy_texture_to_texture(
        source.as_image_copy(),
        destination,
        Extent3d {
            width: producer.size,
            height: producer.size,
            depth_or_array_layers: 1,
        },
    );
    written.0 |= 1 << face;
    headings.0[face] = heading;
}

#[expect(clippy::too_many_arguments)] // Separate face, pipeline and render-target access.
fn capture_pair(
    view: ViewQuery<&Face, With<ViewTarget>>,
    producer: Res<Producer>,
    images: Res<RenderAssets<GpuImage>>,
    copy: Res<copy::CopyPipeline>,
    gpu: (Res<PipelineCache>, Res<RenderQueue>),
    mut ctx: RenderContext,
    mut written: ResMut<WrittenFaces>,
    mut capture: ResMut<Capture>,
    headings: Res<FarHeadings>,
) {
    let face = view.into_inner();
    let live = producer.near_cube.is_some();
    // Sliced, the far faces of a round gather over several frames and each
    // complete round replaces the backgrounds. With the scenery face on its
    // own cadence, every far draw refilters once all five exist.
    let written_all = if producer.far_independent {
        written.0 & SKY_MASK == SKY_MASK
    } else {
        written.0 == SKY_MASK
    };
    if face.near || (!live && capture.done) || (capture.active && !producer.sliced) || !written_all {
        return;
    }
    let complete = producer.copies.load(Ordering::Relaxed) + 1;
    if live || Some(complete) == producer.after {
        let (Some(far), Some(pair)) = (images.get(&producer.array), images.get(&producer.pair))
        else {
            return;
        };
        let heading = face.heading;
        // Each far face is read with the heading it was drawn with; the
        // scenery face's heading chooses the face.
        let mut face_headings = if producer.far_independent { headings.0 } else { [heading; 6] };
        face_headings[DOWN] = face_headings[FAR_GEOMETRY_FACE];
        if !copy.capture(
            (&gpu.0, &gpu.1),
            &mut ctx,
            (far, pair),
            (face_headings, producer.size),
        ) {
            return;
        }
        capture.active = true;
        if producer.sliced && !producer.far_independent {
            written.0 = 0;
        }
        if producer.compose
            && let Some(near) = producer.near_cube.as_ref().and_then(|near| images.get(near))
        {
            copy.compose(&gpu.0, &mut ctx, (pair, near), SKY_MASK);
        }
        if Some(complete) == producer.after {
            println!(
                "vehicle_packed_pair frame={complete} heading_bits={:08x},{:08x} near_copy_mask={SKY_MASK:06b}",
                heading.x.to_bits(),
                heading.y.to_bits(),
            );
        }
        return;
    }
    producer.copies.store(complete, Ordering::Release);
}

/// Initialize the actual near scene colour attachment before its depth pass.
/// The five copied backgrounds were already filtered once into the pair.
fn seed_near(
    view: ViewQuery<(&Face, &ViewTarget)>,
    producer: Res<Producer>,
    images: Res<RenderAssets<GpuImage>>,
    mut ctx: RenderContext,
    mut capture: ResMut<Capture>,
) {
    let (face, target) = view.into_inner();
    if !face.near || !capture.active {
        return;
    }
    let Some(pair) = images.get(&producer.pair) else {
        return;
    };
    let texture = target.main_texture();
    if texture.format() != FORMAT || !texture.usage().contains(TextureUsages::COPY_DST) {
        return;
    }
    let encoder = ctx.command_encoder();
    // Consume this view's initial colour clear and keep the attachment;
    // the stock scene passes subsequently load it. Depth has not been used.
    drop(encoder.begin_render_pass(&RenderPassDescriptor {
        label: Some("Packed vehicle near: clear before background"),
        color_attachments: &[Some(target.get_color_attachment())],
        ..default()
    }));
    if face.index != DOWN && producer.compose {
        // The background joins at publication (compose): keep the near
        // geometry alone, over a zero alpha no drawn texel has.
        drop(encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("Packed vehicle near: transparent seed"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: target.main_texture_view(),
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Default::default()),
                    store: StoreOp::Store,
                },
            })],
            ..default()
        }));
    } else if face.index != DOWN {
        let mut background = pair.texture.as_image_copy();
        background.origin.z = 6 + face.index as u32;
        encoder.copy_texture_to_texture(
            background,
            texture.as_image_copy(),
            face_extent(producer.size),
        );
    }
    capture.backgrounds |= 1 << face.index;
}

#[expect(clippy::too_many_arguments)] // Separate face, pipeline and render-target access.
fn capture_near(
    view: ViewQuery<(&Face, &ViewTarget, &ExtractedView, Option<&RenderVisibleEntities>)>,
    producer: Res<Producer>,
    images: Res<RenderAssets<GpuImage>>,
    mut ctx: RenderContext,
    mut capture: ResMut<Capture>,
    transparent: Res<ViewSortedRenderPhases<Transparent3d>>,
    pipelines: Res<PipelineCache>,
    writers: WriterBindings,
    copy: Res<copy::CopyPipeline>,
) {
    let (face, target, extracted, visible) = view.into_inner();
    if !face.near || !capture.active || capture.backgrounds & (1 << face.index) == 0 {
        return;
    }
    let source = target.main_texture();
    if producer.ordinary
        && transparent.get(&extracted.retained_view_entity).is_none_or(|phase| {
            phase.items.values().any(|item| pipelines.get_render_pipeline(item.pipeline).is_none())
                || (producer.strict_writers && visible.is_none_or(|visible| !writers.phase_ready(phase, visible)))
        })
    {
        return;
    }
    if let Some(current) = &producer.current_frame {
        if !capture.validity_reset
            || source.format() != FORMAT
            || !source.usage().contains(TextureUsages::COPY_SRC)
        {
            return;
        }
        // Drop the final face at the usual readiness/copy boundary, after one
        // unforced frame with bindings. Do not retry on a subsequent frame.
        if current.missing_face_frame.is_some()
            && current.missing_face_frame == capture.witness_frame
            && face.index == 5
            && capture.final_faces == (ALL_FACES & !(1 << 5))
            && producer.published.load(Ordering::Acquire)
        {
            println!("vehicle_packed_current_frame injected_missing_face=5 frame={}", capture.witness_frame.unwrap());
            return;
        }
    }
    let Some(pair) = images.get(&producer.pair) else {
        return;
    };
    let mut final_face = pair.texture.as_image_copy();
    final_face.origin.z = 12 + face.index as u32;
    ctx.command_encoder().copy_texture_to_texture(
        source.as_image_copy(),
        final_face,
        face_extent(producer.size),
    );
    // Sliced, each face reaches the sampled cube as it is drawn; the rest
    // keep their last image.
    if producer.compose
        && face.index != DOWN
        && let Some(near) = producer.near_cube.as_ref().and_then(|near| images.get(near))
    {
        copy.compose(&pipelines, &mut ctx, (pair, near), 1 << face.index);
    } else if producer.sliced
        && let Some(near) = producer.near_cube.as_ref().and_then(|near| images.get(near))
    {
        let mut layer = near.texture.as_image_copy();
        layer.origin.z = face.index as u32;
        ctx.command_encoder().copy_texture_to_texture(
            source.as_image_copy(),
            layer,
            face_extent(producer.size),
        );
    }
    capture.final_faces |= 1 << face.index;
    if capture.final_faces == ALL_FACES {
        let complete = producer.copies.load(Ordering::Relaxed) + 1;
        let validity = if let Some(current) = &producer.current_frame {
            let Some(textures) = current.images(&images) else { return };
            Some(textures)
        } else {
            None
        };
        let snapshot = if Some(complete) == producer.after && let Some(snapshot) = &producer.snapshot {
            let Some(snapshot) = images.get(snapshot) else { return };
            Some(snapshot)
        } else {
            None
        };
        let encoder = ctx.command_encoder();
        if let Some(near) = &producer.near_cube
            && !producer.sliced
        {
            let Some(near) = images.get(near) else { return };
            let mut final_layers = pair.texture.as_image_copy();
            final_layers.origin.z = 12;
            encoder.copy_texture_to_texture(
                final_layers,
                near.texture.as_image_copy(),
                Extent3d { depth_or_array_layers: 6, ..face_extent(producer.size) },
            );
            if let Some((values, validity)) = validity {
                let mut one = values.texture.as_image_copy();
                one.origin.x = 1;
                encoder.copy_texture_to_texture(one, validity.texture.as_image_copy(), face_extent(1));
            }
        }
        if Some(complete) == producer.after {
            if let Some(snapshot) = snapshot {
                encoder.copy_texture_to_texture(
                    pair.texture.as_image_copy(),
                    snapshot.texture.as_image_copy(),
                    Extent3d { depth_or_array_layers: 18, ..face_extent(producer.size) },
                );
            }
            capture.done = true;
        }
        if producer.near_cube.is_some() && complete == 1 {
            println!("vehicle_packed_receiver publication=before-main-scene face_mask={ALL_FACES:06b} sliced={}", producer.sliced);
        }
        capture.published = true;
        if producer.sliced {
            capture.final_faces = 0;
        }
        producer.copies.store(complete, Ordering::Release);
    }
}

fn face_extent(size: u32) -> Extent3d {
    Extent3d {
        width: size,
        height: size,
        depth_or_array_layers: 1,
    }
}

fn reset_faces(producer: Res<Producer>, mut written: ResMut<WrittenFaces>, mut capture: ResMut<Capture>) {
    if let Some(frame) = capture.witness_frame
        && let Some(missing) = producer.current_frame.as_ref().and_then(|current| current.missing_face_frame)
        && frame.abs_diff(missing) <= 1
    {
        println!(
            "vehicle_packed_current_frame frame={frame} reset_encoded={} final_faces={:06b} stamp_encoded={}",
            capture.validity_reset, capture.final_faces, capture.published
        );
    }
    producer.published.store(capture.published, Ordering::Release);
    capture.backgrounds = 0;
    if producer.sliced {
        return;
    }
    written.0 = 0;
    capture.active = false;
    capture.final_faces = 0;
    capture.published = false;
}

fn request_dump(mut commands: Commands, producer: Res<Producer>, mut requested: Local<bool>) {
    if !*requested && producer.after.is_some_and(|after| producer.copies.load(Ordering::Acquire) >= after) {
        *requested = true;
        let snapshot = producer.snapshot.as_ref().unwrap_or(&producer.pair);
        commands
            .spawn(Readback::texture(snapshot.clone()))
            .observe(write_dump);
    }
}

fn write_dump(event: On<ReadbackComplete>, mut commands: Commands, producer: Res<Producer>) {
    commands.entity(event.entity).despawn();
    let bytes_per_face = (producer.size * producer.size * 4) as usize;
    if event.data.len() != 18 * bytes_per_face {
        eprintln!(
            "vehicle_packed_far readback unexpected bytes={}",
            event.data.len()
        );
        return;
    }
    if !event.data[DOWN * bytes_per_face..(DOWN + 1) * bytes_per_face]
        .as_chunks::<4>()
        .0
        .iter()
        .all(|&pixel| pixel == CLEAR_RGBA)
    {
        eprintln!("vehicle_packed_far readback invalid far downward clear");
        return;
    }
    if event
        .data
        .iter()
        .skip(3)
        .step_by(4)
        .any(|&alpha| alpha < 64)
    {
        eprintln!("vehicle_packed_pair readback differs from archived alpha floor (64)");
    }
    let directory = crate::settings::data_dir().join("graphics");
    let path = directory.join(format!(
        "vehicle-packed-far-near-background-final-{}.rgba",
        producer.size
    ));
    match std::fs::create_dir_all(&directory).and_then(|()| std::fs::write(&path, &event.data)) {
        Ok(()) => println!(
            "vehicle_packed_pair dump={} size={} layers=18",
            path.display(),
            producer.size
        ),
        Err(error) => eprintln!("vehicle_packed_far dump failed: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_view_face_looks_from_the_car_toward_the_camera() {
        // Chase camera 6 m behind and 2 m above, along each horizontal axis.
        let up = Vec3::Y * 2.;
        assert_eq!(view_face(Vec3::X * 6. + up), Some(0));
        assert_eq!(view_face(Vec3::NEG_X * 6. + up), Some(1));
        assert_eq!(view_face(Vec3::NEG_Z * 6. + up), Some(4));
        assert_eq!(view_face(Vec3::Z * 6. + up), Some(5));
        // A camera above the bonnet sees the up face reflected.
        assert_eq!(view_face(Vec3::new(0.3, 1.5, 0.2)), Some(2));
        // In the cockpit there is none.
        assert_eq!(view_face(Vec3::new(0.1, 0.2, 0.)), None);
    }

    #[test]
    fn projection_inverts_the_near_copy_on_native_integer_centres() {
        for heading in [
            Vec2::X,
            Vec2::Y,
            Vec2::new(-3., -4.).normalize(),
            Vec2::new(0.20287412, 0.97920483).normalize(),
        ] {
            let (c, s) = (heading.x, heading.y);
            for face in SKY_FACES {
                let projector = Projector {
                    face,
                    heading,
                    size: Vec2::splat(256.),
                    near: false,
                };
                let (right, up, forward) = projector.basis();
                for pixel in [Vec2::ZERO, Vec2::new(73., 249.), Vec2::splat(255.)] {
                    let xy = (2. * pixel / projector.size - Vec2::ONE) * Vec2::new(1., -1.);
                    let q = forward + right * xy.x + up * xy.y;
                    let d = q.z / 1.5;
                    let ray = Vec3::new(-c * q.x - s * d, q.y, -s * q.x + c * d);
                    for (distance, expected_z) in [(FAR_NEAR, 1.), (FAR, 0.)] {
                        let ndc = projector
                            .get_clip_from_view()
                            .project_point3(ray * distance);
                        let screen =
                            (ndc.truncate() * Vec2::new(1., -1.) + Vec2::ONE) * projector.size / 2.;
                        assert!(
                            screen.distance(pixel + Vec2::splat(0.5)) < 0.0001,
                            "{face} {screen:?}"
                        );
                        assert!((ndc.z - expected_z).abs() < 0.00001);
                    }
                }
            }
        }
    }
}
