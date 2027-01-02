//! Moving shadows of the cars from street lamps and headlight beams on night
//! routes (backlog row 660, docs/NIGHT_LIGHTS.md "Car shadows"). DRIG's own
//! addition: the original's lamps cast no shadow.
//!
//! The most important lamps with a car in their light get a tile of one
//! atlas; the tile holds the distance to the nearest car surface along the
//! lamp's axis. A whole car casts with its model's coarsest level, a damaged
//! one with the coarsest level that has its parts apart, without the parts it
//! has lost. The lamp's
//! texture record (`night_lights::extract_cookies`) carries the tile, its
//! crop and its strength, and `grid_lamp_shadow` in the lamps' common shader
//! reads them. The shadow quality gives the number of lamps ([`choose`]).
//! A night track without lamp data gets its lamps from its glowing posts
//! (places.rs). Their light is painted into the track's textures, so there the
//! shadow only darkens the ground (shade.rs).
mod levels;
pub(crate) mod places;
pub(crate) mod shade;

use bevy::{
    asset::{RenderAssetUsages, uuid_handle},
    core_pipeline::schedule::{Core3d, Core3dSystems},
    mesh::{Indices, VertexAttributeValues, VertexBufferLayout},
    platform::collections::HashMap,
    prelude::*,
    render::{
        Extract, ExtractSchedule, RenderApp, RenderStartup,
        diagnostic::RecordDiagnostics,
        render_asset::RenderAssets,
        render_resource::*,
        renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
        texture::GpuImage,
        view::ExtractedView,
    },
};
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

pub(crate) const ATLAS: Handle<Image> = uuid_handle!("3f1c64a5-0f6e-4a0b-9d38-9a7f0f5f5d11");
/// Its soft copy with mips (levels.rs).
pub(crate) const SOFT: Handle<Image> = uuid_handle!("5d1b7a0e-3c52-4f0b-9f41-7c1f0c8f6a93");
const SHADER: Handle<Shader> = uuid_handle!("8a3f0a5b-6d0e-4b0c-8a57-2f6f2a1c9e42");
/// Tiles in a row of the atlas, and the most lamps that cast at once.
const ROW: u32 = 4;
const MOST: usize = (ROW * ROW) as usize;
/// Texels along a tile's side.
const TILE: u32 = 512;
/// Nothing nearer to a lamp than this casts (m along its axis).
const NEAR: f32 = 0.1;
/// Mips of the soft atlas: its tiles go from 256 texels down to 8.
const LEVELS: u32 = 6;
/// The level in which a surface looks for cars around it; also the widest
/// half shadow.
const SEARCH: f32 = 4.5;
/// Beyond every caster.
const EMPTY: f64 = 65504.;
/// Seconds a shadow takes to appear or to go.
const FADE: f32 = 0.3;
/// A lamp gives its tile up only to one this much more important.
const KEEP: f32 = 1.2;
/// Least importance that earns a tile.
const LEAST: f32 = 0.01;
/// AUTHORED, for derived lamps: how much of the ground's painted light comes
/// from no lamp (right under one, that lamp gives 1), how many times its
/// height a lamp reaches, how far it spreads (sideways / down), the power of
/// its fall with height / distance, and the power that turns the remaining
/// light into the ground mask's display codes (a plain 1 / 2.2 is hard to see,
/// as many lamps light the same road), and the darkest the mask gets. A lamp
/// with a cookie spreads to 2, the edge of the original's rectangle.
/// `GRID_NIGHT_SHADE=rest,reach,spread,fall,codes,darkest` tries others.
const DERIVED: [f32; 6] = [0.2, 5., 5., 2., 2., 0.35];
const SPREAD: f32 = 2.;

fn derived() -> [f32; 6] {
    static TRY: OnceLock<[f32; 6]> = OnceLock::new();
    *TRY.get_or_init(|| {
        let set = crate::dev::var("GRID_NIGHT_SHADE").ok().and_then(|v| {
            let v: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            v.try_into().ok()
        });
        set.unwrap_or(DERIVED)
    })
}

/// AUTHORED: how wide (m) a headlamp and a street lamp shine. The half shadow
/// at a car's edge is this times (car to surface) / (lamp to car).
/// `GRID_NIGHT_SIZE=beam,lamp` tries others.
fn sizes() -> [f32; 2] {
    static TRY: OnceLock<[f32; 2]> = OnceLock::new();
    *TRY.get_or_init(|| {
        let set = crate::dev::var("GRID_NIGHT_SIZE").ok().and_then(|v| {
            let v: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            v.try_into().ok()
        });
        set.unwrap_or([0.2, 0.6])
    })
}

/// The atlas has been drawn once; before that no lamp may read it.
static DRAWN: AtomicBool = AtomicBool::new(false);

/// How many lamps may cast at once; 0 switches the shadows off.
pub(crate) fn lamps() -> usize {
    LAMPS.load(Ordering::Relaxed)
}

static LAMPS: AtomicUsize = AtomicUsize::new(0);

/// Sets [`lamps`] for the run, before anything loads. `quality` is the
/// player's own: a night track turns the sun's shadows off, not these.
/// `GRID_NIGHT_SHADOWS=0..16` overrides for tests.
pub(crate) fn choose(quality: crate::shadow_layout::Quality, enhanced: bool) {
    let phone = cfg!(target_os = "android") || crate::mobile::enabled();
    let own = if enhanced { quality.night_lamps(phone) } else { 0 };
    let forced = crate::dev::var("GRID_NIGHT_SHADOWS").ok().and_then(|v| v.trim().parse().ok());
    LAMPS.store(forced.unwrap_or(own).min(MOST), Ordering::Relaxed);
}

/// `grid_lamp_shadow` for the lamps' common shader.
pub(crate) fn receiver() -> String {
    if lamps() == 0 {
        return "\nfn grid_lamp_shadow(light_id: u32, position: vec3<f32>, gap: f32) -> f32 { return 1.0; }\n".into();
    }
    receiver_text()
}

fn receiver_text() -> String {
    let soft = include_str!("night_shadows/soft.wgsl")
        .replace("GRID_ATLAS", "view_bindings::clustered_decal_textures[atlas]")
        .replace("GRID_SOFT", "view_bindings::clustered_decal_textures[soft]")
        .replace("GRID_SAMPLER", "view_bindings::clustered_decal_sampler");
    let text = format!("#ifdef CLUSTERED_DECALS_ARE_USABLE\n{soft}#endif\n{}", include_str!("night_shadows_receiver.wgsl"));
    constants(&text)
}

fn constants(source: &str) -> String {
    let [beam, lamp] = sizes();
    source
        .replace("GRID_SHADOW_NEAR", &format!("{NEAR:?}"))
        .replace("GRID_SHADOW_SOFT_TILE", &format!("{}", TILE / 2))
        .replace("GRID_SHADOW_TILE", &format!("{TILE}"))
        .replace("GRID_SHADOW_ROW", &format!("{ROW}u"))
        .replace("GRID_SHADOW_SEARCH", &format!("{SEARCH:?}"))
        .replace("GRID_SHADOW_BEAM", &format!("{beam:?}"))
        .replace("GRID_SHADOW_LAMP", &format!("{lamp:?}"))
        .replace("GRID_SHADOW_EMPTY", &format!("{:?}", EMPTY / 2.))
}

/// Parts on joints of their own, and their indices.
pub(crate) type Joints = Vec<(String, std::ops::Range<u32>)>;
/// The indices of a damaged car that are still on it; none for a whole car.
type Kept = Option<Vec<std::ops::Range<u32>>>;
/// A model's first vertex and its indices in the buffers, if it casts.
type Place = Option<(i32, std::ops::Range<u32>)>;

/// A car model's caster: its coarsest level in the car's space.
struct Caster {
    points: Vec<[f32; 3]>,
    indices: Vec<u32>,
    low: Vec3,
    high: Vec3,
    /// Names and indices of parts that can come off; empty for a whole body.
    parts: Joints,
}

/// Whether a level draws parts on joints of their own.
pub(crate) fn separate(joints: &[(String, std::ops::Range<u32>)]) -> bool {
    let bodies = |j: &str| name(j) == "bonnet" || name(j).starts_with("door") || name(j).starts_with("bumper");
    joints.iter().any(|(j, _)| bodies(j))
}

/// `x0_bonnet` -> `bonnet`, as `damage_parts::Joint`.
pub(crate) fn name(joint: &str) -> &str {
    joint.split_once('_').map_or(joint, |(_, j)| j)
}

/// The wheel a part's name turns with.
pub(crate) fn wheel(part: &str) -> Option<usize> {
    crate::wheel_joint(part.as_bytes())
}

impl Caster {
    fn new(mesh: &Mesh, parts: &[(String, std::ops::Range<u32>)]) -> Option<Self> {
        let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
            return None;
        };
        let indices: Vec<u32> = match mesh.indices()? {
            Indices::U16(i) => i.iter().map(|&i| u32::from(i)).collect(),
            Indices::U32(i) => i.clone(),
        };
        let used = || indices.iter().filter_map(|&i| points.get(i as usize)).map(|p| Vec3::from_array(*p));
        let low = used().reduce(Vec3::min)?;
        let high = used().reduce(Vec3::max)?;
        let parts = parts.iter().map(|(joint, range)| (joint.clone(), range.clone())).collect();
        Some(Self { points: points.clone(), indices, low, high, parts })
    }

    fn corners(&self) -> [Vec3; 8] {
        std::array::from_fn(|i| {
            Vec3::new(
                if i & 1 == 0 { self.low.x } else { self.high.x },
                if i & 2 == 0 { self.low.y } else { self.high.y },
                if i & 4 == 0 { self.low.z } else { self.high.z },
            )
        })
    }
}

/// The race's casters: per car slot its model.
#[derive(Resource, Clone)]
pub(crate) struct Casters {
    /// Two per car model: the whole body, and the level with its parts apart.
    models: Arc<Vec<Option<Caster>>>,
    slots: Arc<Vec<usize>>,
}

impl Casters {
    pub(crate) fn cars(&self) -> usize {
        self.slots.len()
    }

    pub(crate) fn new<'a>(
        models: impl Iterator<Item = (Option<&'a Mesh>, Option<&'a (Mesh, Joints)>)>,
        slots: &[usize],
    ) -> Self {
        let models: Vec<_> = models
            .flat_map(|(body, apart)| {
                [body.and_then(|m| Caster::new(m, &[])), apart.and_then(|(m, joints)| Caster::new(m, joints))]
            })
            .collect();
        println!(
            "night_shadows lamps={} casters={} triangles={:?} (whole, apart)",
            lamps(),
            slots.len(),
            models.iter().map(|m| m.as_ref().map_or(0, |m| m.indices.len() / 3)).collect::<Vec<_>>(),
        );
        Self { models: Arc::new(models), slots: Arc::new(slots.to_vec()) }
    }
}

/// A lamp of this frame, as `night_lights::present` left it.
pub(crate) struct Lamp {
    pub entity: Entity,
    /// The car whose beam it is: it does not stand in its own light.
    pub owner: Option<usize>,
    pub transform: Transform,
    pub range: f32,
    pub weight: f32,
    /// Its light is part of the textures: the shadow darkens the ground.
    pub derived: bool,
}

/// A lamp of places.rs.
#[derive(Component)]
pub(crate) struct Derived {
    pub range: f32,
}

/// Whether lamps are derived here: the cars' lights are on, but the track has
/// neither night lights nor a time of day.
pub(crate) fn derives(root: &std::path::Path, route: &grid_tools::route::Route) -> bool {
    use grid_tools::{environment::Environment, time_of_day::Mode};
    lamps() > 0
        && Mode::for_route(root, route).is_ok_and(|m| m == Mode::None)
        && Environment::for_route(root, route).is_ok_and(|e| e.vehicle_lights())
}

/// The derived lamps shine straight down; a higher one reaches further.
pub(crate) fn spawn_lamps(commands: &mut Commands, lamps: &[Vec4]) {
    for lamp in lamps {
        commands.spawn((
            Name::new("derived street lamp"),
            Derived { range: (lamp.w * derived()[1]).clamp(8., 50.) },
            Transform::from_translation(lamp.truncate()).looking_to(Vec3::NEG_Y, Vec3::X),
        ));
    }
}

/// Lamp space of a point: q of `grid_night_term`.
fn lamp_from_world(transform: &Transform) -> Mat4 {
    Mat4::from_scale(Vec3::NEG_ONE) * transform.to_matrix().inverse()
}

/// The tile's window, in x/z and y/z of lamp space: low and high.
type Window = (Vec2, Vec2);

/// What car `corners` (lamp space) covers of the lamp's light, |x|, |y| < `spread` z,
/// and the distance along the axis at which it begins. None outside it.
fn cover(corners: &[Vec3; 8], range: f32, spread: f32) -> Option<(Window, f32)> {
    let first = corners.iter().map(|q| q.z).fold(f32::INFINITY, f32::min);
    let last = corners.iter().map(|q| q.z).fold(f32::NEG_INFINITY, f32::max);
    if last <= NEAR || first >= range {
        return None;
    }
    // A corner behind the near plane reaches the edge on its side.
    let at = |q: &Vec3| q.truncate() / q.z.max(NEAR);
    let low = corners.iter().map(at).reduce(Vec2::min)?.max(Vec2::splat(-spread));
    let high = corners.iter().map(at).reduce(Vec2::max)?.min(Vec2::splat(spread));
    (low.cmplt(high).all()).then_some(((low, high), first.max(NEAR)))
}

/// One lamp's share of the atlas.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Hold {
    tile: usize,
    strength: f32,
}

/// Which lamps hold a tile. `scores`: this frame's lamps with a car in their
/// light, by importance. A lamp out of the first `count` fades out before its
/// tile is free, a new one fades in.
fn step(holds: &mut HashMap<Entity, Hold>, scores: &[(Entity, f32)], count: usize, dt: f32) {
    let mut order: Vec<(Entity, f32)> = scores
        .iter()
        .map(|&(e, s)| (e, if holds.contains_key(&e) { s * KEEP } else { s }))
        .collect();
    order.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    order.truncate(count);
    let change = dt.max(0.) / FADE;
    holds.retain(|entity, hold| {
        let wanted = order.iter().any(|(e, _)| e == entity);
        // Without a car in its light the lamp has no shadow left to fade.
        if !scores.iter().any(|(e, _)| e == entity) {
            return false;
        }
        hold.strength = (hold.strength + if wanted { change } else { -change }).min(1.);
        wanted || hold.strength > 0.
    });
    for (entity, _) in order {
        if holds.contains_key(&entity) {
            continue;
        }
        let Some(tile) = (0..count).find(|t| holds.values().all(|h| h.tile != *t)) else {
            break;
        };
        holds.insert(entity, Hold { tile, strength: change.min(1.) });
    }
}

/// What the lamp's texture record carries.
#[derive(Clone, Copy)]
pub(crate) struct Tile {
    /// Low 16 bits of the record's tag: tile + 1, and the strength.
    pub code: u32,
    /// Centre and half size of the window.
    pub crop: Vec4,
}

#[derive(Clone)]
struct Draw {
    tile: usize,
    /// Index into [`Casters::models`], and the part of its indices to draw.
    model: usize,
    kept: Kept,
    rows: [Vec4; 3],
    crop: Vec4,
}

#[derive(Resource, Default)]
pub(crate) struct Shadows {
    holds: HashMap<Entity, Hold>,
    pub(crate) tiles: HashMap<Entity, Tile>,
    draws: Vec<Draw>,
    shades: Vec<shade::Shade>,
    reported: bool,
}

impl Casters {
    /// What car `slot` casts with: its caster, and the indices of a damaged
    /// car that are still on it.
    fn shape(&self, slot: usize, lost: &dyn Fn(usize, &str) -> bool) -> (usize, Kept) {
        let whole = 2 * self.slots.get(slot).copied().unwrap_or(0);
        let Some(Some(apart)) = self.models.get(whole + 1) else { return (whole, None) };
        let on = |joint: &str| !lost(slot, joint);
        if apart.parts.iter().all(|(joint, _)| on(joint)) {
            return (whole, None);
        }
        let mut kept: Vec<std::ops::Range<u32>> = Vec::new();
        for (_, range) in apart.parts.iter().filter(|(joint, _)| on(joint)) {
            match kept.last_mut() {
                Some(last) if last.end == range.start => last.end = range.end,
                _ => kept.push(range.clone()),
            }
        }
        (whole + 1, Some(kept))
    }
}

impl Shadows {
    /// Chooses this frame's lamps. `poses`: per slot where the car is drawn;
    /// `lost`: whether a car has lost the part on a joint.
    pub(crate) fn update(
        &mut self,
        casters: &Casters,
        lamps: &[Lamp],
        poses: &[Option<Mat4>],
        lost: &dyn Fn(usize, &str) -> bool,
        eye: Vec3,
        dt: f32,
    ) {
        let cars: Vec<_> = poses
            .iter()
            .enumerate()
            .filter_map(|(slot, pose)| {
                let caster = casters.models.get(2 * *casters.slots.get(slot)?)?.as_ref()?;
                Some((slot, (*pose)?, caster.corners(), pose.as_ref()?.w_axis.truncate()))
            })
            .collect();
        let mut found = Vec::new();
        for lamp in lamps {
            let world = lamp_from_world(&lamp.transform);
            let spread = if lamp.derived { derived()[2] } else { SPREAD };
            let mut window: Option<Window> = None;
            let mut score = 0_f32;
            let mut nearest = f32::INFINITY;
            let mut members = Vec::new();
            for (slot, pose, corners, centre) in &cars {
                if lamp.owner == Some(*slot)
                    || centre.distance_squared(lamp.transform.translation) > (lamp.range + 4.).powi(2)
                {
                    continue;
                }
                let q = world * *pose;
                let Some((w, first)) = cover(&corners.map(|c| q.transform_point3(c)), lamp.range, spread) else {
                    continue;
                };
                nearest = nearest.min(first);
                window = Some(window.map_or(w, |o| (o.0.min(w.0), o.1.max(w.1))));
                // The lamp's light at the car, less with the car's distance.
                let light = (1. - first / lamp.range).max(0.) * lamp.weight;
                score = score.max(light / (1. + (centre.distance(eye) / 30.).powi(2)));
                members.push((*slot, q));
            }
            if let Some(window) = window.filter(|_| score > LEAST) {
                // Room for the half shadow around the cars.
                let half = sizes()[usize::from(lamp.owner.is_none())] / 2. / nearest;
                found.push((lamp, score, (window.0 - half, window.1 + half), members));
            }
        }
        let scores: Vec<_> = found.iter().map(|f| (f.0.entity, f.1)).collect();
        step(&mut self.holds, &scores, self::lamps(), dt);
        self.tiles.clear();
        self.draws.clear();
        self.shades.clear();
        let mut shapes: HashMap<usize, (usize, Kept)> = HashMap::default();
        for (lamp, _, (low, high), members) in found {
            let Some(hold) = self.holds.get(&lamp.entity) else { continue };
            // Room for the soft edge at the window's border.
            let half = ((high - low) / 2. * 1.04).max(Vec2::splat(0.01));
            // Not too long a shape, as the half shadow is as wide either way.
            let half = half.max(Vec2::splat(half.max_element() / 2.));
            let crop = ((low + high) / 2.).extend(half.x).extend(half.y);
            if lamp.derived {
                let world = lamp_from_world(&lamp.transform);
                self.shades.push(shade::Shade {
                    rows: [world.row(0), world.row(1), world.row(2)],
                    crop,
                    controls: Vec4::new(hold.tile as f32, hold.strength.clamp(0., 1.), lamp.range, 0.),
                    look: Vec4::new(derived()[0], derived()[3], derived()[4], derived()[5]),
                });
            }
            self.tiles.insert(lamp.entity, Tile {
                code: ((hold.tile as u32 + 1) << 8) | (hold.strength.clamp(0., 1.) * 255.).round() as u32,
                crop,
            });
            self.draws.extend(members.into_iter().map(|(slot, q)| {
                let (model, kept) = shapes.entry(slot).or_insert_with(|| casters.shape(slot, lost)).clone();
                Draw { tile: hold.tile, model, kept, rows: [q.row(0), q.row(1), q.row(2)], crop }
            }));
        }
        if crate::dev::var("GRID_NIGHT_SHADOW_TRACE").is_ok() {
            let car = poses.first().copied().flatten().unwrap_or_default().w_axis.truncate();
            let mut near: Vec<f32> = lamps.iter().map(|l| l.transform.translation.distance(car)).collect();
            near.sort_by(f32::total_cmp);
            near.truncate(4);
            println!("night_shadow_trace car={car:.1} nearest={near:.1?} tiles={} draws={} strengths={:.2?}",
                self.tiles.len(), self.draws.len(), self.holds.values().map(|h| h.strength).collect::<Vec<_>>());
        }
        if !self.reported && !self.draws.is_empty() {
            self.reported = true;
            println!("night_shadows first lamps={} casters={}", self.tiles.len(), self.draws.len());
        }
    }

    /// The tile of a lamp, once the atlas has been drawn.
    pub(crate) fn tile(&self, lamp: Entity) -> Option<Tile> {
        DRAWN.load(Ordering::Relaxed).then(|| self.tiles.get(&lamp).copied())?
    }
}

pub(crate) fn add_shaders(app: &mut App) {
    let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
    shaders
        .insert(
            SHADER.id(),
            Shader::from_wgsl(constants(include_str!("night_shadows.wgsl")), "grid_night_shadows.wgsl"),
        )
        .expect("UUID shader asset");
    levels::add_shader(&mut shaders);
    shade::add_shader(&mut shaders);
}

pub(crate) fn install(app: &mut App) {
    if lamps() == 0 || app.get_sub_app(RenderApp).is_none() {
        return;
    }
    let mut atlas = Image::new_uninit(
        Extent3d { width: ROW * TILE, height: ROW * TILE, depth_or_array_layers: 1 },
        TextureDimension::D2,
        TextureFormat::R16Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    atlas.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT;
    let world = app.world_mut();
    let mut soft = Image::new_uninit(
        Extent3d { width: ROW * TILE / 2, height: ROW * TILE / 2, depth_or_array_layers: 1 },
        TextureDimension::D2,
        TextureFormat::Rgba16Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    soft.texture_descriptor.usage = atlas.texture_descriptor.usage;
    soft.texture_descriptor.mip_level_count = LEVELS;
    soft.sampler = bevy::image::ImageSampler::linear();
    let mut images = world.resource_mut::<Assets<Image>>();
    images.insert(ATLAS.id(), atlas).expect("UUID image asset");
    images.insert(SOFT.id(), soft).expect("UUID image asset");
    add_shaders(app);
    app.init_resource::<Shadows>();
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render
            .init_resource::<Frame>()
            .add_systems(ExtractSchedule, extract)
            .add_systems(RenderStartup, (prepare, levels::prepare, shade::prepare))
            .add_systems(Core3d, draw.before(Core3dSystems::Prepass));
    }
}

/// The frame's work in the render world.
#[derive(Resource, Default)]
pub(crate) struct Frame {
    casters: Option<Casters>,
    draws: Vec<Draw>,
    shades: Vec<shade::Shade>,
    viewer: Option<Entity>,
}

fn extract(
    shadows: Extract<Option<Res<Shadows>>>,
    casters: Extract<Option<Res<Casters>>>,
    viewer: Extract<Query<Entity, With<crate::ViewerCamera>>>,
    mut frame: ResMut<Frame>,
) {
    frame.draws.clear();
    frame.shades.clear();
    frame.viewer = viewer.single().ok();
    if let Some(shadows) = shadows.as_ref() {
        frame.draws.extend(shadows.draws.iter().cloned());
        frame.shades.extend(&shadows.shades);
    }
    if frame.casters.is_none() {
        frame.casters = casters.as_ref().map(|c| Casters::clone(c));
    }
}

#[derive(Resource)]
struct Pipeline(CachedRenderPipelineId);

fn prepare(mut commands: Commands, cache: Res<PipelineCache>) {
    let attribute = |shader_location, offset, format| VertexAttribute { format, offset, shader_location };
    let min = BlendComponent {
        src_factor: BlendFactor::One,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Min,
    };
    commands.insert_resource(Pipeline(cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("night car shadows".into()),
        vertex: VertexState {
            shader: SHADER,
            entry_point: Some("vertex".into()),
            buffers: vec![
                VertexBufferLayout {
                    array_stride: 12,
                    step_mode: VertexStepMode::Vertex,
                    attributes: vec![attribute(0, 0, VertexFormat::Float32x3)],
                },
                VertexBufferLayout {
                    array_stride: 64,
                    step_mode: VertexStepMode::Instance,
                    attributes: (0..4).map(|i| attribute(i + 1, u64::from(i) * 16, VertexFormat::Float32x4)).collect(),
                },
            ],
            ..default()
        },
        fragment: Some(FragmentState {
            shader: SHADER,
            entry_point: Some("fragment".into()),
            targets: vec![Some(ColorTargetState {
                format: TextureFormat::R16Float,
                blend: Some(BlendState { color: min, alpha: min }),
                write_mask: ColorWrites::ALL,
            })],
            ..default()
        }),
        ..default()
    })));
}

/// The models' vertices and indices, once per race, and the frame's cars.
#[derive(Default)]
struct Buffers {
    models: Option<(Buffer, Buffer, Vec<Place>)>,
    instances: Option<Buffer>,
    bytes: Vec<u8>,
}

fn bytes<'a>(values: impl Iterator<Item = &'a f32>, out: &mut Vec<u8>) {
    out.extend(values.flat_map(|v| v.to_ne_bytes()));
}

#[allow(clippy::too_many_arguments)]
fn draw(
    view: ViewQuery<&ExtractedView>,
    frame: Res<Frame>,
    pipeline: Option<Res<Pipeline>>,
    cache: Res<PipelineCache>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    (mut buffers, mut soft): (Local<Buffers>, Local<levels::Groups>),
    levels: Option<Res<levels::Pipelines>>,
    mut context: RenderContext,
) {
    let retained = view.into_inner().retained_view_entity;
    if frame.viewer.is_none_or(|v| retained.main_entity.id() != v)
        || retained.auxiliary_entity.id() != Entity::PLACEHOLDER
        || retained.subview_index != 0
        || (frame.draws.is_empty() && DRAWN.load(Ordering::Relaxed))
    {
        return;
    }
    let (Some(casters), Some(atlas)) = (&frame.casters, images.get(ATLAS.id())) else { return };
    let Some(pipeline) = pipeline.and_then(|p| cache.get_render_pipeline(p.0)) else { return };
    let Buffers { models, instances, bytes: scratch } = &mut *buffers;
    let (vertices, indices, ranges) = models.get_or_insert_with(|| {
        let (mut v, mut i, mut ranges) = (Vec::new(), Vec::new(), Vec::new());
        let mut points = 0;
        for model in casters.models.iter() {
            ranges.push(model.as_ref().map(|m| {
                let first = (i.len() / 4) as u32;
                bytes(m.points.iter().flatten(), &mut v);
                i.extend(m.indices.iter().flat_map(|x| x.to_ne_bytes()));
                let base = points;
                points += m.points.len() as i32;
                (base, first..first + m.indices.len() as u32)
            }));
        }
        let buffer = |label, contents: &[u8], usage| {
            device.create_buffer_with_data(&BufferInitDescriptor { label: Some(label), contents, usage })
        };
        (
            buffer("night shadow casters", &v, BufferUsages::VERTEX),
            buffer("night shadow caster indices", &i, BufferUsages::INDEX),
            ranges,
        )
    });
    scratch.clear();
    for d in &frame.draws {
        for row in d.rows.iter().chain([&d.crop]) {
            bytes(row.as_ref().iter(), scratch);
        }
    }
    if !scratch.is_empty() {
        if instances.as_ref().is_none_or(|b| b.size() < scratch.len() as u64) {
            *instances = Some(device.create_buffer(&BufferDescriptor {
                label: Some("night shadow cars"),
                size: (scratch.len() as u64).next_power_of_two(),
                usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if let Some(buffer) = instances {
            queue.write_buffer(buffer, 0, scratch);
        }
    }
    let diagnostics = context.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let timed = diagnostics.time_span(context.command_encoder(), "night_shadows");
    let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("night car shadows"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: &atlas.texture_view,
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load: LoadOp::Clear(wgpu::Color { r: EMPTY, g: 0., b: 0., a: 0. }),
                store: StoreOp::Store,
            },
        })],
        ..default()
    });
    if let Some(cars) = instances.as_ref().filter(|_| !frame.draws.is_empty()) {
        pass.set_render_pipeline(pipeline);
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.set_vertex_buffer(1, cars.slice(..));
        pass.set_index_buffer(indices.slice(..), IndexFormat::Uint32);
        let side = TILE as f32;
        for (n, d) in frame.draws.iter().enumerate() {
            let Some(Some((base, range))) = ranges.get(d.model) else { continue };
            let (x, y) = (d.tile as u32 % ROW, d.tile as u32 / ROW);
            pass.set_viewport(x as f32 * side, y as f32 * side, side, side, 0., 1.);
            pass.set_scissor_rect(x * TILE, y * TILE, TILE, TILE);
            let car = n as u32..n as u32 + 1;
            match &d.kept {
                None => pass.draw_indexed(range.clone(), *base, car),
                Some(kept) => {
                    for k in kept {
                        pass.draw_indexed(range.start + k.start..range.start + k.end, *base, car.clone());
                    }
                }
            }
        }
    }
    drop(pass);
    let tiles: std::collections::BTreeSet<usize> = frame.draws.iter().map(|d| d.tile).collect();
    let soft_image = images.get(SOFT.id());
    let done = levels.zip(soft_image).is_some_and(|(pipelines, image)| {
        levels::draw(&pipelines, &cache, &device, atlas, image, &tiles, &mut soft, &mut context)
    });
    timed.end(context.command_encoder());
    if !done {
        return;
    }
    if !DRAWN.swap(true, Ordering::Relaxed) {
        println!("night_shadows atlas=drawn");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lamp(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    #[test]
    fn lamp_space_is_the_night_terms() {
        // Looking along -Z from (0, 1, 0), up +Y: a point ahead, right and high.
        let t = Transform::from_xyz(0., 1., 0.).looking_to(Vec3::NEG_Z, Vec3::Y);
        let q = lamp_from_world(&t).transform_point3(Vec3::new(2., 4., -10.));
        assert!(q.distance(Vec3::new(-2., -3., 10.)) < 1e-4, "{q}");
    }

    #[test]
    fn only_a_car_in_the_beam_is_covered() {
        let car = |c: Vec3| std::array::from_fn(|i| {
            c + Vec3::new(if i & 1 == 0 { -1. } else { 1. }, if i & 2 == 0 { -1. } else { 1. }, if i & 4 == 0 { -2. } else { 2. })
        });
        let ((low, high), first) = cover(&car(Vec3::new(0., 0., 12.)), 60., SPREAD).unwrap();
        assert!((first - 10.).abs() < 1e-5 && (low + Vec2::splat(0.1)).length() < 1e-5 && (high - Vec2::splat(0.1)).length() < 1e-5);
        assert!(cover(&car(Vec3::new(0., 0., -5.)), 60., SPREAD).is_none(), "behind the lamp");
        assert!(cover(&car(Vec3::new(0., 0., 70.)), 60., SPREAD).is_none(), "past its range");
        assert!(cover(&car(Vec3::new(40., 0., 12.)), 60., SPREAD).is_none(), "beside its light");
        assert!(cover(&car(Vec3::new(40., 0., 12.)), 60., 5.).is_some(), "a derived lamp spreads further");
        // Beside the lamp and partly behind it: up to the edge.
        let ((low, high), _) = cover(&car(Vec3::new(2., 0., 1.)), 60., SPREAD).unwrap();
        assert!(high.x == 2. && low.x < 0.5);
    }

    #[test]
    fn lamps_take_turns_without_a_jump() {
        let mut holds = HashMap::default();
        let dt = FADE / 10.;
        let (a, b, c) = (lamp(1), lamp(2), lamp(3));
        for _ in 0..10 {
            step(&mut holds, &[(a, 1.), (b, 0.9), (c, 0.5)], 2, dt);
        }
        assert!(holds.len() == 2 && holds.values().all(|h| h.strength > 0.99));
        // A little more important is not enough to take a tile over.
        step(&mut holds, &[(a, 1.), (b, 0.9), (c, 1.0)], 2, dt);
        assert!(holds[&b].strength == 1. && !holds.contains_key(&c));
        // Clearly more important: the old one fades out first, in small steps.
        let mut last: HashMap<Entity, Hold> = holds.clone();
        let mut frames = 0;
        while !holds.get(&c).is_some_and(|h| h.strength > 0.99) {
            step(&mut holds, &[(a, 1.), (b, 0.5), (c, 1.0)], 2, dt);
            for e in [a, b, c] {
                let s = |m: &HashMap<Entity, Hold>| m.get(&e).map_or(0., |h| h.strength);
                assert!((s(&holds) - s(&last)).abs() < 0.11);
            }
            assert!(holds.len() <= 2);
            last = holds.clone();
            frames += 1;
            assert!(frames < 40);
        }
        assert!(holds.contains_key(&a) && !holds.contains_key(&b));
        step(&mut holds, &[], 2, dt);
        assert!(holds.is_empty(), "no car in the light, no tile");
    }

    #[test]
    fn a_damaged_car_casts_without_what_it_lost() {
        let caster = |parts: &[(&str, std::ops::Range<u32>)]| Caster {
            points: vec![[0.; 3]; 3],
            indices: vec![0; 30],
            low: Vec3::ZERO,
            high: Vec3::ONE,
            parts: parts.iter().map(|(n, r)| (n.to_string(), r.clone())).collect(),
        };
        let apart = [("x0_main_body", 0..9), ("x0_bonnet", 9..12), ("x0_door_left", 12..18), ("x0_wheel_fl", 18..30)];
        let casters = Casters {
            models: Arc::new(vec![Some(caster(&[])), Some(caster(&apart)), Some(caster(&[])), None]),
            slots: Arc::new(vec![0, 1]),
        };
        assert_eq!(casters.shape(0, &|_, _| false), (0, None), "whole");
        assert_eq!(casters.shape(0, &|car, j| car == 0 && name(j) == "bonnet"), (1, Some(vec![0..9, 12..30])));
        assert_eq!(casters.shape(0, &|_, j| wheel(j) == Some(2)), (1, Some(std::iter::once(0..18).collect())));
        assert_eq!(casters.shape(1, &|_, _| true), (2, None), "a model without such a level stays whole");
        let joints = |n: &str| vec![(n.to_string(), 0..3)];
        assert!(separate(&joints("x0_bonnet")) && !separate(&joints("x0_main_body")));
    }

    #[test]
    fn the_shader_constants_are_filled() {
        let (atlas, levels) = (include_str!("night_shadows.wgsl"), include_str!("night_shadows/levels.wgsl"));
        for s in [constants(atlas), constants(levels), receiver_text(), shade::text()] {
            for mark in ["GRID_SHADOW_", "GRID_ATLAS", "GRID_SOFT", "GRID_SAMPLER"] {
                assert!(!s.contains(mark), "{mark} left");
            }
        }
    }
}
