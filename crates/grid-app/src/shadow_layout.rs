//! The original's sun shadow layout (docs/SUN_SHADOWS.md "Layout"): three
//! maps of one size, set by the `[video] shadows` quality like the original's
//! `<shadows>` option: off none, medium 1024, high 2048 (the default). Low 512
//! and ultra 4096 are the owner's extensions (2026-10-30): the original's low
//! has no shadows and it has no ultra.
//!
//! - Cascade 0 is the player car's map (the original's `car_layer` map,
//!   0x5CCDC0): a light-space box around the player car, drawn with the
//!   player car only. Receivers inside the box take the darker of it and the
//!   world cascades; elsewhere it reads lit. It is off while the viewing
//!   camera is more than [`CAR_MAP_CAMERA_LIMIT`] from the car.
//! - Cascades 1 and 2 are the world's (every caster), split by view depth at
//!   0.4 to 76 m and 60.8 m to the configured endpoint (227 m in ordinary
//!   outside track views). Bevy blends the overlap; the last one fades out
//!   over its far 70 % in squared distance like the original's `shadowFade`.
//! - The filter is the original's mask filter per fragment (SUN_SHADOWS 2.6):
//!   a Poisson disc of fixed world radius, smoothed over the neighbours'
//!   kernel angles, so the softness does not follow the map size.
//!
//! The shader side is an in-memory patch of Bevy's `fetch_directional_shadow`
//! (`bevy_pbr::shadows`, pinned 0.19.1), applied like `clearcoat_prepass`.
//! `GRID_SHADOW_LAYOUT=bevy` keeps Bevy's four world cascades (comparisons).
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::CascadesVisibleEntities;
use bevy::light::cascade::Cascade;
use bevy::light::{CascadeShadowConfig, Cascades, DirectionalLightShadowMap, SimulationLightSystems};
use bevy::math::Vec3A;
use bevy::pbr::{FirstCascadeRasterDepth, LightEntity, prepare_lights};
use bevy::prelude::*;
use bevy::render::view::{ExtractedView, prepare_view_uniforms};
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::shader::{ShaderImport, Source};
use grid_formats::{pssg, scene::AuthoredBounds};
use grid_tools::time_of_day::Mode;
use std::collections::BTreeMap;

/// Nearest shadowed view depth (mode table +0x20).
pub const NEAR: f32 = 0.4;
/// Initial world cascade far bounds (75 + 1 m and 250 + 2 m; 0x5B4990).
pub const WORLD_FAR: [f32; 2] = [76., 252.];
/// The track manager's mode-0 override (0x5FAE7D), plus the far extension.
const TRACK_MODE_0_FAR: f32 = 225. + 2.;
/// Cascade 1's fade fraction (mode 0): the share of its range Bevy blends
/// into cascade 2.
pub const OVERLAP: f32 = 0.2;
/// The player car's map is off beyond this camera distance (0x5CD5F0, 50^2).
pub const CAR_MAP_CAMERA_LIMIT: f32 = 50.;
/// Room around the car's box in the map, metres (filter and bias) [authored].
const CAR_MARGIN: f32 = 0.5;
/// Padding of the light-space box in the native cascade-0 special branch.
const AUTHORED_PADDING: f32 = 0.09;
/// Raster depth of the original owned-car cascade (G625).
const AUTHORED_RASTER_DEPTH: f32 = 250.;
/// How far below the car, along the light, receivers take its map [authored].
const CAR_REACH: f32 = 50.;
/// A part this far from the car's middle has come off it [authored].
const OFF_CAR: f32 = 6.;
const NEAR_WORLD_WIDTH: f32 = 1.3 * 1.02 * (WORLD_FAR[0] - NEAR);
const NEAR_WORLD_HEIGHT: f32 = 2. * WORLD_FAR[0];
const WORLD_LIGHT_ORIGIN: f32 = 1600.;
const NEAR_WORLD_RASTER_DEPTH: f32 = WORLD_LIGHT_ORIGIN + WORLD_FAR[0];
pub(crate) const NEAR_WORLD_DISC_UV: f32 = 0.5 / (2. * (WORLD_FAR[0] - 1.));

/// The `[video] shadows` option.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quality {
    Off,
    /// 512: the owner's extension; the original's low is off.
    Low,
    Medium,
    #[default]
    High,
    /// 4096: the owner's extension beyond the original.
    Ultra,
}

impl Quality {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.to_ascii_lowercase().as_str() {
            "off" => Ok(Self::Off),
            "low" => Ok(Self::Low),
            "medium" => Ok(Self::Medium),
            "high" => Ok(Self::High),
            "ultra" => Ok(Self::Ultra),
            _ => Err("`shadows` needs off, low, medium, high or ultra".into()),
        }
    }

    /// The `[video] shadows` value.
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Ultra => "ultra",
        }
    }

    /// The default without a saved option: high on the desktop, low with the
    /// mobile preset (the owner's choice for Android, 2026-10-31, an
    /// exception to the preset's resolution-only cut).
    pub fn default_for(mobile: bool) -> Self {
        if mobile { Self::Low } else { Self::High }
    }

    /// Map size, `None` without shadows (hardware_settings_options.xml for
    /// off, medium and high).
    pub fn map_size(self) -> Option<usize> {
        match self {
            Self::Off => None,
            Self::Low => Some(512),
            Self::Medium => Some(1024),
            Self::High => Some(2048),
            Self::Ultra => Some(4096),
        }
    }

    /// Whether spectators and officials throw sun shadows: with high and
    /// ultra on a computer, never on the phone (owner, 2026-12-25).
    pub fn people_cast(self, phone: bool) -> bool {
        !phone && matches!(self, Self::High | Self::Ultra)
    }

    /// How many lamps at once get shadows of the cars at night
    /// (night_shadows.rs): ours, on a computer only.
    pub fn night_lamps(self, phone: bool) -> usize {
        match self {
            Self::High if !phone => 8,
            Self::Ultra if !phone => 16,
            _ => 0,
        }
    }
}

pub fn enabled() -> bool {
    crate::dev::var("GRID_SHADOW_LAYOUT").map_or(true, |v| v != "bevy")
}

/// Cascade 0's bounds are a placeholder the car map replaces; they put
/// cascade 1's near plane at [`NEAR`].
pub fn config(world_far: f32) -> CascadeShadowConfig {
    CascadeShadowConfig {
        bounds: vec![NEAR / (1. - OVERLAP), WORLD_FAR[0], world_far],
        overlap_proportion: OVERLAP,
        minimum_distance: NEAR,
    }
}

/// The authored track sun's range policy when the distance is unspecified.
#[derive(Resource)]
pub(crate) struct TrackWorldFar {
    cockpit_far: f32,
}

impl TrackWorldFar {
    pub(crate) fn for_sun(
        authored_track: bool,
        authored_layout: bool,
        graphics: &super::graphics::Settings,
    ) -> Option<Self> {
        (authored_track
            && authored_layout
            && graphics.shadow_quality != Quality::Off
            && !graphics.shadow_distance_explicit)
            .then(|| Self { cockpit_far: graphics.shadow_layout_far() })
    }

    pub(crate) fn for_view(&self, own_car: super::camera::OwnCar) -> f32 {
        if own_car == super::camera::OwnCar::Interior {
            self.cockpit_far
        } else {
            TRACK_MODE_0_FAR
        }
    }
}

fn update_track_world_far(
    range: Res<TrackWorldFar>,
    cameras: Option<Res<super::camera::Cameras>>,
    replay: Option<Res<super::replay::Replay>>,
    cockpit: Option<Res<super::cockpit::Cockpit>>,
    mut suns: Query<&mut CascadeShadowConfig, With<super::source_light_trial::SourceSun>>,
) {
    let own_car = super::camera::own_car(cameras.as_deref(), replay.as_deref(), cockpit.is_some());
    let world_far = range.for_view(own_car);
    for mut cascades in &mut suns {
        // A performance diagnostic can temporarily replace the entire layout.
        if let [first, near, far] = cascades.bounds.as_slice()
            && *first == NEAR / (1. - OVERLAP)
            && *near == WORLD_FAR[0]
            && *far != world_far
        {
            cascades.bounds[2] = world_far;
            println!("shadow_layout world_far={world_far} own_car={own_car:?}");
        }
    }
}

/// The player car's caster entities this frame.
#[derive(Resource, Default)]
pub(crate) struct CarCasters {
    // Preserve the sun's visible exterior candidates before the cockpit
    // focus pass selects its independent, signed roster.
    pub(crate) envelope: Vec<Entity>,
    pub(crate) envelope_light: Option<Entity>,
    // The cockpit cascade may cull complete rear sections, even when
    // the head camera can see their inner faces.
    pub(crate) exterior: Vec<Entity>,
    entities: bevy::ecs::entity::EntityHashSet,
    active: bool,
    cockpit_viewer: Option<Entity>,
}

/// What `sun_lists` needs of it.
impl CarCasters {
    pub(crate) fn owns(&self, entity: Entity) -> bool {
        self.entities.contains(&entity)
    }

    pub(crate) fn is_active(&self) -> bool {
        self.active
    }

    pub(crate) fn cockpit_viewer(&self) -> Option<Entity> {
        self.cockpit_viewer
    }

    /// Forgets the last frame's exterior rosters.
    pub(crate) fn start(&mut self) {
        self.envelope.clear();
        self.exterior.clear();
        self.envelope_light = None;
    }

    /// The cockpit view's exterior rosters under the sun `light`: `found` in
    /// its car cascade, and everything shown.
    pub(crate) fn set_shell<'a>(
        &mut self,
        light: Entity,
        found: impl Iterator<Item = &'a mut Vec<Entity>>,
        exterior: &Query<(Entity, &InheritedVisibility, Has<bevy::light::NotShadowCaster>), With<super::cockpit::ownership::ExteriorCaster>>,
    ) {
        self.envelope_light = Some(light);
        let from = self.envelope.len();
        found.for_each(|found| self.envelope.append(found));
        self.envelope[from..].sort_unstable();
        self.exterior.extend(exterior.iter().filter_map(|(e, visible, excluded)| {
            (self.entities.contains(&e) && visible.get() && !excluded).then_some(e)
        }));
    }

    #[cfg(test)]
    pub(crate) fn set_for_test(&mut self, entities: Vec<Entity>, active: bool, cockpit: Option<Entity>) {
        self.entities = entities.into_iter().collect();
        self.active = active;
        self.cockpit_viewer = cockpit;
    }
}

/// Model-local bake retained from the high/low packages and the same model
/// anchor used to place the exterior meshes (body-local in a driving scene).
#[derive(Resource)]
pub(crate) struct VehicleFit {
    pub(crate) exterior: Option<AuthoredBounds>,
    pub(crate) anchor: Mat4,
}

#[derive(Default)]
pub(crate) struct ExteriorBounds {
    pub(crate) shadow_sections: super::cockpit::focus_lod::Prepared,
    pub(crate) union: Option<AuthoredBounds>,
    pub(crate) ao: Option<AuthoredBounds>,
    /// Exact saved IDs and endpoints from the high package, for the linked cockpit.
    pub(crate) named: BTreeMap<Vec<u8>, AuthoredBounds>,
}

impl ExteriorBounds {
    pub(crate) fn read(tree: &pssg::Tree<'_>, package: &str) -> Self {
        let mut named = BTreeMap::<Vec<u8>, AuthoredBounds>::new();
        let union = grid_formats::scene::read_authored_bounds_with(tree, |owner, bounds| {
            if let Ok(id) = tree.string(owner, b"id") {
                named.entry(id.to_vec())
                    .and_modify(|previous| *previous = previous.union(bounds))
                    .or_insert(bounds);
            }
        });
        match union {
            Ok(union) => Self { union, named, ..default() },
            Err(error) => {
                eprintln!("car_shadow_bounds package={package} unavailable: {error}");
                Self::default()
            }
        }
    }
}

pub(crate) fn read_bounds(tree: &pssg::Tree<'_>, package: &str) -> Option<AuthoredBounds> {
    match grid_formats::scene::read_authored_bounds(tree) {
        Ok(bounds) => bounds,
        Err(error) => {
            eprintln!("car_shadow_bounds package={package} unavailable: {error}");
            None
        }
    }
}

#[derive(Resource, Clone, Copy, PartialEq, Eq)]
enum CarFit {
    Square,
    MeshRectangular,
    Authored,
}

/// Group the presentation inputs; the existing caster collection stays independent.
#[derive(bevy::ecs::system::SystemParam)]
struct CarFitInputs<'w> {
    mode: Res<'w, CarFit>,
    vehicle: Option<Res<'w, VehicleFit>>,
    driving: Option<Res<'w, super::Driving>>,
    replay: Option<Res<'w, super::replay::Replay>>,
    cameras: Option<Res<'w, super::camera::Cameras>>,
    cockpit: Option<Res<'w, super::cockpit::Cockpit>>,
}

struct AuthoredCarBox {
    corners: [Vec3A; 8],
    world_midpoint: Vec3A,
    model_diagonal: f32,
}

impl AuthoredCarBox {
    fn new(model_corners: [[f32; 3]; 8], model: Mat4) -> Option<Self> {
        let min = Vec3A::from_array(model_corners[0]);
        let max = Vec3A::from_array(model_corners[7]);
        let model_diagonal = (max - min).length();
        let world_midpoint = model.transform_point3a(0.5 * (min + max));
        let corners = model_corners.map(|p| model.transform_point3a(Vec3A::from_array(p)));
        (model_diagonal.is_finite() && world_midpoint.is_finite()
            && corners.iter().all(|p| p.is_finite()))
        .then_some(Self { corners, world_midpoint, model_diagonal })
    }

    fn raster_depth(&self, cascade: &Cascade) -> FirstCascadeRasterDepth {
        let midpoint_z = (cascade.clip_from_world * self.world_midpoint.extend(1.)).z;
        let scale = (AUTHORED_RASTER_DEPTH * cascade.clip_from_cascade.z_axis.z).recip();
        // Reverse Z: the midpoint is one unscaled model-box diagonal behind the near plane.
        let bias = 1. - self.model_diagonal / AUTHORED_RASTER_DEPTH - scale * midpoint_z;
        FirstCascadeRasterDepth::new(scale, bias)
    }
}

impl CarFitInputs<'_> {
    fn shows_cockpit(&self) -> bool {
        super::camera::own_car(
            self.cameras.as_deref(),
            self.replay.as_deref(),
            self.cockpit.is_some(),
        ) == super::camera::OwnCar::Interior
    }

    fn authored_box(&self) -> Option<(&'static str, AuthoredCarBox)> {
        let vehicle = self.vehicle.as_deref()?;
        let interior = self.shows_cockpit();
        let cockpit = self
            .cockpit
            .as_deref()
            .filter(|_| interior)
            .and_then(|cockpit| Some((cockpit.shadow_bounds?, cockpit.anchor)));
        let exterior_source = if interior { "cockpit-exterior-fallback" } else { "exterior" };
        let (source, bounds, anchor) = match cockpit {
            Some((bounds, anchor)) => ("cockpit", bounds, anchor),
            None => (exterior_source, vehicle.exterior?, vehicle.anchor),
        };
        let replay_pose = self
            .replay
            .as_deref()
            .and_then(|r| r.session.as_ref())
            .and_then(|s| s.shown.as_ref())
            .and_then(|s| s.cars.first())
            .map(|car| car.drawn_pose());
        let pose = replay_pose.or_else(|| {
            self.driving.as_deref().map(|driving| {
                driving.shown_pose(0).unwrap_or_else(|| Mat4::from_cols_array(&driving.runtime.pose()))
            })
        });
        let model = pose.map_or(anchor, |pose| pose * anchor);
        Some((source, AuthoredCarBox::new(bounds.corners(), model)?))
    }
}

pub fn install(app: &mut App, quality: Quality, track_light_mode: Option<Mode>) {
    let fit = match crate::dev::var("GRID_CAR_SHADOW_FIT").as_deref() {
        Ok("square") => CarFit::Square,
        Ok("mesh-rectangular") => CarFit::MeshRectangular,
        _ => CarFit::Authored,
    };
    app.init_resource::<CarCasters>()
        .insert_resource(LayoutQuality(quality))
        .insert_resource(fit)
        .add_systems(Update, patch_shader)
        .add_systems(
            PostUpdate,
            (
                update_track_world_far
                    .run_if(resource_exists::<TrackWorldFar>)
                    .before(SimulationLightSystems::UpdateDirectionalLightCascades),
                car_map
                    .after(SimulationLightSystems::UpdateDirectionalLightCascades)
                    .before(SimulationLightSystems::UpdateLightFrusta)
                    .after(TransformSystems::Propagate),
                car_casters
                    .run_if(|| !crate::sun_lists::enabled())
                    .after(SimulationLightSystems::CheckLightVisibility),
            ),
        );
    if let Some(mode) = track_light_mode {
        let near_fit = NearWorldFit { snap: mode != Mode::Timeline };
        app.insert_resource(near_fit)
            .add_systems(
                PostUpdate,
                fit_near_world
                    .after(car_map)
                    .before(SimulationLightSystems::UpdateLightFrusta),
            );
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.insert_resource(near_fit).add_systems(
                Render,
                phase_near_world_raster
                    .in_set(RenderSystems::CreateViews)
                    .after(prepare_lights)
                    .before(prepare_view_uniforms),
            );
        }
    }
}

#[derive(Clone, Copy, Resource)]
struct NearWorldFit {
    snap: bool,
}

fn fit_near_world(
    fit: Res<NearWorldFit>,
    map: Res<DirectionalLightShadowMap>,
    cameras: Query<(Entity, &GlobalTransform), With<super::ViewerCamera>>,
    mut suns: Query<(&CascadeShadowConfig, &mut Cascades), With<super::source_light_trial::SourceSun>>,
) {
    let Ok((entity, camera)) = cameras.single() else { return };
    let step = Vec2::new(NEAR_WORLD_WIDTH, NEAR_WORLD_HEIGHT) / map.size as f32;
    let centre = camera.translation() + *camera.forward() * (0.5 * (NEAR + WORLD_FAR[0]));
    for (config, mut cascades) in &mut suns {
        if !matches!(config.bounds.as_slice(), [_, near, _] if *near == WORLD_FAR[0]) {
            continue;
        }
        let Some(near) = cascades.cascades.get_mut(&entity).and_then(|list| list.get_mut(1)) else {
            continue;
        };
        let axes = near.world_from_cascade;
        let x = axes.x_axis.truncate();
        let y = axes.y_axis.truncate();
        let z = axes.z_axis.truncate();
        let lateral = Vec2::new(centre.dot(x), centre.dot(y));
        let lateral = if fit.snap { (lateral / step).floor() * step } else { lateral };
        let origin = x * lateral.x + y * lateral.y + z * (centre.dot(z) + WORLD_LIGHT_ORIGIN);
        let world_from_cascade = Mat4::from_cols(axes.x_axis, axes.y_axis, axes.z_axis, origin.extend(1.));
        let clip_from_cascade = Mat4::from_cols(
            Vec4::X * (2. / NEAR_WORLD_WIDTH),
            Vec4::Y * (2. / NEAR_WORLD_HEIGHT),
            Vec4::Z / NEAR_WORLD_RASTER_DEPTH,
            Vec4::Z + Vec4::W,
        );
        *near = Cascade {
            world_from_cascade,
            clip_from_cascade,
            clip_from_world: clip_from_cascade * world_from_cascade.inverse(),
            texel_size: step.y,
        };
    }
}

#[derive(Clone, Copy, Component)]
pub(crate) struct NearWorldRaster {
    pub(crate) comparison_stride: u32,
    pub(crate) comparison_origin: UVec2,
}

impl NearWorldRaster {
    fn new(projection: Mat4, size: UVec2, snapped: bool) -> Self {
        // The retained original Day pass uses a 1024 comparison grid.
        // Use its nested texels on larger, aligned maps; leave the stored
        // raster and other consumers at the selected graphics quality.
        const DAY_NEAR_EXTENT: u32 = 1024;
        if !snapped || size.x != size.y || size.x <= DAY_NEAR_EXTENT
            || !size.x.is_multiple_of(DAY_NEAR_EXTENT)
        {
            return Self { comparison_stride: 1, comparison_origin: UVec2::ZERO };
        }
        let stride = size.x / DAY_NEAR_EXTENT;
        let clip_origin = projection.w_axis.truncate().truncate();
        let texel_origin = ((clip_origin * Vec2::new(0.5, -0.5) + 0.5) * size.as_vec2()).round();
        let origin = texel_origin.as_ivec2();
        let wrap = |value: i32| value.rem_euclid(stride as i32) as u32;
        Self {
            comparison_stride: stride,
            comparison_origin: UVec2::new(wrap(origin.x), wrap(origin.y)),
        }
    }
}

pub(crate) fn near_world_raster_phase(size: UVec2) -> Mat4 {
    let step = size.as_vec2().recip();
    Mat4::from_translation(Vec3::new(step.x, -step.y, 0.))
}

fn phase_near_world_raster(
    mut commands: Commands,
    fit: Res<NearWorldFit>,
    mut views: Query<(Entity, &LightEntity, &mut ExtractedView)>,
) {
    for (entity, light, mut view) in &mut views {
        let LightEntity::Directional { cascade_index: 1, .. } = light else { continue };
        if view.clip_from_view.x_axis.x != 2. / NEAR_WORLD_WIDTH
            || view.clip_from_view.y_axis.y != 2. / NEAR_WORLD_HEIGHT
        {
            commands.entity(entity).remove::<NearWorldRaster>();
            continue;
        }
        let Some(projection) = view.clip_from_world else { continue };
        // D3D9 evaluates the caster at integer positions. Move the geometry,
        // leaving the light's receiver projection and lookup indices alone.
        let size = UVec2::new(view.viewport.z, view.viewport.w);
        let phase = near_world_raster_phase(size);
        view.clip_from_world = Some(phase * projection);
        commands.entity(entity).insert(NearWorldRaster::new(projection, size, fit.snap));
    }
}

/// What belongs to the car, looked up again only after a change of it.
#[derive(Default)]
struct CarParts {
    sources: Vec<Entity>,
    hulls: Vec<(Entity, Entity)>,
    /// Each once: the sources, their hulls and all that hangs on them.
    all: Vec<Entity>,
    /// Those of them that lie off the car.
    lost: Vec<Entity>,
    drivers: Vec<Entity>,
}

/// Writes `new` to `kept`; whether they differed.
fn renew<T: PartialEq>(kept: &mut Vec<T>, new: impl Iterator<Item = T> + Clone) -> bool {
    let mut old = kept.iter();
    let same = new.clone().all(|n| old.next() == Some(&n)) && old.next().is_none();
    if !same {
        kept.clear();
        kept.extend(new);
    }
    !same
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn car_map(
    mut commands: Commands,
    shadow_map: Res<DirectionalLightShadowMap>,
    camera: Query<(Entity, &GlobalTransform), With<super::ViewerCamera>>,
    parts: Query<Entity, (With<super::track_surface::FocusPart>, Without<super::OpponentPart>)>,
    hulls: Query<(Entity, &super::wheel_exposure::Hull)>,
    drivers: Query<Entity, With<super::exterior_driver::PlayerDriver>>,
    (children, hierarchy, mut childless): (Query<&Children>, Query<Ref<Children>>, RemovedComponents<Children>),
    bounds: Query<(&Aabb, &GlobalTransform), Without<super::cockpit::focus_lod::ComponentCaster>>,
    mut lights: Query<(Entity, &GlobalTransform, &mut Cascades, Option<&mut FirstCascadeRasterDepth>)>,
    mut casters: ResMut<CarCasters>,
    fit: CarFitInputs,
    (mut last_source, mut car): (Local<Option<&'static str>>, Local<CarParts>),
) {
    let car = &mut *car;
    let set = &mut casters.entities;
    let regrown = childless.read().count() > 0
        || hierarchy.contiguous_iter().map_or(true, |mut tables| tables.any(|c| crate::columns::any_changed(&c)));
    // All of them, so that each list is kept.
    let mut new = regrown
        | renew(&mut car.sources, parts.iter())
        | renew(&mut car.hulls, hulls.iter().map(|(entity, hull)| (entity, hull.source)));
    if new {
        set.clear();
        set.extend(&car.sources);
        for &(entity, source) in &car.hulls {
            if set.contains(&source) {
                set.insert(entity);
            }
        }
        let roots: Vec<Entity> = set.iter().copied().collect();
        for root in roots {
            set.extend(children.iter_descendants(root));
        }
        car.all.clear();
        car.all.extend(set.iter());
    }
    let boxes: Vec<(Entity, &Aabb, &GlobalTransform)> =
        car.all.iter().filter_map(|&e| bounds.get(e).ok().map(|(aabb, transform)| (e, aabb, transform))).collect();
    let authored = (*fit.mode == CarFit::Authored).then(|| fit.authored_box()).flatten();
    // A lost part keeps its entity and stays where it fell. It is the car's no
    // more: the map went off about 100 m past a lost bumper (row 669). It
    // casts in the world's cascades like any other body on the road.
    let middle = authored.as_ref().map(|(_, bounds)| bounds.world_midpoint).or_else(|| car_middle(&boxes));
    let on_car = |aabb, transform| middle.is_some_and(|m| box_middle(aabb, transform).distance(m) <= OFF_CAR);
    let (mut corners, mut lost) = (Vec::new(), Vec::new());
    for &(entity, aabb, transform) in &boxes {
        if !on_car(aabb, transform) {
            lost.push(entity);
        } else if authored.is_none() {
            // The model's own box needs no others.
            corners.extend(box_corners(aabb, transform));
        }
    }
    new |= renew(&mut car.lost, lost.iter().copied());
    // Character submission is separate in the original. Include the
    // focus driver in the car map without expanding the authored car fit.
    new |= renew(&mut car.drivers, drivers.iter());
    if new {
        set.clear();
        set.extend(&car.all);
        for entity in &car.lost {
            set.remove(entity);
        }
        set.extend(&car.drivers);
    }
    let viewer = camera.single().ok();
    let near_camera = !(boxes.is_empty() || (authored.is_none() && corners.is_empty()))
        && viewer
            .zip(middle)
            .is_some_and(|((_, camera), m)| camera.translation_vec3a().distance(m) <= CAR_MAP_CAMERA_LIMIT);
    let authored = authored.filter(|_| near_camera);
    casters.active = near_camera;
    casters.cockpit_viewer = viewer.filter(|_| fit.shows_cockpit()).map(|(entity, _)| entity);
    let (fit_points, rectangular, source) = match (&authored, *fit.mode) {
        (Some((source, bounds)), _) => (bounds.corners.as_slice(), true, *source),
        (None, CarFit::MeshRectangular) => (corners.as_slice(), true, "mesh-rectangular"),
        (None, CarFit::Authored) => (corners.as_slice(), false, "mesh-square-fallback"),
        (None, CarFit::Square) => (corners.as_slice(), false, "mesh-square"),
    };
    for (entity, transform, mut cascades, raster_depth) in &mut lights {
        let world_from_light = Mat4::from_quat(transform.rotation());
        let cascade = if near_camera {
            if rectangular {
                rectangular_car_cascade(fit_points, world_from_light, shadow_map.size as f32)
            } else {
                car_cascade(&corners, world_from_light, shadow_map.size as f32)
            }
        } else {
            // Every point maps to w = 0: the shader reads it as lit.
            Cascade { clip_from_world: Mat4::ZERO, ..default() }
        };
        let authored_depth = authored.as_ref().map(|(_, bounds)| bounds.raster_depth(&cascade));
        if let Some(mut raster_depth) = raster_depth {
            raster_depth.set_if_neq(authored_depth.unwrap_or_default());
        } else if let Some(authored_depth) = authored_depth {
            commands.entity(entity).insert(authored_depth);
        }
        for list in cascades.cascades.values_mut() {
            if let Some(first) = list.first_mut() {
                if near_camera && *last_source != Some(source) {
                    let clip = authored_depth.unwrap_or_default().project(cascade.clip_from_cascade);
                    println!(
                        "car_shadow_fit source={source} width_m={} height_m={} depth_m={}",
                        2. / clip.x_axis.x,
                        2. / clip.y_axis.y,
                        1. / clip.z_axis.z
                    );
                    *last_source = Some(source);
                }
                *first = cascade.clone();
            }
        }
    }
}

/// The car layer owns the focus car and its driver; the world layers
/// never submit them (0x5C02D0 / 0x5CCDC0). This is independent of whether
/// this camera can currently sample the car layer.
///
/// A pipeline warm-up specimen draws in the car layer too: that layer's
/// shadow pass builds its own pipeline variant (signed caster depth), and a
/// car part whose material changes mid-race (a car-glass pane, row 284)
/// would otherwise first meet it then (docs/PIPELINE_WARMUP.md).
pub(crate) fn car_casters(
    mut casters: ResMut<CarCasters>,
    specimens: Query<(), With<crate::pipeline_warmup::WarmSpecimen>>,
    envelope: Query<(Entity, &InheritedVisibility, Has<bevy::light::NotShadowCaster>), With<super::cockpit::ownership::ExteriorCaster>>,
    focused: Query<(), With<super::cockpit::ownership::FocusCaster>>,
    components: Query<(), With<super::cockpit::focus_lod::ComponentCaster>>,
    mut lights: Query<(Entity, &mut CascadesVisibleEntities, Has<super::source_light_trial::SourceSun>)>,
) {
    casters.envelope.clear();
    casters.exterior.clear();
    casters.envelope_light = None;
    for (light, mut visible, sun) in &mut lights {
        for (&viewer, lists) in &mut visible.entities {
            let Some((car, world)) = lists.split_first_mut() else { continue };
            let cockpit = casters.cockpit_viewer == Some(viewer);
            if sun && cockpit && casters.active {
                casters.envelope_light = Some(light);
                let casters = &mut *casters;
                casters.envelope.extend(car.entities.iter().copied().filter(|e| {
                    casters.entities.contains(e) && envelope.contains(*e)
                }));
                casters.exterior.extend(envelope.iter().filter_map(|(e, visible, excluded)| {
                    (casters.entities.contains(&e) && visible.get() && !excluded).then_some(e)
                }));
            }
            car.entities.retain(|e| {
                casters.active && (specimens.contains(*e) || (casters.entities.contains(e) && if cockpit {
                    focused.contains(*e) || components.contains(*e)
                } else {
                    !components.contains(*e)
                }))
            });
            for layer in world {
                layer.entities.retain(|e| !casters.entities.contains(e));
            }
        }
    }
}

pub(crate) fn box_corners(aabb: &Aabb, transform: &GlobalTransform) -> [Vec3A; 8] {
    std::array::from_fn(|i| box_corner(aabb, transform, i))
}

fn box_corner(aabb: &Aabb, transform: &GlobalTransform, i: usize) -> Vec3A {
    let s = Vec3A::new(
        if i & 1 == 0 { -1. } else { 1. },
        if i & 2 == 0 { -1. } else { 1. },
        if i & 4 == 0 { -1. } else { 1. },
    );
    transform.affine().transform_point3a(aabb.center + s * aabb.half_extents)
}

fn box_middle(aabb: &Aabb, transform: &GlobalTransform) -> Vec3A {
    0.5 * (box_corner(aabb, transform, 0) + box_corner(aabb, transform, 7))
}

/// The middle of the car without its model box: per axis the median of its
/// parts' middles, which a few lost parts do not move.
fn car_middle(boxes: &[(Entity, &Aabb, &GlobalTransform)]) -> Option<Vec3A> {
    let median = |axis: usize| {
        let mut at: Vec<f32> = boxes.iter().map(|(_, aabb, place)| box_middle(aabb, place)[axis]).collect();
        at.sort_unstable_by(f32::total_cmp);
        at.get(at.len() / 2).copied()
    };
    Some(Vec3A::new(median(0)?, median(1)?, median(2)?))
}

fn world_bounds(points: &[Vec3A]) -> (Vec3A, Vec3A) {
    points.iter().fold((Vec3A::splat(f32::MAX), Vec3A::splat(f32::MIN)), |(lo, hi), p| {
        (lo.min(*p), hi.max(*p))
    })
}

/// Fit both faces of the current exterior, independently of the signed
/// cockpit cascade. All receivers are also casters, so no road reach is needed.
pub(crate) fn exterior_projection(points: &[Vec3A], rotation: Quat, eye: Vec3A) -> Option<Mat4> {
    if points.is_empty() || points.iter().any(|p| !p.is_finite()) {
        return None;
    }
    let light = Mat4::from_quat(rotation).transpose();
    let local: Vec<_> = points.iter().map(|p| light.transform_vector3a(*p - eye)).collect();
    let (lo, hi) = world_bounds(&local);
    let extent = hi - lo + 2. * Vec3A::splat(AUTHORED_PADDING);
    let scale = Vec3A::new(2., 2., 1.) / extent;
    let origin = 0.5 * (hi + lo);
    let offset = Vec3A::Z * 0.5 - origin * scale;
    let projection = Mat4::from_scale_rotation_translation(scale.into(), Quat::IDENTITY, offset.into()) * light;
    projection.is_finite().then_some(projection)
}

/// An orthographic cascade around `points` (world space), built like Bevy's
/// `calculate_cascade`: a square of whole metres in steps of one metre so the
/// texel size changes rarely, its centre snapped to texels, its near plane at
/// the topmost point and its depth reaching [`CAR_REACH`] below the lowest.
fn car_cascade(points: &[Vec3A], world_from_light: Mat4, map_size: f32) -> Cascade {
    let light_from_world = world_from_light.transpose();
    let (min, max) = world_bounds(
        &points.iter().map(|p| light_from_world.transform_point3a(*p)).collect::<Vec<_>>(),
    );
    let diameter = ((max.x - min.x).max(max.y - min.y) + 2. * CAR_MARGIN).ceil();
    let texel_size = diameter / map_size;
    let near_plane_center = Vec3A::new(
        (0.5 * (min.x + max.x) / texel_size).floor() * texel_size,
        (0.5 * (min.y + max.y) / texel_size).floor() * texel_size,
        max.z + CAR_MARGIN,
    );
    let world_from_light_transpose = world_from_light.transpose();
    let cascade_from_world = Mat4::from_cols(
        world_from_light_transpose.x_axis,
        world_from_light_transpose.y_axis,
        world_from_light_transpose.z_axis,
        (-near_plane_center).extend(1.0),
    );
    let world_from_cascade = Mat4::from_cols(
        world_from_light.x_axis,
        world_from_light.y_axis,
        world_from_light.z_axis,
        world_from_light * near_plane_center.extend(1.0),
    );
    let r = (near_plane_center.z - min.z + CAR_REACH).recip();
    let clip_from_cascade = Mat4::from_cols(
        Vec4::new(2.0 / diameter, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 2.0 / diameter, 0.0, 0.0),
        Vec4::new(0.0, 0.0, r, 0.0),
        Vec4::new(0.0, 0.0, 1.0, 1.0),
    );
    Cascade {
        world_from_cascade,
        clip_from_cascade,
        clip_from_world: clip_from_cascade * cascade_from_world,
        texel_size,
    }
}

/// Shared XY and receiver admission for both rectangular fits.
fn rectangular_car_cascade(points: &[Vec3A], world_from_light: Mat4, map_size: f32) -> Cascade {
    let light_from_world = world_from_light.transpose();
    let (min, max) = world_bounds(
        &points.iter().map(|p| light_from_world.transform_point3a(*p)).collect::<Vec<_>>(),
    );
    let extent = Vec2::new(max.x - min.x, max.y - min.y) + Vec2::splat(2. * AUTHORED_PADDING);
    let center = Vec3A::new(0.5 * (min.x + max.x), 0.5 * (min.y + max.y), max.z + AUTHORED_PADDING);
    let cascade_from_world = Mat4::from_cols(
        light_from_world.x_axis,
        light_from_world.y_axis,
        light_from_world.z_axis,
        (-center).extend(1.0),
    );
    let world_from_cascade = Mat4::from_cols(
        world_from_light.x_axis,
        world_from_light.y_axis,
        world_from_light.z_axis,
        world_from_light * center.extend(1.0),
    );
    let r = (center.z - min.z + CAR_REACH + AUTHORED_PADDING).recip();
    let clip_from_cascade = Mat4::from_cols(
        Vec4::new(2.0 / extent.x, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 2.0 / extent.y, 0.0, 0.0),
        Vec4::new(0.0, 0.0, r, 0.0),
        Vec4::new(0.0, 0.0, 1.0, 1.0),
    );
    Cascade {
        world_from_cascade,
        clip_from_cascade,
        clip_from_world: clip_from_cascade * cascade_from_world,
        texel_size: extent.max_element() / map_size,
    }
}

const BEVY_FETCH: &str = "fn fetch_directional_shadow(
    light_id: u32,
    frag_position: vec4<f32>,
    surface_normal: vec3<f32>,
    view_z: f32,
    frag_coord_xy: vec2<f32>,
) -> f32 {
    let light = &view_bindings::lights.directional_lights[light_id];
    let cascade_index = get_cascade_index(light_id, view_z);

    if (cascade_index >= (*light).num_cascades) {
        return 1.0;
    }
";

const LAYOUT_FETCH: &str = "fn fetch_directional_shadow(
    light_id: u32,
    frag_position: vec4<f32>,
    surface_normal: vec3<f32>,
    view_z: f32,
    frag_coord_xy: vec2<f32>,
) -> f32 {
    // grid-app shadow_layout: cascade 0 is the player car's map (lit outside
    // its box), the others the world's by view depth.
    let car = grid_cascade(light_id, 0u, frag_position, surface_normal, frag_coord_xy);
    let world = grid_world_shadow(light_id, frag_position, surface_normal, view_z, frag_coord_xy);
    return min(car, world);
}

// 0: Bevy's filter; the original's with csm_smooth: 1 csm_wedge_shadow_1
// (high), 2 csm_wedge_shadow_0 (medium: one centre tap per world cascade);
// 3 fast [research]: medium's world tap, the car's disc once unsmoothed;
// its halves for the phone A/B [research]: 2 at any quality is the world tap
// alone, 4 the car's disc once alone (world smoothed).
// 5 soft [research]: 4's car, and the world by four taps one texel out.
// 6 fast_loop [research]: 3's picture with its taps in loops the compiler
// cannot unroll, for the driver's freezes (row 668).
const GRID_FILTER: u32 = GRID_FILTER_VALUEu;
// Scale of the original's disc radii (1: the original), and of the car's.
const GRID_SOFT: f32 = GRID_SOFT_VALUE;
const GRID_CAR_SOFT: f32 = GRID_CAR_SOFT_VALUE;
// 1: the original's depth offsets; 0: Bevy's depth and normal bias.
const GRID_BIAS: u32 = GRID_BIAS_VALUEu;
// The original's shadow pass (0x5BA930) writes caster depth along the light
// plus block[3] + block[4] of the mode-0 table, in metres: car map 0.005 +
// 0.05, world cascades 0.25 + 0.15 and 0.3 + 0.6. Moving the receiver that
// far towards the light compares the same; there is no normal offset.
const GRID_DEPTH_OFFSET = array<f32, 3>(0.055, 0.4, 0.9);
// World disc radii in metres, cascades 1 and 2: block[2] - block[1] of the
// mode-0 table (1.0 - 0.5, 2.0 - 0; 0x5B4990 stores block[1] = 0, 0.5, 0).
// discScales is that / range / 2, a share of a map 2 range wide [I].
const GRID_WORLD_RADIUS = array<f32, 2>(0.5, 2.0);
// Car map disc radius as a share of the map: (3.75 - 0) / 250 / 2.
const GRID_CAR_RADIUS: f32 = 0.0075;
// csm_wedge_shadow_1 taps: the car's 8 (centre, shader constants c0.zw and
// c4-c6), the world cascades' 4 (shadowSamplePos0 and 1, 0xDAFC38).
const GRID_CAR_TAPS = array<vec2<f32>, 7>(
    vec2(0.613704979, 0.441968977),
    vec2(-0.576174974, 0.495998979), vec2(-0.490496039, -0.850394011),
    vec2(0.196620971, -1.03545702), vec2(1.07985198, -0.198945999),
    vec2(-1.10642195, -0.407754004), vec2(-0.111259997, 1.26049805),
);
const GRID_WORLD_TAPS = array<vec2<f32>, 4>(
    vec2(-0.0504099987, 0.0756499991), vec2(-0.27166, -0.0241299998),
    vec2(0.356770009, -0.281650007), vec2(-0.50959003, -0.381150007),
);
// 1: the world cascades read an even disc instead ([`even_disc`]).
const GRID_EVEN: u32 = GRID_EVEN_VALUEu;
const GRID_EVEN_TAPS = array<vec2<f32>, 32>(GRID_EVEN_DISC);
// Kernel angle step per mask pixel: rotationScale (0.178 pi, 0.3 pi times
// the mask size, 0x5CF4A1) over a clip span of 2 per mask width and height.
const GRID_ANGLE_STEP = vec2<f32>(1.11840698, -1.88495559);

// One mask pixel of csm_wedge_shadow_1: the taps scaled per axis by the
// pixel's angle, averaged. The original compares point samples; here each
// tap is Bevy's 2x2 hardware comparison.
fn grid_kernel(car: bool, uv: vec2<f32>, depth: f32, array_index: i32, angle: f32, radius: f32) -> f32 {
    let s = sin(angle);
    let c = cos(angle);
    var lit = 0.0;
    if (car) {
        let scale = radius * vec2(s, c);
        lit = sample_shadow_map_hardware(uv, depth, array_index);
        GRID_CAR_SUM
        return lit * 0.125;
    }
    let scale = radius * vec2(s + c, c - s);
    GRID_WORLD_SUM
    return lit * 0.25;
}

// The even disc of a world cascade: every pixel reads the same points, so
// leaf shadows leave no pattern from pixel to pixel.
fn grid_even(uv: vec2<f32>, depth: f32, array_index: i32, scale: f32) -> f32 {
    var lit = 0.0;
    GRID_EVEN_SUM
    return lit / 32.0;
}

// A cascade through the layout's filter. The original's csm_smooth averages
// four bilinear taps of the mask at half-pixel offsets: a 1-2-1 tent over the
// 3x3 neighbours, whose kernels differ by their angle.
fn grid_cascade(
    light_id: u32,
    cascade_index: u32,
    frag_position: vec4<f32>,
    surface_normal: vec3<f32>,
    frag_coord_xy: vec2<f32>,
) -> f32 {
    if (GRID_FILTER == 0u) {
        return sample_directional_cascade(light_id, cascade_index, frag_position, surface_normal, frag_coord_xy);
    }
    let light = &view_bindings::lights.directional_lights[light_id];
    let cascade = &(*light).cascades[cascade_index];
    let car = cascade_index == 0u;
    let cockpit_car = car && (view_bindings::view.shader_flags & 2u) != 0u;
    var normal_offset = (*light).shadow_normal_bias * (*cascade).texel_size * surface_normal.xyz;
    var depth_offset = (*light).shadow_depth_bias * (*light).direction_to_light.xyz;
    if (GRID_BIAS == 1u) {
        normal_offset = vec3(0.0);
        let metres = select(GRID_DEPTH_OFFSET[min(cascade_index, 2u)], 0.05125, cockpit_car);
        depth_offset = metres * (*light).direction_to_light.xyz;
    }
    let offset_position = vec4<f32>(frag_position.xyz + normal_offset + depth_offset, frag_position.w);
    let light_local = world_to_directional_light_local(light_id, cascade_index, offset_position);
    if (light_local.w == 0.0) {
        return 1.0;
    }
    let array_index = i32((*light).depth_texture_base_index + cascade_index);
    if (!car && (GRID_FILTER == 2u || GRID_FILTER == 3u)) {
        // The smooth of nine equal taps leaves the tap.
        return sample_shadow_map_hardware(light_local.xy, light_local.z, array_index);
    }
    if (!car && GRID_FILTER == 6u) {
        // One turn; the count comes from the light, so the loop stays.
        var tap = 0.0;
        let turns = min((*light).num_cascades, 1u);
        for (var i = 0u; i < turns; i++) {
            tap += sample_shadow_map_hardware(light_local.xy, light_local.z, array_index);
        }
        return tap;
    }
    if (!car && GRID_FILTER == 5u) {
        // The tap of filter 2 shows the map's texels as steps. Four of them
        // overlap to a ramp of four texels.
        let texel = 1.0 / vec2<f32>(textureDimensions(view_bindings::directional_shadow_textures));
        var soft = sample_shadow_map_hardware(light_local.xy + vec2(-texel.x, -texel.y), light_local.z, array_index);
        soft += sample_shadow_map_hardware(light_local.xy + vec2(texel.x, -texel.y), light_local.z, array_index);
        soft += sample_shadow_map_hardware(light_local.xy + vec2(-texel.x, texel.y), light_local.z, array_index);
        soft += sample_shadow_map_hardware(light_local.xy + vec2(texel.x, texel.y), light_local.z, array_index);
        return soft * 0.25;
    }
    var radius = select(GRID_CAR_RADIUS, 0.0016, cockpit_car) * GRID_CAR_SOFT;
    if (!car) {
        let map_size = f32(textureDimensions(view_bindings::directional_shadow_textures).x);
        radius = GRID_WORLD_RADIUS[min(cascade_index, 2u) - 1u] / ((*cascade).texel_size * map_size);
    }
    radius *= GRID_SOFT;
    if (!car && GRID_EVEN == 1u) {
        return grid_even(light_local.xy, light_local.z, array_index, radius);
    }
    let angle = dot(floor(frag_coord_xy), GRID_ANGLE_STEP);
    if (car && GRID_FILTER == 6u) {
        let scale = radius * vec2(sin(angle), cos(angle));
        var taps = GRID_CAR_TAPS;
        var sum = sample_shadow_map_hardware(light_local.xy, light_local.z, array_index);
        let turns = min((*light).num_cascades * 7u, 7u);
        for (var i = 0u; i < turns; i++) {
            sum += sample_shadow_map_hardware(light_local.xy + scale * taps[i], light_local.z, array_index);
        }
        return sum * 0.125;
    }
    if (car && GRID_FILTER >= 3u) {
        // One kernel at the pixel's angle: 8 taps instead of 9 x 8.
        return grid_kernel(car, light_local.xy, light_local.z, array_index, angle, radius);
    }
    var lit = 0.0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let weight = f32((2 - abs(i)) * (2 - abs(j)));
            let step = angle + dot(vec2(f32(i), f32(j)), GRID_ANGLE_STEP);
            lit += weight * grid_kernel(car, light_local.xy, light_local.z, array_index, step, radius);
        }
    }
    return lit / 16.0;
}

fn grid_world_shadow(
    light_id: u32,
    frag_position: vec4<f32>,
    surface_normal: vec3<f32>,
    view_z: f32,
    frag_coord_xy: vec2<f32>,
) -> f32 {
    let light = &view_bindings::lights.directional_lights[light_id];
    let cascade_index = max(get_cascade_index(light_id, view_z), 1u);
    if (cascade_index >= (*light).num_cascades) {
        return 1.0;
    }
    var shadow = grid_cascade(light_id, cascade_index, frag_position, surface_normal, frag_coord_xy);
    let next_cascade_index = cascade_index + 1u;
    if (next_cascade_index < (*light).num_cascades) {
        // Bevy's overlap blend (the original's shadowFade1).
        let this_far_bound = (*light).cascades[cascade_index].far_bound;
        let next_near_bound = (1.0 - (*light).cascades_overlap_proportion) * this_far_bound;
        if (-view_z >= next_near_bound) {
            let next_shadow = grid_cascade(light_id, next_cascade_index, frag_position, surface_normal, frag_coord_xy);
            shadow = mix(shadow, next_shadow, (-view_z - next_near_bound) / (this_far_bound - next_near_bound));
        }
        return shadow;
    }
    // The original's shadowFade: the last cascade fades out from 30 % of
    // its range, in squared distance.
    let far_bound = (*light).cascades[cascade_index].far_bound;
    let near_bound = (1.0 - (*light).cascades_overlap_proportion) * (*light).cascades[cascade_index - 1u].far_bound;
    let start = near_bound + 0.3 * (far_bound - near_bound);
    let fade = saturate((view_z * view_z - start * start) / (far_bound * far_bound - start * start));
    return mix(shadow, 1.0, fade);
}

// Bevy's body, unused.
fn grid_bevy_fetch(
    light_id: u32,
    frag_position: vec4<f32>,
    surface_normal: vec3<f32>,
    view_z: f32,
    frag_coord_xy: vec2<f32>,
) -> f32 {
    let light = &view_bindings::lights.directional_lights[light_id];
    let cascade_index = get_cascade_index(light_id, view_z);

    if (cascade_index >= (*light).num_cascades) {
        return 1.0;
    }
";

const BEVY_IMPORT: &str = "sample_shadow_map, sample_shadow_map_pcss,\n";
const LAYOUT_IMPORT: &str = "sample_shadow_map, sample_shadow_map_pcss, sample_shadow_map_hardware,\n";

/// The mask filter: the shader group `csm_wedge_shadow` runs pass
/// `maskQuality` (shadowMaskQuality0..2, 0x72ECD0): medium (1) the `_0`
/// program, one centre tap per world cascade; high (2) `_1`, the 4-tap disc.
/// Low and ultra take high's. `GRID_SHADOW_FILTER=bevy` keeps Bevy's
/// filter, `GRID_SHADOW_FILTER=fast` takes medium's world tap and the car's
/// disc once without the smooth (docs/ANDROID_GPU.md 10) [research]. It was
/// the mobile default from F961 (−4.4 heavy GPU ms) until the owner's APK
/// 31a276ca: every phone run with it shows ~400 ms present stalls and flashing
/// frames, none of the 118 runs with filter 1 do. The phone now takes its
/// half `car_once` by default (4.3 GPU ms less, no visible change); the
/// desktop keeps the quality's filter, and `GRID_SHADOW_FILTER=original`
/// gives that on the phone too. `world_tap` is the other half [research].
/// `GRID_SHADOW_SOFT` scales the disc radii and
/// `GRID_SHADOW_CAR_SOFT` the car's again [research].
/// `GRID_SHADOW_BIAS=bevy` keeps Bevy's depth and normal bias instead of the
/// original's per-cascade depth offsets (comparisons).
/// The baked `GRID_FILTER` for a `GRID_SHADOW_FILTER` value: 0 Bevy, 1 high's
/// smoothed disc, 2 medium's world tap, 3 fast, 4 the car's disc once, 5 as 4
/// with the world by four overlapping taps (12 compares instead of 108), 6
/// `fast_loop`, 3's picture with its taps in loops.
fn filter_mode(choice: &str, quality: Quality, mobile: bool) -> u32 {
    match (choice, quality) {
        ("bevy", _) => 0,
        ("fast", _) => 3,
        ("world_tap", _) => 2,
        ("car_once", _) => 4,
        ("soft", _) => 5,
        ("fast_loop", _) => 6,
        (_, Quality::Medium) => 2,
        ("", _) if mobile => 4,
        (_, _) => 1,
    }
}

fn filter(quality: Quality) -> Filter {
    let choice = crate::dev::var("GRID_SHADOW_FILTER").unwrap_or_default();
    let scale = |name| crate::dev::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(1.0_f32);
    let mode = filter_mode(&choice, quality, crate::mobile::enabled());
    let bias = u32::from(!crate::dev::var("GRID_SHADOW_BIAS").is_ok_and(|v| v == "bevy"));
    (mode, scale("GRID_SHADOW_SOFT"), scale("GRID_SHADOW_CAR_SOFT"), bias, mode == 1 && even_world())
}

/// Filter mode, disc scale, car disc scale, bias mode, even world disc.
type Filter = (u32, f32, f32, u32, bool);

/// Whether the world cascades read the even disc: on a computer. Phones keep
/// the original's four points at the pixel's angle, which cost less, and
/// `GRID_SHADOW_TAPS=original` shows them on a computer (comparisons).
pub(crate) fn even_world() -> bool {
    !crate::mobile::enabled() && !crate::dev::var("GRID_SHADOW_TAPS").is_ok_and(|v| v == "original")
}

/// The points of a world cascade's disc, in disc radii (AUTHORED). The original
/// reads four points at an angle that changes from pixel to pixel and smooths
/// over 3 x 3 pixels, which leaves a faint hatched pattern in a shadow's edge.
/// Its trees cast through one plain card each, so such edges are rare. Ours cast
/// with every leaf (the owner's choice, row 252), and the pattern covered whole
/// cars. These points spread as widely as the original's over
/// all angles. The mask takes eight of them per pixel, in squares of 2 x 2
/// pixels: the smoothing weighs the four kinds equally, so the pattern is gone.
fn even_disc() -> [Vec2; 32] {
    // Root mean squares of the original's four points, over all angles.
    const SPREAD: Vec2 = Vec2::new(0.340, 0.240);
    let mean_square = (0..32).map(|i| ((i as f32 + 0.5) / 32.).powi(2)).sum::<f32>() / 32.;
    std::array::from_fn(|i| {
        let along = (i as f32 + 0.5) / 32. / mean_square.sqrt();
        SPREAD * std::f32::consts::SQRT_2 * along * Vec2::from_angle(i as f32 * 2.399_963)
    })
}

/// [`even_disc`] as the elements of a WGSL array; `wedge.wgsl` holds the same text.
fn even_disc_wgsl() -> String {
    even_disc().map(|p| format!("vec2f({:.3}, {:.3})", p.x, p.y)).join(", ")
}

/// The `[video] shadows` quality the layout runs with.
#[derive(Resource)]
struct LayoutQuality(Quality);

/// Metal benefits from literal indices into the constant tap arrays. Expand
/// just the taps, keeping the outer 3x3 tent, sampling order and weights.
/// Generate both paths from the same expression once at shader setup.
fn tap_sum(array: &str, count: u32, fixed: bool) -> String {
    let sample = |index: &str| {
        format!("lit += sample_shadow_map_hardware(uv + scale * {array}[{index}], depth, array_index);")
    };
    if fixed {
        (0..count).map(|i| sample(&i.to_string())).collect::<Vec<_>>().join("\n")
    } else {
        format!("for (var i = 0; i < {count}; i++) {{ {} }}", sample("i"))
    }
}

/// Bevy's `fetch_directional_shadow` with the layout's head, or why not.
fn patch(source: &str, (mode, soft, car_soft, bias, even): Filter, fixed: bool) -> Result<String, &'static str> {
    if source.matches(BEVY_FETCH).count() != 1 {
        return Err("pinned Bevy fetch_directional_shadow absent or ambiguous");
    }
    if source.matches(BEVY_IMPORT).count() != 1 {
        return Err("pinned Bevy shadow_sampling import absent or ambiguous");
    }
    let fetch = LAYOUT_FETCH
        .replace("GRID_CAR_SUM", &tap_sum("GRID_CAR_TAPS", 7, fixed))
        .replace("GRID_WORLD_SUM", &tap_sum("GRID_WORLD_TAPS", 4, fixed))
        .replace("GRID_EVEN_SUM", &tap_sum("GRID_EVEN_TAPS", 32, fixed))
        .replace("GRID_EVEN_DISC", &even_disc_wgsl())
        .replace("GRID_EVEN_VALUE", &u32::from(even).to_string())
        .replace("GRID_FILTER_VALUE", &mode.to_string())
        .replace("GRID_SOFT_VALUE", &format!("{soft:?}"))
        .replace("GRID_CAR_SOFT_VALUE", &format!("{car_soft:?}"))
        .replace("GRID_BIAS_VALUE", &bias.to_string());
    Ok(source.replacen(BEVY_IMPORT, LAYOUT_IMPORT, 1).replacen(BEVY_FETCH, &fetch, 1))
}

/// The change of Bevy's shadow module alone, for the shader compile test.
#[cfg(test)]
pub(crate) fn patch_for_test(world: &mut World) {
    use bevy::ecs::system::RunSystemOnce;
    world.insert_resource(LayoutQuality(Quality::default()));
    world.run_system_once(patch_shader).unwrap();
}

fn patch_shader(
    mut shaders: ResMut<Assets<Shader>>,
    quality: Res<LayoutQuality>,
    adapter: Option<Res<bevy::render::renderer::RenderAdapterInfo>>,
    mut done: Local<bool>,
) {
    if *done {
        return;
    }
    let targets: Vec<_> = shaders
        .iter()
        .filter_map(|(id, shader)| {
            matches!(&shader.import_path, ShaderImport::Custom(path) if path == "bevy_pbr::shadows")
                .then_some(id)
        })
        .collect();
    if targets.is_empty() {
        return;
    }
    *done = true;
    if targets.len() != 1 {
        eprintln!("shadow_layout patched=false reason=ambiguous-shader-library");
        return;
    }
    let mut shader = shaders.get_mut(targets[0]).expect("selected shader exists");
    let Source::Wgsl(source) = &shader.source else {
        eprintln!("shadow_layout patched=false reason=not-wgsl");
        return;
    };
    let (mode, soft, car_soft, bias, even) = filter(quality.0);
    let fixed = cfg!(target_os = "macos")
        && adapter.is_some_and(|info| info.backend == wgpu::Backend::Metal)
        && !crate::dev::var("GRID_METAL_SHADOW_TAPS").is_ok_and(|v| v == "0");
    match patch(source, (mode, soft, car_soft, bias, even), fixed) {
        Ok(source) => {
            shader.source = Source::Wgsl(source.into());
            println!("shadow_layout patched=true bevy=0.19.1 maps=3 car_map=cascade0 filter={mode} soft={soft} car_soft={car_soft} bias={bias} even_world={even} fixed_taps={fixed}");
        }
        Err(error) => eprintln!("shadow_layout patched=false reason={error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn track_world_far_admits_only_default_authored_track_shadows() {
        use super::super::{camera::OwnCar, graphics};

        for preset in [graphics::Preset::Baseline, graphics::Preset::Enhanced] {
            let mut graphics = graphics::Settings { preset, ..default() };
            let default_config = graphics.cascades();
            let range = TrackWorldFar::for_sun(true, true, &graphics).unwrap();
            assert_eq!(range.for_view(OwnCar::Whole), 227.);
            assert_eq!(range.for_view(OwnCar::Hidden), 227.);
            assert_eq!(range.for_view(OwnCar::Interior), 252.);
            assert!(TrackWorldFar::for_sun(false, true, &graphics).is_none());
            assert!(TrackWorldFar::for_sun(true, false, &graphics).is_none());
            graphics.shadow_quality = Quality::Off;
            assert!(TrackWorldFar::for_sun(true, true, &graphics).is_none());
            graphics.shadow_quality = Quality::High;
            assert!(graphics.shadow_distance("NaN").is_err());
            assert!(TrackWorldFar::for_sun(true, true, &graphics).is_some());

            graphics.shadow_distance("250").unwrap();
            assert!(TrackWorldFar::for_sun(true, true, &graphics).is_none());
            assert_eq!(graphics.shadow_layout_far(), 252.);
            assert_eq!(graphics.cascades().bounds, default_config.bounds);
            graphics.shadow_distance("1000").unwrap();
            assert!(TrackWorldFar::for_sun(true, true, &graphics).is_none());
            if graphics.enhanced() {
                assert_eq!(graphics.shadow_layout_far(), 1002.);
                let far = *graphics.cascades().bounds.last().unwrap();
                assert!((far - 1000.).abs() < 0.001);
            } else {
                assert_eq!(graphics.shadow_layout_far(), 252.);
                assert_eq!(graphics.cascades().bounds, default_config.bounds);
            }
        }
    }

    #[test]
    fn track_world_far_follows_the_shown_view_before_bevy_builds_cascades() {
        use super::super::{camera, cockpit::Cockpit, graphics, source_light_trial::SourceSun};
        use grid_formats::vehicle_views::{Kind, View, Views};

        #[derive(Resource, Default)]
        struct Observed(Vec<CascadeShadowConfig>);

        let view = |kind, ident: &str| View {
            kind,
            ident: ident.into(),
            reverse: None,
            hidden: false,
            transition: "switch".into(),
            transition_speed: 0.4,
            transition_strength: 0.,
            parameters: Vec::new(),
        };
        let views = camera::Views::from_definition(&Views {
            name: "test".into(),
            views: vec![view(Kind::Chase, "chase_close"), view(Kind::Head, "head-cam")],
        })
        .unwrap();
        let mut app = App::new();
        app.insert_resource(camera::Cameras::new(views, "chase_close", None))
            .init_resource::<Assets<Shader>>()
            .init_resource::<DirectionalLightShadowMap>()
            .init_resource::<Observed>();
        install(&mut app, Quality::High, None);

        let range = TrackWorldFar::for_sun(true, true, &graphics::Settings::default()).unwrap();
        app.insert_resource(range);
        let sun = app.world_mut().spawn((SourceSun, config(227.))).id();
        let other = app.world_mut().spawn(config(252.)).id();
        app.add_systems(
            PostUpdate,
            (move |configs: Query<&CascadeShadowConfig>, mut observed: ResMut<Observed>| {
                observed.0.push(configs.get(sun).unwrap().clone());
                assert_eq!(configs.get(other).unwrap().bounds, config(252.).bounds);
            })
            .in_set(SimulationLightSystems::UpdateDirectionalLightCascades),
        );

        let show = |app: &mut App, index, tick| {
            let mut cameras = app.world_mut().resource_mut::<camera::Cameras>();
            cameras.current = index;
            cameras.frame(
                &camera::Sample::moving(Mat4::IDENTITY, Vec3::ZERO, tick, 0),
                false,
                camera::Look::default(),
                |view| view,
            );
        };
        show(&mut app, 0, 0);
        app.update();
        show(&mut app, 1, 1);
        app.update(); // Head-cam without a loaded cockpit stays outside.
        app.init_resource::<Cockpit>();
        app.update();
        show(&mut app, 0, 2);
        app.update();
        show(&mut app, 1, 3);
        let cut = CascadeShadowConfig {
            bounds: vec![6., 24., 60.],
            ..config(227.)
        };
        *app.world_mut().get_mut::<CascadeShadowConfig>(sun).unwrap() = cut.clone();
        app.update(); // A performance cut is left alone.
        *app.world_mut().get_mut::<CascadeShadowConfig>(sun).unwrap() = config(227.);
        app.update(); // Restoring the authored layout uses the current view.

        let observed = &app.world().resource::<Observed>().0;
        let expected = [config(227.), config(227.), config(252.), config(227.), cut, config(252.)];
        assert_eq!(observed.len(), expected.len());
        for (actual, expected) in observed.iter().zip(expected) {
            assert_eq!(actual.bounds, expected.bounds);
            assert_eq!(actual.minimum_distance, expected.minimum_distance);
            assert_eq!(actual.overlap_proportion, expected.overlap_proportion);
        }
    }

    #[test]
    fn the_phone_smooths_the_car_once_and_fast_stays_a_switch() {
        // The phone does not default to fast (present stalls on Adreno 740).
        for q in [Quality::Low, Quality::High, Quality::Ultra] {
            assert_eq!(filter_mode("", q, false), 1);
            assert_eq!(filter_mode("", q, true), 4);
            for mobile in [false, true] {
                assert_eq!(filter_mode("original", q, mobile), 1);
            }
        }
        for mobile in [false, true] {
            let mode = |choice, quality| filter_mode(choice, quality, mobile);
            assert_eq!(mode("", Quality::Medium), 2);
            assert_eq!(mode("original", Quality::Medium), 2);
            assert_eq!(mode("fast", Quality::High), 3);
            assert_eq!(mode("bevy", Quality::High), 0);
            assert_eq!(mode("world_tap", Quality::Low), 2);
            assert_eq!(mode("car_once", Quality::Low), 4);
            assert_eq!(mode("soft", Quality::Low), 5);
            assert_eq!(mode("fast_loop", Quality::Low), 6);
        }
    }

    #[test]
    fn quality_reads_the_original_options() {
        assert_eq!(Quality::parse("High"), Ok(Quality::High));
        assert_eq!(Quality::default().map_size(), Some(2048));
        assert_eq!(Quality::default_for(false), Quality::High);
        assert_eq!(Quality::default_for(true).map_size(), Some(512));
        assert_eq!(Quality::parse("medium").unwrap().map_size(), Some(1024));
        assert_eq!(Quality::parse("low").unwrap().map_size(), Some(512));
        assert_eq!(Quality::parse("ultra").unwrap().map_size(), Some(4096));
        assert_eq!(Quality::parse("off").unwrap().map_size(), None);
        assert!(Quality::parse("epic").is_err());
    }

    #[test]
    fn people_cast_with_high_and_ultra_on_a_computer_only() {
        for (level, computer) in
            [("off", false), ("low", false), ("medium", false), ("high", true), ("ultra", true)]
        {
            let quality = Quality::parse(level).unwrap();
            assert_eq!(quality.people_cast(false), computer, "{level} on a computer");
            assert!(!quality.people_cast(true), "{level} on the phone");
        }
        assert!(Quality::default_for(false).people_cast(false));
        assert!(!Quality::default_for(true).people_cast(true));
    }

    #[test]
    fn world_cascades_start_at_the_near_distance() {
        let config = config(252.);
        assert_eq!(config.bounds.len(), 3);
        // Bevy's near bound of cascade 1 is (1 - overlap) * bound 0.
        assert!(((1. - config.overlap_proportion) * config.bounds[0] - NEAR).abs() < 1e-6);
        assert!(((1. - config.overlap_proportion) * config.bounds[1] - 60.8).abs() < 1e-4);
        assert_eq!(config.bounds[2], 252.);
    }

    #[test]
    fn fixed_taps_preserve_the_kernel_and_tent() {
        let source = format!("{BEVY_IMPORT}{BEVY_FETCH}");
        let layout = (1, 1., 1., 1, true);
        let mut expanded = patch(&source, layout, false).unwrap();
        let fixed = patch(&source, layout, true).unwrap();
        for (array, count) in [("GRID_CAR_TAPS", 7), ("GRID_WORLD_TAPS", 4), ("GRID_EVEN_TAPS", 32)] {
            let loop_body = tap_sum(array, count, false);
            assert_eq!(expanded.matches(&loop_body).count(), 1);
            let taps = (0..count)
                .map(|i| format!("lit += sample_shadow_map_hardware(uv + scale * {array}[{i}], depth, array_index);"))
                .collect::<Vec<_>>();
            expanded = expanded.replace(&loop_body, &taps.join("\n"));
        }
        assert_eq!(fixed, expanded);
        assert!(fixed.contains("lit = sample_shadow_map_hardware(uv, depth, array_index);"));
        assert!(fixed.contains("return lit / 16.0;"));
        assert!(!fixed.contains("_TAPS[i]"));
    }

    #[test]
    fn the_even_disc_spreads_like_the_originals_and_leaves_no_pixel_pattern() {
        let disc = even_disc();
        let taps = [[-0.05041, 0.07565], [-0.27166, -0.02413], [0.35677, -0.28165], [-0.50959, -0.38115]];
        for axis in 0..2 {
            let wanted = taps.iter().map(|t: &[f32; 2]| t[axis] * t[axis]).sum::<f32>() / 4.;
            let found = disc.iter().map(|p| p[axis] * p[axis]).sum::<f32>() / 32.;
            assert!((found / wanted - 1.).abs() < 0.1, "axis {axis}: {found} for {wanted}");
            assert!((disc.iter().map(|p| p[axis]).sum::<f32>() / 32.).abs() < 0.02);
        }
        assert!(disc.iter().all(|p| p.length() < 0.9));
        // The car's screen mask reads the same points.
        let plain = |text: &str| text.split_whitespace().collect::<String>();
        let mask = plain(include_str!("car_reflection_overlay/day_mask/wedge.wgsl"));
        assert!(mask.contains(&format!("EVEN_TAPS=array({},);", plain(&even_disc_wgsl()))));
        // csm_smooth over squares of 2 x 2 kinds: each kind has a quarter.
        for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let mut weight = [0; 4];
            for (i, j) in (-1..=1).flat_map(|i| (-1..=1).map(move |j| (i, j))) {
                weight[(((x + i) & 1) + 2 * ((y + j) & 1)) as usize] += (2 - i32::abs(i)) * (2 - i32::abs(j));
            }
            assert_eq!(weight, [4; 4]);
        }
        let source = format!("{BEVY_IMPORT}{BEVY_FETCH}");
        assert!(patch(&source, (1, 1., 1., 1, true), false).unwrap().contains("const GRID_EVEN: u32 = 1u;"));
        assert!(patch(&source, (4, 1., 1., 1, false), false).unwrap().contains("const GRID_EVEN: u32 = 0u;"));
    }

    #[test]
    fn the_patch_replaces_one_exact_head() {
        let source = format!("{BEVY_IMPORT}before\n{BEVY_FETCH}    var shadow = 1.0;\n    return shadow;\n}}\nafter");
        let patched = patch(&source, (1, 1., 1., 1, true), false).unwrap();
        assert!(patched.contains("fn grid_world_shadow("));
        assert!(patched.contains("return min(car, world);"));
        assert!(patched.contains(LAYOUT_IMPORT));
        assert!(!patched.contains("_VALUE"));
        assert!(patch(&patched, (1, 1., 1., 1, true), false).is_err());
        assert!(patch(&format!("{BEVY_IMPORT}{BEVY_FETCH}{BEVY_FETCH}"), (1, 1., 1., 1, true), false).is_err());
        assert!(patch(BEVY_FETCH, (1, 1., 1., 1, true), false).is_err());
    }


    #[test]
    fn focus_casters_never_leak_into_world_cascades() {
        use bevy::camera::visibility::VisibleMeshEntities;
        let mut app = App::new();
        app.init_resource::<CarCasters>().add_systems(Update, car_casters);
        let world = app.world_mut();
        let views = [world.spawn_empty().id(), world.spawn_empty().id()];
        let owned = [world.spawn_empty().id(), world.spawn_empty().id()];
        let door = world.spawn(super::super::cockpit::focus_lod::ComponentCaster).id();
        world.entity_mut(owned[1]).insert(super::super::cockpit::ownership::FocusCaster);
        world.resource_mut::<CarCasters>().entities.insert(door);
        let other = [world.spawn_empty().id(), world.spawn_empty().id()];
        let sun = world.spawn((CascadesVisibleEntities::default(), super::super::source_light_trial::SourceSun)).id();
        use super::super::cockpit::ownership::ExteriorCaster;
        world.entity_mut(owned[0]).insert((ExteriorCaster, InheritedVisibility::VISIBLE));
        world.entity_mut(other[1]).insert((ExteriorCaster, InheritedVisibility::VISIBLE));
        let rear = world.spawn((ExteriorCaster, InheritedVisibility::VISIBLE)).id();
        let hidden = world.spawn((ExteriorCaster, InheritedVisibility::HIDDEN)).id();
        let excluded = world.spawn((ExteriorCaster, InheritedVisibility::VISIBLE, bevy::light::NotShadowCaster)).id();
        world.resource_mut::<CarCasters>().entities.extend([rear, hidden, excluded]);
        world.resource_mut::<CarCasters>().entities.extend(owned);
        for (active, cockpit) in [(true, Some(views[0])), (false, Some(views[0])), (true, None), (true, Some(views[1]))] {
            app.world_mut().resource_mut::<CarCasters>().cockpit_viewer = cockpit;
            let world = app.world_mut();
            world.resource_mut::<CarCasters>().active = active;
            let mut lists = world.get_mut::<CascadesVisibleEntities>(sun).unwrap();
            for view in views {
                lists.entities.insert(view, (0..3).map(|_| VisibleMeshEntities {
                    entities: [owned[0], other[0], owned[1], door, other[1]].to_vec(),
                }).collect());
            }
            app.update();
            let found = app.world().get::<CascadesVisibleEntities>(sun).unwrap();
            let casters = app.world().resource::<CarCasters>();
            let shell = active && cockpit.is_some();
            assert_eq!(casters.envelope_light, shell.then_some(sun));
            assert_eq!(casters.envelope.as_slice(), if shell { &owned[..1] } else { &[][..] });
            let full = if shell { HashSet::from([owned[0], rear]) } else { HashSet::new() };
            assert_eq!(casters.exterior.iter().copied().collect::<HashSet<_>>(), full);
            for view in views {
                let [car, near, far] = found.entities[&view].as_slice() else {
                    panic!("expected exactly three cascades");
                };
                let interior = [owned[1], door];
                let expected_car = if !active { &[][..] } else if Some(view) == cockpit { &interior } else { &owned };
                assert_eq!(car.entities.as_slice(), expected_car);
                assert_eq!(near.entities, other);
                assert_eq!(far.entities, other);
            }
        }
    }

    #[test]
    fn exterior_projection_covers_rear_and_follows_the_eye_without_moving_the_shadow() {
        let body = Vec3A::new(-120., 8., 530.);
        let points = [
            body + Vec3A::new(-0.9, 0.1, -2.2),
            body + Vec3A::new(0.9, 1.4, 2.2),
            body + Vec3A::new(1.7, 0.8, 1.5),
        ];
        let rotation = Quat::from_rotation_y(0.81) * Quat::from_rotation_x(-0.51);
        let eye = body + Vec3A::new(0.2, 1.1, 0.);
        let moved = eye + Vec3A::new(-0.3, 0.1, -0.5);
        let a = exterior_projection(&points, rotation, eye).unwrap();
        let b = exterior_projection(&points, rotation, moved).unwrap();
        for p in points {
            let clip = a.transform_point3a(p - eye);
            assert!(clip.x.abs() < 1. && clip.y.abs() < 1. && (0.0..1.0).contains(&clip.z));
            assert!(clip.abs_diff_eq(b.transform_point3a(p - moved), 2e-6));
            let nearer = a.transform_point3a(p - eye + rotation * Vec3A::Z);
            assert!(nearer.z > clip.z && (nearer - clip).truncate().length() < 2e-6);
        }
        assert!(exterior_projection(&[], rotation, eye).is_none());
        assert!(exterior_projection(&[Vec3A::NAN], rotation, eye).is_none());
    }

    #[test]
    fn car_cascade_holds_the_car_and_the_ground_below() {
        // Light straight down (light space -Z = world -Y).
        let world_from_light = Mat4::from_quat(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2));
        let car: Vec<Vec3A> = [-1., 1.]
            .into_iter()
            .flat_map(|x| [0., 1.4].map(move |y| (x, y)))
            .flat_map(|(x, y)| [-2.3, 2.3].map(move |z| Vec3A::new(x + 100., y, z - 40.)))
            .collect();
        let cascade = car_cascade(&car, world_from_light, 2048.);
        let clip = |p: Vec3A| cascade.clip_from_world.project_point3(p.into());
        for p in &car {
            let c = clip(*p);
            assert!(c.x.abs() <= 1. && c.y.abs() <= 1. && (0. ..=1.).contains(&c.z), "{p} -> {c}");
        }
        // The road under the car is inside, a point 60 m below is not.
        let road = clip(Vec3A::new(100., -0.1, -40.));
        assert!((0. ..=1.).contains(&road.z));
        assert!(clip(Vec3A::new(100., -60., -40.)).z < 0.);
        // Whole metres: 4.6 m + margins -> 6 m.
        assert_eq!(cascade.texel_size, 6. / 2048.);
    }

    #[test]
    fn rectangular_fit_rebounds_rotated_corners_with_padding() {
        let points = [-1., 1.]
            .into_iter()
            .flat_map(|x| [-2., 2.].map(move |y| Vec3A::new(x, y, 0.5)))
            .collect::<Vec<_>>();
        let light = Mat4::from_rotation_z(std::f32::consts::FRAC_PI_6);
        let cascade = rectangular_car_cascade(&points, light, 2048.);
        let clip = cascade.clip_from_cascade;
        // A 2 by 4 rectangle rotated by 30 degrees in the light plane.
        let expected = Vec2::new(3_f32.sqrt() + 2. + 0.18, 1. + 2. * 3_f32.sqrt() + 0.18);
        let actual = Vec2::new(2. / clip.x_axis.x, 2. / clip.y_axis.y);
        assert!(actual.abs_diff_eq(expected, 1e-6));
        assert!(points.iter().all(|p| {
            let clip = cascade.clip_from_world.project_point3((*p).into());
            clip.x.abs() < 1. && clip.y.abs() < 1. && (0. ..=1.).contains(&clip.z)
        }));
    }

    /// 300 frames in which parts come, go, fall off and change their parent:
    /// the kept lists give the same car and cascade as a search each frame.
    #[test]
    fn kept_parts_give_the_same_car_as_a_search_each_frame() {
        use bevy::ecs::system::RunSystemOnce;
        let mut apps = [true, false].map(|kept| {
            let mut app = App::new();
            app.insert_resource(DirectionalLightShadowMap { size: 2048 })
                .insert_resource(CarFit::MeshRectangular)
                .init_resource::<CarCasters>();
            if kept {
                app.add_systems(Update, car_map);
            }
            let viewer = app.world_mut().spawn((crate::ViewerCamera, GlobalTransform::from_translation(Vec3::Z * 6.))).id();
            let mut cascades = Cascades::default();
            cascades.cascades.insert(viewer, vec![Cascade::default(); 3]);
            let sun = app.world_mut().spawn((GlobalTransform::IDENTITY, cascades)).id();
            (app, viewer, sun, Vec::new())
        });
        let mut state = 3u32;
        let mut random = move |n: usize| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) as usize % n
        };
        let (mut same, mut sizes) = (0, std::collections::BTreeSet::new());
        let mut before = Vec::new();
        for frame in 0..300 {
            let edits = if frame == 0 { 30 } else if frame % 3 == 0 { 1 + random(2) } else { 0 };
            for _ in 0..edits {
                let (kind, value) = (random(8), random(40) as f32 * 0.1 - 2.);
                let count = apps[0].3.len();
                let (a, b) = (random(count.max(1)), random(count.max(1)));
                for (app, _, _, parts) in &mut apps {
                    let world = app.world_mut();
                    if count < 20 || kind == 0 {
                        let part = world.spawn((GlobalTransform::from_translation(Vec3::X * value), Aabb { center: Vec3A::ZERO, half_extents: Vec3A::ONE })).id();
                        if value > 0. {
                            world.entity_mut(part).insert(crate::track_surface::SourcePart("car0/fixture".into()));
                        }
                        if value > 1.5 {
                            world.entity_mut(part).insert(crate::exterior_driver::PlayerDriver);
                        }
                        parts.push(part);
                        continue;
                    }
                    if [a, b].iter().any(|&i| world.get_entity(parts[i]).is_err()) {
                        continue;
                    }
                    match kind {
                        // Only a later part goes below an earlier one: no circle.
                        1 | 2 if a > b => _ = world.entity_mut(parts[a]).insert(ChildOf(parts[b])),
                        3 => _ = world.entity_mut(parts[a]).remove::<ChildOf>(),
                        4 if value > 1. => world.entity_mut(parts[a]).despawn(),
                        5 => *world.get_mut::<GlobalTransform>(parts[a]).unwrap() = GlobalTransform::from_translation(Vec3::X * value * 20.),
                        6 => _ = world.entity_mut(parts[a]).remove::<Aabb>(),
                        7 => _ = world.entity_mut(parts[a]).remove::<crate::track_surface::SourcePart>(),
                        _ => {}
                    }
                }
            }
            apps[0].0.update();
            apps[1].0.world_mut().run_system_once(car_map).unwrap();
            let [kept, searched] = apps.each_ref().map(|(app, viewer, sun, _)| {
                let world = app.world();
                let mut car: Vec<Entity> = world.resource::<CarCasters>().entities.iter().copied().collect();
                car.sort_unstable();
                (car, world.get::<Cascades>(*sun).unwrap().cascades[viewer][0].clip_from_world)
            });
            assert_eq!(kept, searched, "frame {frame}");
            same += usize::from(kept.0 == before);
            sizes.insert(kept.0.len());
            before = kept.0;
        }
        assert!(same > 150 && sizes.len() > 5, "{same} {sizes:?}");
    }

    /// Row 669: a bumper left on the road took the car's shadow with it.
    #[test]
    fn a_lost_part_far_behind_does_not_take_the_cars_shadow() {
        let mut app = App::new();
        app.insert_resource(DirectionalLightShadowMap { size: 2048 })
            .insert_resource(CarFit::Authored)
            .init_resource::<CarCasters>()
            .add_systems(Update, car_map);
        let world = app.world_mut();
        let viewer = world.spawn((crate::ViewerCamera, GlobalTransform::from_translation(Vec3::Z * 6.))).id();
        let part = |x: f32| {
            (
                crate::track_surface::SourcePart("car0/fixture".into()),
                GlobalTransform::from_translation(Vec3::X * x),
                Aabb { center: Vec3A::ZERO, half_extents: Vec3A::ONE },
            )
        };
        world.spawn_batch([part(-1.), part(0.), part(1.)]);
        let mut cascades = Cascades::default();
        cascades.cascades.insert(viewer, vec![Cascade::default(); 3]);
        let sun = world.spawn((GlobalTransform::IDENTITY, cascades)).id();
        let fit = |app: &mut App| {
            app.update();
            let world = app.world();
            assert!(world.resource::<CarCasters>().active);
            world.get::<Cascades>(sun).unwrap().cascades[&viewer][0].clip_from_world
        };
        let whole = fit(&mut app);
        assert_ne!(whole, Mat4::ZERO);
        let bumper = app.world_mut().spawn(part(-3.)).id();
        fit(&mut app);
        assert!(app.world().resource::<CarCasters>().owns(bumper), "a loose part on the car is the car's");
        for lost in [-20., -150., -4000.] {
            *app.world_mut().get_mut::<GlobalTransform>(bumper).unwrap() = GlobalTransform::from_translation(Vec3::X * lost);
            assert_eq!(fit(&mut app), whole, "a part {lost} m away");
            assert!(!app.world().resource::<CarCasters>().owns(bumper), "it casts in the world's cascades");
        }
        // The camera's own distance still switches the map off.
        *app.world_mut().get_mut::<GlobalTransform>(viewer).unwrap() = GlobalTransform::from_translation(Vec3::Z * 60.);
        app.update();
        assert!(!app.world().resource::<CarCasters>().active);
    }

    #[test]
    fn authored_raster_clears_and_recovers_across_car_map_fallbacks() {
        let endpoint_bytes: Vec<_> = [-1.0_f32, -0.5, -2.0, 1.0, 1.0, 2.0]
            .into_iter()
            .flat_map(f32::to_be_bytes)
            .collect();
        let tree = pssg::Tree::new(
            pssg::Pssg {
                declared_size: 0,
                schema: [(1, b"NODE".as_slice()), (2, b"BOUNDINGBOX".as_slice())]
                    .into_iter()
                    .map(|(id, name)| pssg::ElementDefinition { id, name, attributes: vec![] })
                    .collect(),
                attribute_count: 0,
                root_id: 1,
                root_offset: 0,
                root_attributes: vec![],
                root_payload: 0..0,
            },
            vec![
                pssg::Node {
                    id: 1, offset: 0, parent: None,
                    attributes: vec![], children: vec![1], data: None,
                },
                pssg::Node {
                    id: 2, offset: 0, parent: Some(0),
                    attributes: vec![], children: vec![], data: Some(&endpoint_bytes),
                },
            ],
        );
        let authored = grid_formats::scene::read_authored_bounds(&tree).unwrap().unwrap();
        let mut app = App::new();
        app.insert_resource(DirectionalLightShadowMap { size: 2048 })
            .insert_resource(CarFit::Authored)
            .init_resource::<CarCasters>()
            .add_systems(Update, car_map);
        let world = app.world_mut();
        let viewer = world.spawn((crate::ViewerCamera, GlobalTransform::IDENTITY)).id();
        let car = world.spawn((
            crate::track_surface::SourcePart("car0/fixture".into()),
            GlobalTransform::IDENTITY,
            Aabb { center: Vec3A::ZERO, half_extents: Vec3A::ONE },
        )).id();
        world.insert_resource(VehicleFit { exterior: Some(authored), anchor: Mat4::IDENTITY });
        let world_clips = [Mat4::from_scale(Vec3::splat(0.25)), Mat4::from_scale(Vec3::splat(0.125))];
        let mut cascades = Cascades::default();
        cascades.cascades.insert(viewer, std::iter::once(Cascade::default())
            .chain(world_clips.map(|clip_from_world| Cascade { clip_from_world, ..default() }))
            .collect());
        let sun = world.spawn((GlobalTransform::IDENTITY, cascades)).id();
        let mut authored_remap = None;
        for (bounds, distance) in [
            (Some(authored), 0.0),
            (None, 0.0),
            (Some(authored), 0.0),
            (Some(authored), CAR_MAP_CAMERA_LIMIT + 1.0),
            (Some(authored), 0.0),
        ] {
            let world = app.world_mut();
            world.resource_mut::<VehicleFit>().exterior = bounds;
            *world.get_mut::<GlobalTransform>(viewer).unwrap() =
                GlobalTransform::from_translation(Vec3::X * distance);
            app.update();

            let world = app.world();
            let remap = *world.get::<FirstCascadeRasterDepth>(sun).unwrap();
            let list = &world.get::<Cascades>(sun).unwrap().cascades[&viewer];
            assert_eq!([list[1].clip_from_world, list[2].clip_from_world], world_clips);
            assert!(world.resource::<CarCasters>().entities.contains(&car));
            if distance > CAR_MAP_CAMERA_LIMIT {
                assert_eq!(list[0].clip_from_world, Mat4::ZERO);
                assert!(!world.resource::<CarCasters>().active);
                assert_eq!(remap, FirstCascadeRasterDepth::default());
            } else {
                assert_ne!(list[0].clip_from_world, Mat4::ZERO);
                assert!(world.resource::<CarCasters>().active);
                if bounds.is_some() {
                    assert_ne!(remap, FirstCascadeRasterDepth::default());
                    assert_eq!(remap, *authored_remap.get_or_insert(remap));
                } else {
                    assert_eq!(remap, FirstCascadeRasterDepth::default());
                }
            }
        }
    }

    #[test]
    fn authored_raster_uses_model_diagonal_and_preserves_receiver_box_and_xy() {
        let min = Vec3A::new(-2., -1., -4.);
        let max = Vec3A::new(1., 3., 8.);
        let model_corners = std::array::from_fn(|i| {
            [
                if i & 1 == 0 { min.x } else { max.x },
                if i & 2 == 0 { min.y } else { max.y },
                if i & 4 == 0 { min.z } else { max.z },
            ]
        });
        let model = Mat4::from_scale_rotation_translation(
            Vec3::new(0.5, 1.25, 1.5),
            Quat::from_rotation_y(0.43),
            Vec3::new(145., 8., -81.),
        );
        let bounds = AuthoredCarBox::new(model_corners, model).unwrap();
        let light = Mat4::from_quat(Quat::from_rotation_x(-0.9) * Quat::from_rotation_y(0.2));
        let cascade = rectangular_car_cascade(&bounds.corners, light, 2048.);
        let membership = cascade.clip_from_world;
        let raster_depth = bounds.raster_depth(&cascade);
        let raster = raster_depth.project(membership);
        let raster_view = raster_depth.project(cascade.clip_from_cascade);

        assert_eq!(bounds.model_diagonal, 13.);
        assert!((raster_view.z_axis.z.recip() - 250.).abs() < 1e-4);
        let midpoint = model.transform_point3a(Vec3A::new(-0.5, 1., 2.));
        let along_light = Vec3A::from(light.z_axis.truncate());
        let z = |clip: Mat4, distance: f32| (clip * (midpoint + along_light * distance).extend(1.)).z;
        assert!((z(raster, 13.) - 1.).abs() < 1e-6);
        assert!((z(raster, 0.) - (1. - 13. / 250.)).abs() < 1e-6);
        assert!(z(raster, 13. - 250.).abs() < 1e-6);
        assert!(z(membership, -100.) < 0. && z(raster, -100.) > 0.);
        for row in [0, 1, 3] {
            assert_eq!(
                raster.row(row).to_array().map(f32::to_bits),
                membership.row(row).to_array().map(f32::to_bits),
            );
            assert_eq!(
                raster_view.row(row).to_array().map(f32::to_bits),
                cascade.clip_from_cascade.row(row).to_array().map(f32::to_bits),
            );
        }
        assert_eq!(
            FirstCascadeRasterDepth::default().project(membership).to_cols_array().map(f32::to_bits),
            membership.to_cols_array().map(f32::to_bits),
        );
    }
}
