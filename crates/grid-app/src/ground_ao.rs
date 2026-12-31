//! Authored vehicle AO volumes sampled by the source road material.
pub(crate) mod fade;
#[path = "screen_ao_pass.rs"]
mod screen;
use bevy::{
    camera::MainPassResolutionOverride, core_pipeline::prepass::DepthPrepass, image::ImageSampler,
};

use bevy::{
    asset::RenderAssetUsages,
    math::{DMat4, DVec2, DVec3, DVec4},
    prelude::*,
    render::{
        render_resource::{
            Extent3d, ShaderType, TextureDimension, TextureFormat, TextureViewDescriptor,
            TextureViewDimension,
        },
        storage::ShaderBuffer,
    },
};
use grid_formats::{pssg, scene, texture};
use grid_tools::{environment::Environment, route::Route};
use std::{error::Error, path::Path};

const ATLAS_SIZE: u32 = 128;
const MAX_CARS: usize = 20;
pub(crate) const BUFFER_BYTES: usize = MAX_CARS * 96 + 16 + 2 * STRIPS * 4;
/// Strips along x and along z in which `Volumes` lists its cars.
const STRIPS: usize = 32;
/// Metres a car reaches further into the strips than its box, far above the
/// rounding of the shader's 32-bit positions.
const STRIP_MARGIN: f64 = 0.1;
const HALF_HEIGHT: f32 = 0.7;

pub(crate) fn enabled() -> bool {
    crate::dev::var("GRID_SOURCE_ROAD_DYNAMIC_AO").as_deref() != Ok("off")
}

#[derive(Clone, Copy)]
struct Shape {
    placement: Mat4,
    min: Vec3,
    max: Vec3,
    layer: u32,
    fade_ts: Option<Vec4>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
struct Volume {
    u: Vec4,
    v: Vec4,
    height: Vec4,
    // Texture layer and strength. A zero strength skips absent volumes.
    controls: Vec4,
    fade_ts: Vec4,
    fade_bytes: UVec4,
}

#[derive(Clone, Debug, Default, PartialEq, ShaderType)]
struct Volumes {
    entries: [Volume; MAX_CARS],
    /// x and z where strip 0 starts, and strips per metre in x and z.
    strips: Vec4,
    /// A bit per car that reaches into the strip along x, and along z. A road
    /// pixel tests only the cars in both of its strips, mostly none.
    columns: [UVec4; STRIPS / 4],
    rows: [UVec4; STRIPS / 4],
}

impl Volume {
    /// The least and greatest x and z of its box, `STRIP_MARGIN` wider.
    fn footprint(&self) -> Option<[DVec2; 2]> {
        let world = DMat4::from_cols(self.u.as_dvec4(), self.v.as_dvec4(), self.height.as_dvec4(), DVec4::W)
            .transpose()
            .inverse();
        let corners = (0..8u32).map(|i| {
            let unit = |bit: u32| f64::from(i >> bit & 1);
            world.transform_point3(DVec3::new(unit(0), unit(1), unit(2))).xz()
        });
        let (min, max) = corners.fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(min, max), p| (min.min(p), max.max(p)));
        (self.controls.y > 0. && min.is_finite() && max.is_finite())
            .then(|| [min - STRIP_MARGIN, max + STRIP_MARGIN])
    }
}

impl Volumes {
    /// Lists the cars of `entries` in the strips.
    fn sort_into_strips(&mut self) {
        let cars: Vec<_> = (0..MAX_CARS).filter_map(|i| Some((i, self.entries[i].footprint()?))).collect();
        self.strips = Vec4::ZERO;
        self.columns = default();
        self.rows = default();
        let Some(min) = cars.iter().map(|(_, [min, _])| *min).reduce(DVec2::min) else { return };
        let max = cars.iter().map(|(_, [_, max])| *max).fold(min, DVec2::max);
        let start = (min - STRIP_MARGIN).as_vec2();
        let per_metre = (STRIPS as f64 / (max - min + 2. * STRIP_MARGIN)).as_vec2();
        self.strips = start.extend(per_metre.x).extend(per_metre.y);
        for (car, [min, max]) in cars {
            let strip = |p: DVec2| ((p - start.as_dvec2()) * per_metre.as_dvec2())
                .floor().clamp(DVec2::ZERO, DVec2::splat(STRIPS as f64 - 1.)).as_uvec2();
            let (first, last) = (strip(min), strip(max));
            for (masks, axis) in [(&mut self.columns, 0), (&mut self.rows, 1)] {
                for at in first[axis]..=last[axis] {
                    masks[at as usize / 4][at as usize % 4] |= 1 << car;
                }
            }
        }
    }
}

impl Shape {
    fn fade_transform(self, bounds: scene::AuthoredBounds) -> Option<Vec4> {
        let corners = bounds.corners();
        let inverse = self.placement.inverse();
        let uv = |p: [f32; 3]| {
            let local = inverse.transform_point3(Vec3::from_array(p));
            ((self.max.xz() - local.xz()) / (self.max.xz() - self.min.xz())).to_array()
        };
        fade::transform(uv(corners[0]), uv(corners[7])).map(Vec4::from_array)
    }

    fn for_pose(self, pose: Mat4, strength: f32, wheel_fade: u32) -> Volume {
        let inverse = (pose * self.placement).inverse();
        Volume {
            // Both atlas axes run from the positive model edge to the negative.
            u: (Vec4::W * self.max.x - inverse.row(0)) / (self.max.x - self.min.x),
            v: (Vec4::W * self.max.z - inverse.row(2)) / (self.max.z - self.min.z),
            height: Vec4::W * 0.5 - inverse.row(1) / (2.0 * HALF_HEIGHT),
            controls: Vec4::new(self.layer as f32, strength, 0.0, 0.0),
            fade_ts: self.fade_ts.unwrap_or_default(),
            fade_bytes: UVec4::new(self.fade_ts.map_or(u32::MAX, |_| wheel_fade), 0, 0, 0),
        }
    }
}

#[derive(Resource)]
pub(crate) struct GroundAo {
    pub(crate) atlas: Handle<Image>,
    pub(crate) buffer: Handle<ShaderBuffer>,
    shapes: Vec<Option<Shape>>,
    strength: f32,
    last: Volumes,
}

impl GroundAo {
    /// The first car's volume where it was placed: the texture, the rows u, v
    /// and height, and its layer and strength. For scenes where it stays there.
    pub(crate) fn parked(&self) -> Option<(Handle<Image>, [Vec4; 3], [f32; 2])> {
        let volume = &self.last.entries[0];
        (volume.controls.y > 0.)
            .then(|| (self.atlas.clone(), [volume.u, volume.v, volume.height], [volume.controls.x, volume.controls.y]))
    }
}

#[derive(Resource)]
pub(crate) struct ScreenMask {
    pub(crate) image: Handle<Image>,
    pub(crate) road: bool,
    pub(crate) marking: bool,
}

/// Half-size vehicle contact shared by authored roads, infields and markings.
pub(crate) fn install_mask(app: &mut App) -> Result<(), Box<dyn Error>> {
    if !app.world().contains_resource::<GroundAo>() || app.world().contains_resource::<ScreenMask>()
    {
        return Ok(());
    }
    let (road, marking) = match crate::dev::var("GRID_DIAGNOSTIC_SOURCE_SCREEN_AO").as_deref() {
        Ok("neutral") => (false, false),
        Ok("asphalt") => (true, false),
        Ok("marking") => (false, true),
        Ok("both") | Err(_) => (true, true),
        Ok("off") => return Ok(()),
        Ok(_) => return Err("unsupported screen AO receiver selection".into()),
    };
    let image = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(screen::white_mask(UVec2::ONE));
    app.insert_resource(ScreenMask {
        image,
        road,
        marking,
    })
    .add_systems(PostUpdate, attach_screen_view.before(resize_screen_mask))
    .add_systems(
        PostUpdate,
        resize_screen_mask
            .in_set(crate::track_surface::wet_targets::Resize)
            .after(bevy::camera::CameraUpdateSystems),
    );
    screen::install(app);
    Ok(())
}

fn attach_screen_view(
    mut commands: Commands,
    viewers: Query<Entity, With<crate::ViewerCamera>>,
    attached: Query<Entity, With<screen::ScreenAoView>>,
    mask: Res<ScreenMask>,
    ao: Res<GroundAo>,
) {
    let viewer = viewers.single().ok();
    for previous in &attached {
        if Some(previous) != viewer {
            commands.entity(previous).remove::<screen::ScreenAoView>();
        }
    }
    if let Some(viewer) = viewer.filter(|&v| !attached.contains(v)) {
        commands.entity(viewer).insert((
            DepthPrepass,
            screen::ScreenAoView {
                mask: mask.image.clone(),
                atlas: ao.atlas.clone(),
                volumes: ao.buffer.clone(),
            },
        ));
    }
}

fn resize_screen_mask(
    viewers: Query<(&Camera, Option<&MainPassResolutionOverride>), With<crate::ViewerCamera>>,
    mask: Res<ScreenMask>,
    mut images: ResMut<Assets<Image>>,
) {
    let Ok((camera, resolution)) = viewers.single() else {
        return;
    };
    let Some(extent) = resolution
        .map(|size| size.0)
        .or_else(|| camera.physical_viewport_size())
    else {
        return;
    };
    if images
        .get(&mask.image)
        .is_some_and(|image| image.size() != screen::mask_size(extent))
        && let Some(mut image) = images.get_mut(&mask.image)
    {
        *image = screen::white_mask(extent);
    }
}

fn read_shape(path: &Path, layer: u32) -> Result<(Shape, Vec<u8>), Box<dyn Error>> {
    let data = grid_formats::game_fs::read(path)?;
    let tree = pssg::read_tree(&data)?;
    let root = (0..tree.nodes.len())
        .find(|&node| {
            tree.name(node) == b"ROOTNODE" && tree.string(node, b"id").ok() == Some(b"box")
        })
        .ok_or("vehicle AO box is missing")?;
    let bound = tree.nodes[root]
        .children
        .iter()
        .copied()
        .find(|&node| tree.name(node) == b"BOUNDINGBOX")
        .and_then(|node| tree.nodes[node].data)
        .filter(|data| data.len() == 24)
        .ok_or("vehicle AO box bounds are invalid")?;
    let mut values = bound
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(f32::from_be_bytes);
    let min = Vec3::from_array(std::array::from_fn(|_| values.next().unwrap()));
    let max = Vec3::from_array(std::array::from_fn(|_| values.next().unwrap()));
    if !min.is_finite() || !max.is_finite() || max.x <= min.x || max.z <= min.z {
        return Err("vehicle AO box has no horizontal extent".into());
    }
    let placement = Mat4::from_cols_array(&scene::matrix(&tree, root)?);
    if !placement.inverse().is_finite() {
        return Err("vehicle AO box transform is not invertible".into());
    }
    let textures = texture::read_textures(&tree)?;
    let [atlas] = textures.as_slice() else {
        return Err("vehicle AO package requires one texture".into());
    };
    if atlas.width != ATLAS_SIZE || atlas.height != ATLAS_SIZE {
        return Err("vehicle AO atlas has an unsupported size".into());
    }
    let rgba = super::texture_upload::decode_format_levels(
        atlas.base_blocks,
        atlas.width,
        atlas.height,
        1,
        atlas.format,
    )
    .ok_or("vehicle AO atlas pixels are invalid")?;
    let red = rgba.as_chunks::<4>().0.iter().map(|rgba| rgba[0]).collect();
    Ok((
        Shape {
            placement,
            min,
            max,
            layer,
            fade_ts: None,
        },
        red,
    ))
}

fn atlas_image(pixels: Vec<u8>, layers: u32) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            depth_or_array_layers: layers,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });
    image
}

/// The contact shadow of a car that comes into the garage later.
pub(crate) struct Contact {
    shape: Shape,
    pixels: Vec<u8>,
}

impl Contact {
    pub(crate) fn read(game_root: &Path, model: &super::CarModel) -> Result<Self, Box<dyn Error>> {
        let (shape, pixels) = read_shape(&game_root.join(model.file("_AO.pssg")), 0)?;
        Ok(Self { shape, pixels })
    }

    /// What [`GroundAo::parked`] gives, for the car placed at `place`.
    pub(crate) fn volume(self, world: &mut World, place: Mat4) -> Option<(Handle<Image>, [Vec4; 3], [f32; 2])> {
        let strength = world.get_resource::<GroundAo>()?.strength;
        let volume = self.shape.for_pose(place, strength, u32::MAX);
        let image = world.resource_mut::<Assets<Image>>().add(atlas_image(self.pixels, 1));
        Some((image, [volume.u, volume.v, volume.height], [volume.controls.x, volume.controls.y]))
    }
}

pub(crate) fn install(
    app: &mut App,
    game_root: &Path,
    route: &Route,
    field: &super::Field,
    lods: &[super::LowLod],
    player: Mat4,
) -> Result<(), Box<dyn Error>> {
    let environment = Environment::for_route(game_root, route)?;
    let strength = environment.lighting.scalar("dao_scale").unwrap_or(0.7);
    let mut atlas = Vec::new();
    let mut layers = 0;
    let models: Vec<_> = field
        .models
        .iter()
        .map(|model| {
            let path = game_root.join(model.file("_AO.pssg"));
            match read_shape(&path, layers) {
                Ok((shape, pixels)) => {
                    atlas.extend(pixels);
                    layers += 1;
                    Some(shape)
                }
                Err(error) => {
                    warn!("Vehicle AO unavailable for {}: {error}", model.stem());
                    None
                }
            }
        })
        .collect();
    if layers == 0 {
        return Ok(());
    }
    let low_bank = super::car_batch::enabled() && super::car_lod::setting().is_some();
    let shapes: Vec<_> = field
        .car_model
        .iter()
        .take(MAX_CARS)
        .enumerate()
        .map(|(slot, &index)| {
            let mut shape = models[index]?;
            // Match scene_setup's geometry bank. Never change the box as
            // distance selects a coarser level within that bank.
            shape.fade_ts = lods
                .get(index)
                .and_then(|lod| {
                    if slot != 0 && low_bank && !lod.parts.is_empty() {
                        lod.low_ao_bounds
                    } else {
                        lod.high_ao_bounds
                    }
                })
                .and_then(|bounds| shape.fade_transform(bounds));
            Some(shape)
        })
        .collect();
    let atlas = app.world_mut().resource_mut::<Assets<Image>>().add(atlas_image(atlas, layers));
    let player = app
        .world()
        .get_resource::<super::Driving>()
        .map_or(player, |driving| {
            player * super::model_offset(&driving.runtime)
        });
    let mut last = Volumes::default();
    if let Some(Some(shape)) = shapes.first() {
        last.entries[0] = shape.for_pose(player, strength, u32::MAX);
    }
    last.sort_into_strips();
    // One fixed array of vec4 rows, shared by the direct road storage
    // binding and the mask's uniform binding on smaller fragment layouts.
    let mut buffer = ShaderBuffer::from(last.clone());
    buffer.buffer_description.usage |= bevy::render::render_resource::BufferUsages::UNIFORM;
    let buffer = app
        .world_mut()
        .resource_mut::<Assets<ShaderBuffer>>()
        .add(buffer);
    println!(
        "source_vehicle_ao models={layers} cars={} strength={strength}",
        shapes.len()
    );
    app.insert_resource(GroundAo {
        atlas,
        buffer,
        shapes,
        strength,
        last,
    })
    .add_systems(PostUpdate, update);
    Ok(())
}

pub(crate) fn wheel_fade(runtime: &grid_tools::source_vehicle::Runtime) -> u32 {
    if runtime.deformation_enabled {
        fade::wheel_rows(&runtime.state.car.owner.vehicle)
    } else {
        u32::MAX
    }
}

fn update(
    mut ao: ResMut<GroundAo>,
    driving: Option<Res<super::Driving>>,
    replay: Option<Res<super::replay::Replay>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let Some(driving) = driving else {
        return;
    };
    let replay_frame = replay
        .as_ref()
        .and_then(|replay| replay.session.as_ref())
        .and_then(|session| session.shown.as_ref());
    let mut current = Volumes::default();
    for (slot, &shape) in ao.shapes.iter().enumerate() {
        let Some(shape) = shape else {
            continue;
        };
        let runtime = if slot == 0 {
            Some(&driving.runtime)
        } else {
            driving
                .opponents
                .as_ref()
                .and_then(|opponents| opponents.multi.cars.get(slot))
        };
        let Some(runtime) = runtime else {
            continue;
        };
        let (pose, rows) = if let Some(frame) = replay_frame {
            let Some(car) = frame.cars.get(slot) else {
                continue;
            };
            (
                car.drawn_pose(),
                car.deformation.as_ref().map_or(u32::MAX, |d| d.wheel_fade),
            )
        } else {
            let Some(sample) = driving.shown_sample(slot, wheel_fade(runtime)) else {
                continue;
            };
            sample
        };
        // The atlas is authored in the exterior model's frame. Runtime poses
        // are in the physical frame, whose origin can lie above the AO box.
        let model_pose = pose * super::model_offset(runtime);
        if model_pose.is_finite() {
            current.entries[slot] = shape.for_pose(model_pose, ao.strength, rows);
        }
    }
    current.sort_into_strips();
    if current != ao.last
        && let Some(mut buffer) = buffers.get_mut(&ao.buffer)
    {
        buffer.set_data(current.clone());
        ao.last = current;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_rows_follow_the_shown_interval_and_snap_on_a_cut() {
        let mut shown = crate::driving_state::ShownPoses {
            previous: vec![Mat4::IDENTITY.to_cols_array(); 2],
            previous_wheel_fade: vec![u32::MAX, 0x1234_5678],
            alpha: 0.5,
            ..default()
        };
        let now = Mat4::from_translation(Vec3::X);
        let (pose, rows) = shown.sample(1, now, 0);
        assert_eq!(pose.w_axis.x, 0.5);
        assert_eq!(rows, 0x1234_5678);
        let cut = Mat4::from_translation(Vec3::X * 100.);
        assert_eq!(shown.sample(1, cut, 0), (cut, 0));
        shown.corrections.resize(2, default());
        shown.corrections[1].previous = -Vec3::X * 0.25;
        let (pose, rows) = shown.sample(1, now, 0);
        assert_eq!(pose.w_axis.x, 0.375);
        assert_eq!(rows, 0x1234_5678);
        shown.alpha = 1.;
        assert_eq!(shown.sample(1, now, 0), (now, 0));
    }

    #[test]
    fn atlas_follows_the_car_and_missing_bounds_disable_only_the_fade() {
        let shape = Shape {
            placement: Mat4::from_translation(Vec3::new(0.35, 0.1, -0.5)),
            min: Vec3::new(-1.0, 0.0, -2.0),
            max: Vec3::new(1.0, 0.0, 2.0),
            layer: 3,
            fade_ts: None,
        };
        let pose =
            Mat4::from_rotation_translation(Quat::from_rotation_y(0.75), Vec3::new(9., 3., 1.));
        let volume = shape.for_pose(pose, 0.763, 0);
        for (corner, expected) in [(shape.min, 1.), (shape.max, 0.)] {
            let world = pose * shape.placement * corner.extend(1.);
            assert!((volume.u.dot(world) - expected).abs() < 1e-5);
            assert!((volume.v.dot(world) - expected).abs() < 1e-5);
        }
        assert_eq!(volume.controls.y, 0.763);
        assert_eq!(volume.fade_bytes.x, u32::MAX);
        assert_eq!(Volumes::min_size().get() as usize, BUFFER_BYTES);
        let mut volumes = Volumes::default();
        volumes.entries[0] = volume;
        volumes.entries[MAX_CARS - 1].fade_bytes.x = 0xD1934717;
        let uniform = crate::timeline_lighting::shared_uniform::uniform_bytes(&volumes);
        let storage = ShaderBuffer::from(volumes).data.unwrap();
        assert_eq!(uniform.len(), BUFFER_BYTES);
        assert_eq!(uniform, storage);
    }

    /// track_surface.wgsl's `vehicle_ao_cars`.
    fn cars_at(volumes: &Volumes, world: Vec4) -> u32 {
        let strips = volumes.strips;
        let cell = (world.xz() - strips.xy()) * strips.zw();
        if cell.cmplt(Vec2::ZERO).any() || cell.cmpge(Vec2::splat(STRIPS as f32)).any() {
            return 0;
        }
        let at = cell.as_uvec2();
        let mask = |masks: &[UVec4; STRIPS / 4], at: u32| masks[at as usize / 4][at as usize % 4];
        mask(&volumes.columns, at.x) & mask(&volumes.rows, at.y)
    }

    #[test]
    fn strips_never_miss_a_car_that_holds_the_point() {
        let shape = Shape {
            placement: Mat4::from_translation(Vec3::new(0.05, 0.1, -0.2)),
            min: Vec3::new(-1.3, 0., -2.9),
            max: Vec3::new(1.3, 0., 2.9),
            layer: 0,
            fade_ts: None,
        };
        let mut state = 0x9e37_79b9_u32;
        let mut random = move |from: f32, to: f32| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            from + (to - from) * (state >> 8) as f32 / (1 << 24) as f32
        };
        // Cars, metres they are spread over, and their greatest tilt: a lone
        // car, a grid, a pile-up with cars on each other, a whole circuit.
        for (cars, spread, tilt) in [(1, 0., 0.1), (20, 80., 0.05), (20, 3., 3.1), (20, 2500., 0.3)] {
            for _ in 0..40 {
                let centre = Vec3::new(random(-1500., 1500.), random(-30., 60.), random(-1500., 1500.));
                let mut volumes = Volumes::default();
                let poses: Vec<_> = (0..cars).map(|_| Mat4::from_rotation_translation(
                    Quat::from_euler(EulerRot::YXZ, random(-3.1, 3.1), random(-tilt, tilt), random(-tilt, tilt)),
                    centre + Vec3::new(random(-spread, spread), random(-1., 1.), random(-spread, spread)),
                )).collect();
                for (entry, &pose) in volumes.entries.iter_mut().zip(&poses) {
                    *entry = shape.for_pose(pose, 0.8, u32::MAX);
                }
                volumes.sort_into_strips();
                for &pose in &poses {
                    for _ in 0..60 {
                        let local = Vec3::new(random(-1.6, 1.6), random(-0.9, 0.9), random(-3.4, 3.4));
                        let world = pose.transform_point3(local).extend(1.);
                        let listed = cars_at(&volumes, world);
                        for (car, volume) in volumes.entries.iter().enumerate().filter(|(_, v)| v.controls.y > 0.) {
                            let uvh = Vec3::new(volume.u.dot(world), volume.v.dot(world), volume.height.dot(world));
                            let inside = uvh.cmpge(Vec3::ZERO).all() && uvh.cmple(Vec3::ONE).all();
                            assert!(!inside || listed >> car & 1 == 1, "car {car} of {cars} missed at {world}");
                        }
                    }
                }
                let away = (centre + Vec3::X * (spread + 10.)).extend(1.);
                assert_eq!(cars_at(&volumes, away), 0);
            }
        }
        let mut empty = Volumes::default();
        empty.sort_into_strips();
        assert_eq!(cars_at(&empty, Vec4::W), 0);
    }
}
