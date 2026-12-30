//! The player's cockpit (F618, docs/CAMERA_VIEWS.md "Own car per view"):
//! `interiors/<stem>/int_<stem>.pssg`, loaded for the player only as the
//! original's race loader does (0x6138D0, `n12` when the car has none),
//! placed on the model frame like the body (its Scene Root is the identity)
//! and drawn through the car's material path. Which parts of the player car
//! a view draws is [`crate::camera::OwnCar`]. The rear-view mirror renders
//! the scene behind the car into its own target (docs/COCKPIT.md "Mirror").
use super::{Car, Part, read};
use bevy::{
    asset::RenderAssetUsages,
    camera::{
        Exposure, Hdr, RenderTarget,
        primitives::{Aabb, Frustum},
        visibility::RenderLayers,
    },
    core_pipeline::tonemapping::Tonemapping,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::TextureFormat,
};
use grid_formats::{interior, material, mesh, pssg, scene, texture};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    path::Path,
};

pub(crate) mod focus_lod;
pub(crate) mod lining;
pub(crate) mod ownership;
mod standing;
pub(crate) mod surface;
pub(crate) mod windscreen;

/// Joint prefix of the cockpit's parts (each part's RENDERNODE follows).
pub const JOINT: &str = "interior/";

/// The layer of the cockpit's parts: the driving camera and the sun take
/// it, the mirror does not (0x5EA6A0 draws no interior).
pub const LAYER: usize = 28;

/// The exterior nodes the cockpit view keeps, without the `x0_` prefix as
/// `damage_parts::Joint` holds them, and the cockpit's frame relative to the body.
#[derive(Resource, Clone, Debug, Default)]
pub struct Cockpit {
    pub active: Vec<String>,
    /// Authored exterior components submitted with the cockpit root after the depth clear.
    pub(crate) shadow_components: BTreeSet<String>,
    pub(crate) shadow_sections: focus_lod::Prepared,
    /// Additional exterior joints for the wide main view. The mirror keeps
    /// the visibility it had with the source active-node list.
    pub(crate) surround: BTreeSet<String>,
    pub anchor: Mat4,
    pub(crate) shadow_bounds: Option<scene::AuthoredBounds>,
    /// The interior clips (steering wheel, pedals, levers), when the
    /// cockpit has its animation set.
    pub interior: Option<crate::interior_anim::Interior>,
    /// The dash displays (docs/COCKPIT.md "Gauges").
    pub dash: crate::dash::Dash,
    /// The driver (docs/COCKPIT.md "Driver").
    pub driver: Option<crate::driver::Driver>,
    /// The gear and handbrake reaches (docs/COCKPIT.md "Gear and
    /// handbrake"), when the car has a `vehicle_interior` row and a driver.
    pub reach: Option<crate::reach::Reach>,
    /// The 9E99B0 slots of each cockpit joint (`interior/<node id>`) that
    /// sits in one ([`Slots`]).
    pub slots: BTreeMap<String, Slots>,
    surface: surface::Prepared,
    panes: windscreen::Prepared,
}

/// The cockpit nodes 9E99B0 hides when glass breaks, plus a rear-windscreen
/// slot for an interior that supplies one. 0x99D490 finds the original nodes
/// by exact id, and hiding a node hides its subtree [D]. Each slot names the window record
/// (0x4E..0x53, `loose_parts::WINDOWS`) whose smashed state (8F5680 state 2)
/// hides it. 9E99B0 also hides `int_rearview_mirror` while window 0x51's
/// part record is detached (states 4, 5); the port has no detached window,
/// so only the smashed state applies here.
pub const SLOTS: [(&str, &str); 9] = [
    ("int_rearview_mirror", "window_f"),
    ("int_wiper_fl", "window_f"),
    ("int_wiper_fr", "window_f"),
    ("int_window_f", "window_f"),
    ("int_window_fl", "window_fl"),
    ("int_window_fr", "window_fr"),
    ("int_window_bl", "window_bl"),
    ("int_window_br", "window_br"),
    ("int_window_b", "window_b"),
];

/// The [`SLOTS`] a cockpit draw sits in: its own node or any node above it
/// (n12 nests `int_wiper_fl_PIVOT` below `int_wiper_fl`, and
/// `int_reflection_m` below `int_rearview_mirror`).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Slots(u16);

#[cfg(test)]
impl Cockpit {
    /// The instrument or surface program that draws a material key.
    pub(crate) fn face(&self, material: &str) -> Option<surface::Face> {
        self.surface.face(material)
    }
}

impl Slots {
    /// The slots among node ids from a draw's node up to the root.
    pub fn on_path<'a>(ids: impl IntoIterator<Item = &'a [u8]>) -> Slots {
        Slots(ids.into_iter().fold(0, |bits, id| {
            SLOTS.iter().position(|(name, _)| name.as_bytes() == id).map_or(bits, |s| bits | 1 << s)
        }))
    }

    /// The window records (indices into `loose_parts::WINDOWS`) whose
    /// smashed glass hides this draw.
    pub fn panes(self) -> impl Iterator<Item = usize> {
        SLOTS.iter().enumerate().filter(move |(s, _)| self.0 & 1 << s != 0).filter_map(|(_, (_, window))| {
            grid_tools::loose_parts::WINDOWS.iter().position(|(w, _)| w == window)
        })
    }
}

/// The [`Slots`] of `node` and the nodes above it.
fn slots_of(tree: &pssg::Tree, node: usize) -> Slots {
    let path = std::iter::successors(Some(node), |&n| tree.nodes[n].parent);
    Slots::on_path(path.filter_map(|n| tree.string(n, b"id").ok()))
}

/// A cockpit part below a keyed interior node: the node and the part's
/// frame relative to it.
#[derive(Component)]
pub struct AnimatedPart(usize, Mat4);

/// The keyed interior nodes in the car frame this frame (the driver's IK
/// targets).
#[derive(Resource, Default)]
pub struct InteriorPose(pub Vec<Mat4>);

/// The rear-view mirror target: hardware settings `mirrors` width and height
/// (0x602400; 512 x 128, the default and every shipped preset), no MSAA.
const MIRROR_SIZE: UVec2 = UVec2::new(512, 128);
/// The mirror camera (0x5FA440): 15 degrees vertical (0xCE5204), the
/// target's aspect, near 0.5 m, far 1000 m, half a metre ahead of the
/// mirrors' mean centre; its visibility list is culled at 500 m.
const MIRROR_FOV: f32 = 0.261_799_4;
const MIRROR_NEAR: f32 = 0.5;
const MIRROR_FAR: f32 = 1000.;
const MIRROR_CULL: f32 = 500.;
const MIRROR_AHEAD: f32 = 0.5;
/// The pass's clear colour (base default, no override found) [I: raw
/// target values, read as sRGB].
const MIRROR_CLEAR: Color = Color::srgb(0.14, 0.11, 0.06);
/// mirror.fx with the tint the constructor 0xA135C0 sets (black, 0.5): the
/// reflection at half brightness.
const MIRROR_TINT: f32 = 0.5;

/// How far the glass wins over the plate of the outer mirror behind it, in
/// steps of the depth buffer: about 1 mm at arm's length. The plate lies in
/// the glass's own plane in the 787, the Saleen and the GT-R and 0.9 mm
/// before it in spk; the original keeps the cockpit in a depth range of its
/// own, before the bodywork [D: `mainIsolatedPartition`]. AUTHORED value.
const MIRROR_BIAS: f32 = 30_000.;

/// A cockpit mirror glass (int_reflection_l/m/r, mirror.fx).
#[derive(Component)]
pub struct MirrorGlass;

/// The rear-view mirror's camera.
#[derive(Component)]
pub struct MirrorCamera;

/// The mirror's target size and update interval in frames; `None` draws no
/// mirror (the glass shows a flat dim tint). The original's own values on the
/// desktop, none on the mobile preset ([`default_mirror`]), unless
/// `GRID_MIRROR` (AUTHORED diagnostics: `off`, or `WIDTHxHEIGHT` with an
/// optional `/FRAMES`).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct Mirror(pub Option<(UVec2, u32)>);

impl Mirror {
    fn parse(value: &str) -> Option<Self> {
        if value == "off" {
            return Some(Self(None));
        }
        let (size, every) = value.split_once('/').unwrap_or((value, "1"));
        let (w, h) = size.split_once('x')?;
        let size = UVec2::new(w.parse().ok()?, h.parse().ok()?);
        let every: u32 = every.parse().ok()?;
        (size.min_element() > 0 && every > 0).then_some(Self(Some((size, every))))
    }
}

/// The mirror by default: the original's on the desktop; none on the mobile
/// preset, where its camera cost about 6.5 GPU ms of the head-cam frame on
/// the phone and neither an update interval nor a mirror-only cull kept the
/// gain (docs/ANDROID_GPU.md section 10; the owner allows the phone's mirror
/// off). `GRID_MIRROR=512x128` brings it back for A/B.
fn default_mirror(mobile: bool) -> Mirror {
    Mirror((!mobile).then_some((MIRROR_SIZE, 1)))
}

pub fn install(app: &mut App) {
    let mut mirror = default_mirror(crate::mobile::enabled());
    if let Ok(value) = crate::dev::var("GRID_MIRROR") {
        match Mirror::parse(&value) {
            Some(m) => mirror = m,
            None => warn!("GRID_MIRROR: expected off or WIDTHxHEIGHT[/FRAMES], got {value:?}"),
        }
    }
    crate::dash::install(app);
    crate::driver::install(app);
    app.insert_resource(mirror)
        .add_systems(
            Update,
            (create_mirror, place_mirror).chain().after(crate::damage_parts::Presented).after(crate::replay::control),
        )
        .init_resource::<InteriorPose>()
        .init_resource::<crate::reach::Reaching>()
        .init_resource::<crate::lean::Leaning>()
        .init_resource::<Wheel>()
        .add_systems(
            Update,
            (attach_animated, smooth_wheel, crate::reach::update, crate::lean::update, animate_interior)
                .chain()
                .before(crate::drive_present),
        )
        .add_systems(
            PostUpdate,
            (
                cull_mirror.after(bevy::camera::visibility::VisibilitySystems::UpdateFrusta).before(
                    bevy::camera::visibility::VisibilitySystems::CheckVisibility,
                ),
                thin_mirror.after(bevy::camera::visibility::VisibilitySystems::CheckVisibility).before(
                    bevy::camera::visibility::VisibilitySystems::MarkNewlyHiddenEntitiesInvisible,
                ),
                no_mirror_shadows
                    .after(bevy::light::SimulationLightSystems::UpdateLightFrusta)
                    .before(bevy::light::SimulationLightSystems::CheckLightVisibility),
            ),
        );
}

/// The mirror's visibility frustum ends at 500 m (0x5FA440 builds the cull
/// list with far 500 and draws with far 1000), or at the perf_test
/// `mirror_farNNN` distance.
fn cull_mirror(
    test: Option<Res<crate::perf_test::PerfTest>>,
    mut camera: Query<(&Camera, &GlobalTransform, &mut Frustum), With<MirrorCamera>>,
) {
    let far = match test.map_or(0, |t| t.active().mirror_far) {
        0 => MIRROR_CULL,
        metres => f32::from(metres),
    };
    for (camera, transform, mut frustum) in &mut camera {
        if !camera.is_active {
            continue;
        }
        let clip_from_world = camera.clip_from_view() * transform.to_matrix().inverse();
        *frustum = Frustum(bevy::math::primitives::ViewFrustum::from_clip_from_world_custom_far(
            &clip_from_world,
            &transform.translation(),
            &transform.back(),
            far,
        ));
    }
}

/// Whether the mirror's size cull drops a mesh of bounding `radius` whose
/// centre is `distance` from the mirror eye: a static mesh beyond `factor`
/// times its radius. Car parts and a factor of 0 keep everything.
fn mirror_drops(factor: u16, car: bool, radius: f32, distance: f32) -> bool {
    factor > 0 && !car && distance > f32::from(factor) * radius
}

/// The perf_test `mirror_cullNNN` size cull, for the mirror camera only: its
/// visible list loses the static meshes that are small in its picture; the
/// driving view's list is untouched (docs/ANDROID_GPU.md section 10).
fn thin_mirror(
    test: Option<Res<crate::perf_test::PerfTest>>,
    mut mirror: Query<(&Camera, &GlobalTransform, &mut bevy::camera::visibility::VisibleEntities), With<MirrorCamera>>,
    meshes: Query<(&Aabb, &GlobalTransform, Has<crate::MovingPart>)>,
) {
    let factor = test.map_or(0, |t| t.active().mirror_cull);
    let Ok((camera, eye, mut visible)) = mirror.single_mut() else {
        return;
    };
    if factor == 0 || !camera.is_active {
        return;
    }
    let eye = eye.translation();
    visible.get_mut(std::any::TypeId::of::<Mesh3d>()).retain(|&entity| {
        meshes.get(entity).map_or(true, |(aabb, transform, car)| {
            let centre = transform.transform_point(aabb.center.into());
            !mirror_drops(factor, car, crate::mobile::radius(aabb, transform), centre.distance(eye))
        })
    });
}

/// The original renders no cascade shadows for the mirror (0x5EA6A0).
/// On macOS opt the view out before caster visibility. Patched prepare_lights
/// keeps the sun but no longer renders or samples three empty maps. Other
/// backends retain the tested all-rejecting frusta until measured there.
fn no_mirror_shadows(
    mirror: Query<Entity, With<MirrorCamera>>,
    mut lights: Query<&mut bevy::camera::primitives::CascadesFrusta>,
) {
    let Ok(mirror) = mirror.single() else {
        return;
    };
    if cfg!(target_os = "macos") {
        for mut frusta in &mut lights {
            frusta.frusta.remove(&mirror);
        }
        return;
    }
    let none = bevy::math::primitives::HalfSpace::new(Vec4::new(1., 0., 0., f32::NEG_INFINITY));
    for mut frusta in &mut lights {
        if let Some(cascades) = frusta.frusta.get_mut(&mirror) {
            for frustum in cascades {
                frustum.half_spaces = [none; 6];
            }
        }
    }
}

/// Marks the parts below keyed interior nodes once they are spawned.
fn attach_animated(
    mut commands: Commands,
    cockpit: Option<Res<Cockpit>>,
    parts: Query<(Entity, &Name), Added<InteriorPart>>,
) {
    let Some(interior) = cockpit.as_ref().and_then(|c| c.interior.as_ref()) else {
        return;
    };
    for (entity, name) in &parts {
        if let Some(&(node, post)) = interior.parts.get(name.as_str()) {
            commands.entity(entity).insert(AnimatedPart(node, post));
        }
    }
}

/// The wheel's s (−1 full left .. 1 full right, the Steering clip's range):
/// the steering the simulation applies to the front wheels, as a fraction of
/// full lock (vehicle +0xE54). The original turns the wheel with the raw
/// command −(+0xE30) (0x85F8F0); the port follows the applied angle at the
/// owner's request (FIDELITY_BACKLOG row 94), so keyboard steering turns the
/// wheel as smoothly as the front wheels. Without a lock: the raw command.
pub fn steering(vehicle: &[u32]) -> f32 {
    let word = |offset: usize| vehicle.get(offset / 4).copied().map_or(0., f32::from_bits);
    steering_with(vehicle, |wheel| [0x20, 0x24].map(|o| word(0x1990 + wheel * 0x150 + o)))
}

/// [`steering`] for given (cos, sin) pairs of the wheels, as a replay records them.
pub(crate) fn steering_with(vehicle: &[u32], pair: impl Fn(usize) -> [f32; 2]) -> f32 {
    let word = |offset: usize| vehicle.get(offset / 4).copied().map_or(0., f32::from_bits);
    let raw = -word(0xe30);
    let lock = word(0xe54);
    if lock.is_nan() || lock <= 1e-4 {
        return raw.clamp(-1., 1.);
    }
    // A front wheel's tangent before its toe and rotation offset
    // (steering_coefficients::update): (cos, sin) at wheel +0x20/+0x24,
    // wheel i at +0x1990 + 0x150 i, toe +0xE8 signed by the side (+0x0).
    let tangent = |i: usize| {
        let wheel = 0x1990 + i * 0x150;
        let toe = if word(wheel) < 0. { -word(wheel + 0xe8) } else { word(wheel + 0xe8) };
        (pair(i)[1].atan2(pair(i)[0]) + toe + word(0x22a0 + i * 4)).tan()
    };
    let (left, right) = (tangent(2), tangent(3));
    // The two wheels' cotangents average to the centre angle's (Ackermann).
    let angle = if left * right > 0. {
        (2. * left * right / (left + right)).atan()
    } else {
        0.5 * (left.atan() + right.atan())
    };
    (-angle / lock).clamp(-1., 1.)
}

/// The wheel's shown s (AUTHORED, owner request of 2026-11-02, FIDELITY_BACKLOG
/// row 105): [`steering`] limited to [`WHEEL_RATE`] while the steering is
/// assisted (vehicle +0xE6C = 1: keyboard and pad), so keyboard steering turns
/// the wheel at most that fast; with a wheel device (+0xE6C = 0) it is
/// [`steering`] itself. The wheel clip, the cockpit driver's arms and the
/// exterior driver all take it, so the hands stay on the rim. It advances by
/// simulation time (committed ticks) and snaps after a reset.
#[derive(Resource, Default)]
pub struct Wheel {
    pub s: f32,
    last: Option<(u64, u64)>,
}

/// The fastest the shown wheel turns with assisted steering, in s per second
/// (2 = lock to lock): centre to full lock in 0.33 s, where the front wheels
/// take about 0.16 s (Lacetti, at rest). The owner chose 3 on 2026-11-27 from
/// comparison GIFs of 2, 3, 4 and no limit (F687 had 2).
pub const WHEEL_RATE: f32 = 3.;

impl Wheel {
    /// One step toward `target` over `dt` seconds.
    pub fn step(&mut self, target: f32, assisted: bool, dt: f32) {
        self.s = if assisted { self.s + (target - self.s).clamp(-WHEEL_RATE * dt, WHEEL_RATE * dt) } else { target };
    }
}

fn smooth_wheel(driving: Option<Res<crate::Driving>>, mut wheel: ResMut<Wheel>) {
    let Some(driving) = driving else {
        return;
    };
    let runtime = &driving.runtime;
    let vehicle = &runtime.state.car.owner.vehicle;
    let target = steering(vehicle);
    let now = (driving.segment, runtime.ticks);
    match wheel.last {
        Some((segment, ticks)) if segment == now.0 && ticks <= now.1 => {
            let dt = (now.1 - ticks) as f32 * grid_tools::source_vehicle::DELTA;
            let assisted = vehicle.get(0xe6c / 4).is_some_and(|w| *w & 0xff != 0);
            wheel.step(target, assisted, dt);
        }
        _ => wheel.s = target,
    }
    if wheel.last != Some(now) && crate::dev::var_os("GRID_TRACE_WHEEL").is_some() {
        println!("cockpit_wheel tick={} applied={target:.4} shown={:.4}", now.1, wheel.s);
    }
    wheel.last = Some(now);
}

/// The interior clips the human driver's inputs play (0x85F8F0):
/// - "Steering" at (s + 1) / 2 of its length; the original's s is the raw
///   command −(vehicle +0xE30) with no smoothing (0x858C20 → 0x851730 →
///   0x84CA10), the port's is [`steering`];
/// - the pedals: p = throttle (+0xE1C) when it is at least the brake
///   (+0xE20), else −brake; 0x84CC40 switches the pedal crossfade at once to
///   "accel" (p ≥ 0) or "Brake" and sets that clip's time to |p| of its
///   length, and 0x859FC0 samples only the selected clip.
///
/// `s` is the wheel's shown s ([`Wheel`]).
pub fn play(interior: &crate::interior_anim::Interior, vehicle: &[u32], s: f32) -> Vec<crate::interior_anim::Play> {
    let word = |offset: usize| vehicle.get(offset / 4).copied().map_or(0., f32::from_bits);
    let mut out = Vec::new();
    if let Some(c) = interior.clip("steering") {
        out.push((c, (s + 1.) * 0.5 * interior.duration(c), 1.));
    }
    let (throttle, brake) = (word(0xe1c), word(0xe20));
    let p = if throttle >= brake { throttle } else { -brake };
    if let (Some(accel), Some(brake)) = (interior.clip("accel"), interior.clip("brake")) {
        let (c, f) = if p < 0. { (brake, -p) } else { (accel, p) };
        out.push((c, f * interior.duration(c), 1.));
    }
    out
}

/// Poses the keyed interior nodes and the parts below them.
pub(crate) fn animate_interior(
    driving: Option<Res<crate::Driving>>,
    cockpit: Option<Res<Cockpit>>,
    reaching: Res<crate::reach::Reaching>,
    wheel: Res<Wheel>,
    mut pose: ResMut<InteriorPose>,
    mut parts: Query<(&mut crate::MovingPart, &AnimatedPart)>,
) {
    let (Some(driving), Some(cockpit)) = (driving, cockpit) else {
        return;
    };
    let Some(interior) = &cockpit.interior else {
        return;
    };
    let mut clips = play(interior, &driving.runtime.state.car.owner.vehicle, wheel.s);
    let mut knob = None;
    if let (Some(reach), Some(state)) = (&cockpit.reach, &reaching.0) {
        let (lever, k) = state.lever_play(reach);
        clips.extend(lever);
        knob = k;
    }
    pose.0 = interior.worlds_with(&clips, knob);
    for (mut part, AnimatedPart(node, post)) in &mut parts {
        part.rest = pose.0[*node] * *post;
    }
}

/// The mirror's target and camera, once the glass exists; the camera takes
/// the driving camera's exposure and tonemapping so both pictures match.
#[allow(clippy::type_complexity)]
fn create_mirror(
    mut commands: Commands,
    glass: Query<Entity, Added<MirrorGlass>>,
    existing: Query<(), With<MirrorCamera>>,
    mirror: Res<Mirror>,
    viewer: Query<(Option<&Exposure>, Option<&Tonemapping>, Has<Hdr>), With<crate::ViewerCamera>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if glass.is_empty() || !existing.is_empty() {
        return;
    }
    let Mirror(Some((size, every))) = *mirror else {
        // No mirror pass: the glass shows the pass's clear colour at the
        // mirror's tint, a dim reflection without a picture.
        let flat = materials.add(StandardMaterial {
            base_color: Color::from(MIRROR_CLEAR.to_linear() * MIRROR_TINT).with_alpha(1.),
            unlit: true,
            ..default()
        });
        for entity in &glass {
            commands.entity(entity).insert(MeshMaterial3d(flat.clone()));
        }
        println!("cockpit_mirror off glass={}", glass.iter().count());
        return;
    };
    let target = images.add(Image::new_target_texture(
        size.x,
        size.y,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    let material = materials.add(StandardMaterial {
        base_color: Color::linear_rgb(MIRROR_TINT, MIRROR_TINT, MIRROR_TINT),
        base_color_texture: Some(target.clone()),
        unlit: true,
        depth_bias: MIRROR_BIAS,
        ..default()
    });
    for entity in &glass {
        commands.entity(entity).insert(MeshMaterial3d(material.clone()));
    }
    let mut camera = commands.spawn((
        MirrorCamera,
        crate::pipeline_warmup::WarmWhileCovered,
        Name::new("rear view mirror"),
        Camera3d::default(),
        Camera {
            order: -1,
            is_active: false,
            clear_color: ClearColorConfig::Custom(MIRROR_CLEAR),
            ..default()
        },
        RenderTarget::Image(target.into()),
        Projection::Perspective(PerspectiveProjection {
            fov: MIRROR_FOV,
            aspect_ratio: size.x as f32 / size.y as f32,
            near: MIRROR_NEAR,
            far: MIRROR_FAR,
            ..default()
        }),
        Msaa::Off,
        RenderLayers::layer(0),
    ));
    // Avoid allocating per-batch GPU inputs when the mirror comes back.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if crate::dev::var("GRID_CPU_UNPACK_BINS").as_deref() != Ok("0") {
        camera.insert(bevy::render::view::CpuUnpackBins);
    }
    if let Ok((exposure, tonemapping, hdr)) = viewer.single() {
        if let Some(exposure) = exposure {
            camera.insert(*exposure);
        }
        if let Some(tonemapping) = tonemapping {
            camera.insert(*tonemapping);
        }
        if hdr {
            camera.insert(Hdr);
        }
    }
    println!(
        "cockpit_mirror size={}x{} every={every} fov_deg=15 near={MIRROR_NEAR} far={MIRROR_FAR} glass={}",
        size.x,
        size.y,
        glass.iter().count()
    );
}

/// 0x5FA440 per frame: the eye half a metre ahead of the mirrors' mean
/// world centre, looking back along the cockpit frame; on while the cockpit
/// is shown and a mirror is inside the driving camera's frustum, otherwise
/// the target keeps its last picture. With an update interval above one
/// frame it renders only on every that many frames.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn place_mirror(
    mirror: Res<Mirror>,
    frame: Res<bevy::diagnostic::FrameCount>,
    test: Option<Res<crate::perf_test::PerfTest>>,
    driving: Option<Res<crate::Driving>>,
    cockpit: Option<Res<Cockpit>>,
    own: (Option<Res<crate::camera::Cameras>>, Option<Res<crate::replay::Replay>>),
    glass: Query<(&Transform, &Aabb), (With<MirrorGlass>, Without<MirrorCamera>)>,
    viewer: Query<&Frustum, With<crate::ViewerCamera>>,
    mut camera: Query<(&mut Camera, &mut Transform), With<MirrorCamera>>,
) {
    let (Some(driving), Some(cockpit), Ok((mut camera, mut transform))) = (driving, cockpit, camera.single_mut()) else {
        return;
    };
    let shown = crate::camera::own_car(own.0.as_deref(), own.1.as_deref(), true) == crate::camera::OwnCar::Interior;
    // Under a replay the glass still stands on the live car here; the replay
    // moves it with the car's other parts later in the frame.
    let live = driving.shown_pose(0).unwrap_or(Mat4::IDENTITY);
    let drawn = crate::replay::drawn_pose(own.1.as_deref(), &driving, 0).unwrap_or(live);
    let moved = if drawn == live { Mat4::IDENTITY } else { drawn * live.inverse() };
    let on_car = bevy::math::Affine3A::from_mat4(moved);
    let seen = viewer.single().is_ok_and(|frustum| {
        glass.iter().any(|(t, aabb)| frustum.intersects_obb(aabb, &(on_car * t.compute_affine()), true, true))
    });
    let every = |own: u32| match test.as_ref().map_or(0, |t| t.active().mirror_every) {
        0 => own,
        n => u32::from(n),
    };
    let due = mirror.0.is_some_and(|(_, own)| frame.0.is_multiple_of(every(own)))
        && !test.is_some_and(|t| t.active().mirror);
    let active = shown && seen && due && !glass.is_empty();
    camera.is_active = active;
    if !active {
        return;
    }
    let centre = glass.iter().map(|(t, aabb)| t.transform_point(aabb.center.into())).sum::<Vec3>() / glass.iter().count() as f32;
    let centre = moved.transform_point3(centre);
    let frame = drawn * cockpit.anchor;
    let (forward, up) = (frame.z_axis.truncate().normalize(), frame.y_axis.truncate().normalize());
    *transform = Transform::from_translation(centre + MIRROR_AHEAD * forward).looking_to(-forward, up);
}

/// A cockpit part: drawn on its own, never merged into the car's batches.
#[derive(Component)]
pub struct InteriorPart;

/// Appends the cockpit of the player's model `stem` to `car` (material and
/// texture keys under `car0/interior/`), placed by `anchor` like the body's
/// parts. Draws of other shader groups than those of [`kind`] are skipped.
pub(crate) fn append(
    root: &Path,
    stem: &str,
    car: &mut Car,
    anchor: Mat4,
    suit: Option<&crate::suit::Tints>,
    exterior: &crate::shadow_layout::ExteriorBounds,
) -> Result<Cockpit, Box<dyn Error>> {
    let file = |stem: &str, ext: &str| grid_tools::install::resolve_case(root, &format!("interiors/{stem}/int_{stem}.{ext}"));
    let stem = if grid_formats::game_fs::is_file(file(stem, "pssg")) { stem } else { "n12" };
    let bytes = read(&file(stem, "pssg"))?;
    let tree = pssg::read_tree(&bytes)?;
    let surface = surface::Prepared::read(&tree, root).unwrap_or_else(|error| {
        eprintln!("cockpit_surface stem={stem} unavailable: {error}");
        surface::Prepared::default()
    });
    let panes = windscreen::Prepared::read(&tree, root).unwrap_or_else(|error| {
        eprintln!("cockpit_windscreen stem={stem} unavailable: {error}");
        windscreen::Prepared::default()
    });
    let sources = mesh::read_static_meshes(&tree)?;
    let draws = scene::read_static_draws(&tree, &sources)?;
    let mut animated = crate::interior_anim::Interior::load(root, stem, &tree, anchor)?;
    // `interiors/n12/` ships no `int_n12.xml`. Only the traffic car `tra` falls back
    // to n12, and the original never gives it to a player, so how 0x6138D0 handles the
    // missing file is untraced; the port reads it as a config with no displays,
    // backlight shaders or active nodes [I].
    let xml = match grid_formats::game_fs::read_to_string(file(stem, "xml")) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        result => result?,
    };
    let dash = crate::dash::prepare(root, &xml, &tree, &draws)?;
    let mut groups = BTreeMap::new();
    for i in (0..tree.nodes.len()).filter(|&i| tree.name(i) == b"SHADERINSTANCE") {
        groups.insert(tree.string(i, b"id")?, tree.string(i, b"shaderGroup")?);
    }
    let mut diffuse = BTreeMap::new();
    for b in material::read_texture_bindings(&tree)? {
        if b.sampler == b"TDiffuseAlphaMap" && b.container.is_none() && diffuse.insert(b.shader, b.texture).is_some() {
            return Err("duplicate cockpit diffuse binding".into());
        }
    }
    let utf8 = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let (mut parts, mut bindings, mut needed) = (Vec::new(), BTreeMap::new(), BTreeSet::new());
    let (mut skipped, mut triangles) = (0usize, 0usize);
    let mut slots = BTreeMap::new();
    for d in draws {
        let group = groups.get(d.material).copied().unwrap_or_default();
        let Some(kind) = kind(group.strip_prefix(b"#").unwrap_or(group)) else {
            skipped += 1;
            continue;
        };
        let material = format!("car0/interior/{kind}{}", utf8(d.material));
        let mirror = kind == "mirror/";
        // A mirror samples its own target, not the file's textures.
        if !mirror && let Some(texture) = diffuse.get(d.material) {
            bindings.insert(material.clone(), format!("car0/interior/{}", utf8(texture)));
            needed.insert(*texture);
        }
        let source = &sources[d.source];
        let mut geometry = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        geometry.insert_attribute(Mesh::ATTRIBUTE_POSITION, source.positions.clone());
        triangles += d.indices.len() / 3;
        geometry.insert_indices(Indices::U16(d.indices));
        let uv = match source.texcoords.is_empty() {
            true => vec![[0f32; 2]; source.positions.len()],
            // mirror.fx's vertex program flips the reflection: (1 - u, v).
            false if mirror => source.texcoords.iter().map(|[u, v]| [1. - u, *v]).collect(),
            false => source.texcoords.clone(),
        };
        geometry.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        crate::vertex_basis::insert_normals(&mut geometry, &source.normals);
        surface.add_basis(&material, source, &mut geometry);
        if let Some(a) = &mut animated
            && let Some(render) = named(&tree, b"RENDERNODE", d.joint)
        {
            a.register(&tree, format!("interior/{}", utf8(d.id)), render, Mat4::from_cols_array(&d.transform))?;
        }
        let joint = format!("{JOINT}{}", utf8(d.joint));
        if !slots.contains_key(&joint) && let Some(node) = named(&tree, b"RENDERNODE", d.joint) {
            slots.insert(joint.clone(), slots_of(&tree, node));
        }
        parts.push(Part {
            name: format!("interior/{}", utf8(d.id)),
            joint,
            material,
            mesh: geometry,
            matrices: vec![anchor * Mat4::from_cols_array(&d.transform)],
            wheel: None,
        });
    }
    if parts.is_empty() {
        return Err("cockpit without drawable parts".into());
    }
    slots.retain(|_, s| *s != Slots::default());
    let names: Vec<_> = needed.into_iter().collect();
    let mut images = BTreeMap::new();
    for t in texture::read_named(&tree, &names)? {
        images.insert(format!("car0/interior/{}", utf8(t.id)), t.validated_dds().0);
    }
    if bindings.values().any(|key| !images.contains_key(key)) {
        return Err("cockpit diffuse texture unresolved".into());
    }
    let active = interior::read_active_nodes(&xml)?;
    let shadow_bounds = if !active.is_empty() && exterior.named.is_empty() {
        None
    } else {
        crate::shadow_layout::read_bounds(&tree, &format!("int_{stem}.pssg")).map(|interior| {
            active.iter()
                .filter_map(|name| exterior.named.get(name.as_bytes()))
                .fold(interior, |interior, &active| interior.union(active))
        })
    };
    let mut active: Vec<_> = active
        .iter()
        .map(|name| name.strip_prefix("x0_").unwrap_or(name).to_owned())
        .collect();
    let shadow_components = shadow_components(&active);
    let surround = rear_exterior_nodes(
        &active,
        car.parts.iter().filter(|p| p.material.starts_with("car0/")).map(|p| p.joint.as_str()),
        &slots,
    );
    active.extend(surround.iter().cloned());
    // A piece of the shell in front of the driver would cover the interior's own.
    match crate::camera::Views::load(root, stem) {
        Ok(views) => {
            let picture = standing::Picture::of(&views);
            let (pieces, triangles) = picture.map_or((0, 0), |p| standing::split(&mut car.parts, &surround, anchor, &p));
            println!("cockpit_standing stem={stem} pieces={pieces} triangles={triangles}");
        }
        Err(error) => println!("cockpit_standing stem={stem} unavailable: {error}"),
    }
    let steering = animated.as_ref().and_then(|a| a.clip("steering").map(|c| a.duration(c)));
    println!(
        "cockpit stem={stem} parts={} skipped={skipped} triangles={triangles} textures={} active_nodes={} wheel_parts={} steering_seconds={} animated_parts={} slot_joints={}",
        parts.len(),
        images.len(),
        active.join(","),
        animated.as_ref().map_or(0, |a| a.parts_below("steering_wheel")),
        steering.unwrap_or(0.),
        animated.as_ref().map_or(0, |a| a.parts.len()),
        slots.len(),
    );
    car.parts.extend(parts);
    car.bindings.extend(bindings);
    car.textures.extend(images);
    // The gear and handbrake sets of the car's vehicle_interior row.
    let setup = match grid_tools::read_database(root).and_then(|db| crate::reach::Setup::read(&db, stem)) {
        Ok(setup) => setup,
        Err(e) => {
            println!("cockpit_reach stem={stem} unavailable: {e}");
            None
        }
    };
    let lever = match (setup, animated.as_ref()) {
        (Some(s), Some(a)) => Some(crate::reach::Lever::load(&tree, a, s.kind)?),
        _ => None,
    };
    let driver = crate::driver::append(root, stem, &tree, anchor, car, animated.as_ref(), setup.as_ref().zip(lever.as_ref()), suit)?;
    let wheel = animated.as_ref().is_some_and(|a| ["steering_wheel", "D_Lhand_Dummy", "D_Rhand_Dummy"].iter().all(|n| a.node(n).is_some()));
    let reach = match (setup, lever, driver.as_ref().and_then(|d| d.reach_lengths())) {
        (Some(setup), Some(lever), Some(lengths)) => Some(crate::reach::Reach { setup, lever, lengths, steering: wheel }),
        _ => None,
    };
    if let Some(r) = &reach {
        println!(
            "cockpit_reach stem={stem} gear_right={} handbrake_right={} small={} kind={} gear={} handbrake={} clips={}/{:?}/{}/{} lengths={:?}",
            r.setup.gear_right,
            r.setup.handbrake_right,
            r.setup.small,
            r.setup.kind,
            r.gear(),
            r.handbrake(),
            r.setup.reach,
            r.setup.change,
            r.setup.handbrake_reach,
            r.setup.handbrake_on,
            r.lengths,
        );
    }
    let shadow_sections = exterior.shadow_sections.clone();
    Ok(Cockpit { active, shadow_components, shadow_sections, surround, anchor, shadow_bounds, interior: animated, dash, driver, reach, slots, surface, panes })
}

/// `interior_xml_parse` (0xA13AC0) partitions the authored active nodes by
/// component IDs 0x18–0x1D, then publishes up to six at 0x8FDB50.
/// Role prefix of `interior_nozclear.fx`: drawn as the rest of the cabin, but
/// hidden by the bodywork in front of it.
pub(crate) const WORLD: &str = "world/";
/// Role prefix of `interior_netting.fx` and its alpha test.
pub(crate) const NET: &str = "net/";
pub(crate) const NET_ALPHA: f32 = 0.1;

/// The role prefix of a cockpit shader group's materials.
fn kind(group: &[u8]) -> Option<&'static str> {
    Some(match group {
        b"interior.fx" => "",
        b"interior_nozclear.fx" => WORLD,
        b"interior_alpha.fx" => "alpha/",
        b"interior_netting.fx" => NET,
        b"interior_windscreen.fx" => "glass/",
        b"lcd_text.fx" => "lcd/",
        b"motec.fx" => "motec/",
        b"mirror.fx" => "mirror/",
        _ => return None,
    })
}

fn shadow_components(active: &[String]) -> BTreeSet<String> {
    let components: Vec<_> = active.iter()
        .filter(|name| focus_lod::COMPONENTS.contains(&name.as_str())).collect();
    if components.len() > 6 {
        return BTreeSet::new();
    }
    components.into_iter().cloned().collect()
}

/// Extended head look can see behind the authored camera's coverage. Keep the
/// exterior shell and rear joints throughout the view so nothing pops in as
/// the camera turns. Prefer a cockpit pane when the interior supplies one.
fn rear_exterior_nodes<'a>(
    active: &[String],
    joints: impl IntoIterator<Item = &'a str>,
    slots: &BTreeMap<String, Slots>,
) -> BTreeSet<String> {
    let mut surround = BTreeSet::new();
    let cockpit_panes: BTreeSet<_> = slots
        .values()
        .flat_map(|slot| slot.panes())
        .map(|i| grid_tools::loose_parts::WINDOWS[i].0)
        .collect();
    for (lod, joint) in joints.into_iter().filter_map(|name| name.split_once('_')) {
        if !matches!(lod, "x0" | "x1") {
            continue;
        }
        let part = joint.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches('_');
        let rear = part.rsplit_once('_').is_some_and(|(_, side)| matches!(side, "b" | "bl" | "bm" | "br"));
        if (rear || matches!(joint, "main_body" | "exhaust"))
            && !cockpit_panes.contains(part)
            && !active.iter().any(|name| name == joint)
        {
            surround.insert(joint.to_owned());
        }
    }
    surround
}

#[cfg(test)]
#[test]
fn wide_cockpit_keeps_rear_shell_without_duplicating_interior_glass() {
    let slots = BTreeMap::from([("interior/glass".to_owned(), Slots::on_path([b"int_window_bl".as_slice()]))]);
    let surround = rear_exterior_nodes(
        &["bonnet".into(), "window_br".into()],
        [
            "x0_main_body", "x0_main_interior", "x0_window_f", "x0_window_bl_1",
            "x0_window_br", "x1_window_b", "x0_spoiler_b_2", "x0_canopy_bl", "x0_wheel_fr", "x0_exhaust",
        ],
        &slots,
    );
    assert_eq!(
        surround.iter().map(String::as_str).collect::<Vec<_>>(),
        ["canopy_bl", "exhaust", "main_body", "spoiler_b_2", "window_b"]
    );
}

/// The first `kind` element whose id is `id`.
pub(crate) fn named(tree: &pssg::Tree, kind: &[u8], id: &[u8]) -> Option<usize> {
    (0..tree.nodes.len()).find(|&i| tree.name(i) == kind && tree.string(i, b"id").ok() == Some(id))
}

/// `node` is `ancestor` or below it.
pub(crate) fn descends(tree: &pssg::Tree, mut node: usize, ancestor: usize) -> bool {
    loop {
        if node == ancestor {
            return true;
        }
        match tree.nodes[node].parent {
            Some(p) => node = p,
            None => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirror_exclusion_leaves_the_viewer_cascades_intact() {
        use bevy::camera::primitives::{CascadesFrusta, Frustum};

        let mut app = App::new();
        app.add_systems(Update, no_mirror_shadows);
        let viewer = app.world_mut().spawn_empty().id();
        let mirror = app.world_mut().spawn(MirrorCamera).id();
        let mut sun = CascadesFrusta::default();
        for camera in [viewer, mirror] {
            sun.frusta.insert(camera, vec![Frustum::default(); 3]);
        }
        let light = app.world_mut().spawn(sun).id();
        app.update();
        let frusta = &app.world().get::<CascadesFrusta>(light).unwrap().frusta;
        assert_eq!(frusta[&viewer].len(), 3);
        assert_eq!(frusta.contains_key(&mirror), !cfg!(target_os = "macos"));
    }

    #[test]
    fn slots_follow_the_exact_node_names_above_a_draw() {
        let path = |ids: &[&'static str]| Slots::on_path(ids.iter().map(|id| id.as_bytes()));
        let window = |name| grid_tools::loose_parts::WINDOWS.iter().position(|(w, _)| *w == name).unwrap();
        // Every slot names a window record.
        for (_, w) in SLOTS {
            window(w);
        }
        // A slot node holding its draws, and n12's nested pivot.
        assert_eq!(path(&["int_wiper_fl", "car_interior"]).panes().collect::<Vec<_>>(), [window("window_f")]);
        assert_eq!(path(&["int_wiper_fl_PIVOT", "int_wiper_fl", "car_interior"]), path(&["int_wiper_fl"]));
        // n12's centre mirror glass hides with the mirror that holds it.
        assert_eq!(path(&["int_reflection_m", "int_rearview_mirror_PIVOT", "int_rearview_mirror"]).panes().collect::<Vec<_>>(), [window("window_f")]);
        assert_eq!(path(&["int_window_bl"]).panes().collect::<Vec<_>>(), [window("window_bl")]);
        // Names that are not 0x99D490 slots: other ids, prefixes, the
        // mirror glass of a wing mirror.
        for id in ["int_wiper", "int_wiper_l", "int_window_f_PIVOT", "int_reflection_l", "int_reflection_m", "window_f"] {
            assert_eq!(path(&[id]), Slots::default(), "{id}");
        }
    }

    #[test]
    fn assisted_wheel_turns_at_most_at_the_rate() {
        let dt = grid_tools::source_vehicle::DELTA;
        let mut wheel = Wheel::default();
        // A full-lock step: WHEEL_RATE · dt per tick until it arrives.
        wheel.step(1., true, dt);
        assert!((wheel.s - WHEEL_RATE * dt).abs() < 1e-6);
        let ticks = (1. / (WHEEL_RATE * dt)).ceil() as usize;
        for _ in 1..ticks {
            wheel.step(1., true, dt);
        }
        assert_eq!(wheel.s, 1.);
        // Small moves pass through; a wheel device follows at once.
        wheel.step(0.99, true, dt);
        assert_eq!(wheel.s, 0.99);
        wheel.step(-1., false, dt);
        assert_eq!(wheel.s, -1.);
    }

    /// The mirror's size cull drops only far static meshes, never a car part.
    #[test]
    fn mirror_size_cull_drops_far_statics_only() {
        assert!(!mirror_drops(0, false, 1., 1000.));
        assert!(mirror_drops(100, false, 1., 101.));
        assert!(!mirror_drops(100, false, 1., 99.));
        assert!(!mirror_drops(100, true, 1., 1000.));
    }

    /// The desktop keeps the original's mirror; the mobile preset has none.
    #[test]
    fn mobile_preset_has_no_mirror_and_the_desktop_the_original() {
        assert_eq!(default_mirror(false), Mirror(Some((MIRROR_SIZE, 1))));
        assert_eq!(default_mirror(true), Mirror(None));
    }

    #[test]
    fn mirror_setting_parses_off_size_and_interval() {
        assert_eq!(Mirror::parse("off"), Some(Mirror(None)));
        assert_eq!(Mirror::parse("256x64"), Some(Mirror(Some((UVec2::new(256, 64), 1)))));
        assert_eq!(Mirror::parse("512x128/2"), Some(Mirror(Some((UVec2::new(512, 128), 2)))));
        assert_eq!(Mirror::parse("0x64"), None);
        assert_eq!(Mirror::parse("256x64/0"), None);
        assert_eq!(Mirror::parse("on"), None);
    }

    /// FIDELITY_BACKLOG row 94 on the Lacetti: the wheel's s times the lock
    /// is the front wheels' centre angle, between the inner and outer wheel.
    /// Keyboard (assisted): a tap, a hold and the releases move s smoothly
    /// and back to 0. Wheel device (unassisted): s is the raw command −E30.
    /// Prints the time series (`--nocapture`).
    #[test]
    #[ignore = "needs GRID_GAME_ROOT"]
    fn lacetti_wheel_follows_the_front_wheels() {
        use grid_tools::source_vehicle::{assists, Controls, Runtime, DELTA};
        let root = std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT");
        let word = |v: &[u32], o: usize| f32::from_bits(v[o / 4]);
        let yaw = |v: &[u32], i: usize| {
            let w = 0x1990 + i * 0x150;
            let toe = if word(v, w) < 0. { -word(v, w + 0xe8) } else { word(v, w + 0xe8) };
            word(v, w + 0x24).atan2(word(v, w + 0x20)) + toe + word(v, 0x22a0 + i * 4)
        };
        for input in [assists::Input::Keyboard, assists::Input::Wheel] {
            let mut runtime = Runtime::lacetti(Path::new(&root), "slot_00", 1).unwrap();
            runtime.set_assists(assists::Assists { input, ..runtime.assists }).unwrap();
            // Keyboard: rest, a 0.05 s tap, release, a 1 s hold, release;
            // then a pad stick (the same assisted class) held at half.
            // Wheel: a ramp from full left to full right over 2 s.
            let script: Vec<f32> = match input {
                assists::Input::Keyboard => [(0.2, 0.), (0.05, 1.), (0.6, 0.), (1., 1.), (1., 0.), (1., 0.5), (1., 0.)]
                    .iter()
                    .flat_map(|&(t, c)| std::iter::repeat_n(c, (t / DELTA) as usize))
                    .collect(),
                assists::Input::Wheel => {
                    let n = (2. / DELTA) as usize;
                    (0..=n).map(|k| 2. * k as f32 / n as f32 - 1.).collect()
                }
            };
            let (mut last, mut largest_step) = (0_f32, 0_f32);
            for (k, &c) in script.iter().enumerate() {
                runtime.tick(Controls { steering: c, ..Default::default() }).unwrap();
                let v = &runtime.state.car.owner.vehicle;
                let s = steering(v);
                let lock = word(v, 0xe54);
                let (l, r) = (yaw(v, 2), yaw(v, 3));
                let centre = -s * lock;
                if k % 5 == 0 {
                    println!("{input:?} t={:.3} command={c} e30={:.4} s={s:.4} angle={centre:.4} fl={l:.4} fr={r:.4}", k as f32 * DELTA, word(v, 0xe30));
                }
                assert!(centre >= l.min(r) - 1e-4 && centre <= l.max(r) + 1e-4, "{input:?} tick {k}: {centre} not between {l} and {r}");
                if input == assists::Input::Wheel {
                    assert!((s + word(v, 0xe30)).abs() < 2e-3, "tick {k}: s {s} e30 {}", word(v, 0xe30));
                }
                largest_step = largest_step.max((s - last).abs());
                last = s;
            }
            if input == assists::Input::Keyboard {
                assert!(largest_step < 0.2, "largest step {largest_step}");
                assert!(last.abs() < 0.01, "after the release {last}");
            }
            println!("{input:?} largest step per tick {largest_step}");
        }
    }
}
