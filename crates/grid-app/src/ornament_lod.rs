//! Track ornament levels of detail as in the original (docs/TRACK_LOD.md).
//! Every placed object (barriers, props, Washington's buildings) has up to
//! three levels in `objects.pssg`; the route's `ornament_attributes.xml`
//! gives each prototype the distances d0, d1 and D. Each frame every
//! instance gets `v` from the distance to the near side of its box along the
//! line to its centre, warped by the camera's FOV (0x965790), and draws the
//! levels whose range holds `v` (0x95D2A0, 0x96EC80): level 0 inside d0,
//! level 1 to d1, level 2 to D, nothing beyond D. "scenery" prototypes (the
//! buildings) stretch each finer level 20 m into the next and cross-fade
//! there; the port switches in the middle of that overlap. Shadows use level
//! 1 at every distance inside D (0x96EC80 pass 0x401): it casts from the
//! shadow layer, which no camera draws, while another level is shown.
//!
//! The original switches levels and culls at D at once. The port fades each
//! change over [`FADE_SECONDS`] instead (owner, 2026-11-02: nothing should
//! appear in view): the old and the new level are drawn with Bevy's
//! complementary dither (`VisibilityRange`), so every pixel shows one of
//! them, and an instance entering or leaving D dithers in or out. A camera
//! cut switches at once. `GRID_ORNAMENT_FADE=0` keeps the hard switch.
//!
//! Level entities are not merged by `static_batch`: a merged mesh would be
//! rebuilt whenever one of its instances changes level. Common build;
//! `GRID_ORNAMENT_LOD=0` keeps every ornament at level 0 (comparisons).
use bevy::{
    asset::uuid_handle,
    camera::{
        primitives::Aabb,
        visibility::{RenderLayers, VisibilityRange, VisibilitySystems},
    },
    light::NotShadowCaster,
    mesh::MeshTag,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
    transform::TransformSystems,
};
use std::collections::HashMap;

const SHADOW_SHADER: Handle<Shader> = uuid_handle!("3e9a5c71-0b8d-4f26-9a47-c5d1e2f80b64");
/// A shadow-level part's shadow while its instance crosses D (`shadow_proxies`).
type ShadowMaterial = ExtendedMaterial<StandardMaterial, ShadowFade>;

/// Bevy 0.19's shadow pass takes no visibility-range dither
/// (`specialize_shadows` never sets `VISIBILITY_RANGE_DITHER`), so a fading
/// instance casts through a proxy whose prepass dithers by its mesh tag
/// (`ornament_shadow_fade.wgsl`).
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
struct ShadowFade {
    #[uniform(100)]
    marker: Vec4,
}

impl MaterialExtension for ShadowFade {
    // The prepass pipeline defines VERTEX_OUTPUT_INSTANCE_INDEX itself.
    fn prepass_fragment_shader() -> ShaderRef {
        SHADOW_SHADER.into()
    }
}

/// Per shadow-level part fading across D: its proxy and whether the part
/// cast no shadow before (then it keeps none).
#[derive(Resource, Default)]
struct ShadowProxies {
    proxies: bevy::ecs::entity::EntityHashMap<(Entity, bool)>,
    materials: HashMap<AssetId<StandardMaterial>, Option<Handle<ShadowMaterial>>>,
    /// By entity index: a part with this index was given a proxy and not
    /// yet released. A part whose index is unmarked has no proxy, so a part
    /// that casts no proxy this frame needs no map lookup (row 484). An
    /// index stays marked past a despawned part; that costs only a lookup.
    marked: Vec<bool>,
}

type Levelled<'w, 's> = Query<'w, 's, (Entity, &'static OrnamentLevel), With<RenderLayers>>;

impl ShadowProxies {
    /// The parts that may have something to do in a frame: those of a fading
    /// instance and those marked, in query order. Two columns answer that;
    /// fetching everything [`shadow_proxies`] needs for each of thousands of
    /// quiet parts took 3-4 % of the main thread (row 627).
    fn candidates(&self, parts: &Levelled, fading: &[bool]) -> Vec<Entity> {
        let mut out = Vec::new();
        if self.proxies.is_empty() && !fading.contains(&true) {
            return out;
        }
        let wanted = |part: Entity, level: &OrnamentLevel| fading[level.instance as usize] || self.marked(part);
        if let Ok(tables) = parts.contiguous_iter() {
            for (entities, levels) in tables {
                let rows = entities.iter().zip(levels);
                out.extend(rows.filter(|&(&part, level)| wanted(part, level)).map(|(&part, _)| part));
            }
        } else {
            out.extend(parts.iter().filter(|&(part, level)| wanted(part, level)).map(|(part, _)| part));
        }
        out
    }

    fn marked(&self, part: Entity) -> bool {
        self.marked.get(part.index_u32() as usize).copied().unwrap_or(false)
    }

    fn mark(&mut self, part: Entity, on: bool) {
        let i = part.index_u32() as usize;
        if self.marked.len() <= i {
            self.marked.resize(i + 1, false);
        }
        self.marked[i] = on;
    }
}

/// `GRID_ORNAMENT_PROXY_SKIP`: `0` looks every part up in the proxy map as
/// before row 484; `check` looks every part up and counts the parts with a
/// proxy whose index was unmarked (must stay 0).
fn proxy_skip() -> Skip {
    static MODE: std::sync::OnceLock<Skip> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| {
        let mode = match crate::dev::var("GRID_ORNAMENT_PROXY_SKIP").as_deref() {
            Ok("0") => Skip::Off,
            Ok("check") => Skip::Check,
            _ => Skip::On,
        };
        if mode != Skip::On {
            println!("ornament_proxy_skip mode={}", if mode == Skip::Off { "0" } else { "check" });
        }
        mode
    })
}

/// Reference FOV of the distances: 55 degrees (0x979430, tan(0.47996554)).
pub(crate) const REFERENCE_HALF_FOV: f32 = 0.479_965_54;
/// Overlap of a scenery level into the next, metres (0x95D2A0).
const SCENERY_OVERLAP: f32 = 20.;
/// `lod_distance_00..02` of a prototype without a record (0x9522F0).
pub const DEFAULT_DISTANCES: [f32; 3] = [30., 60., 100.];

/// Length of a level change or of an appearance at D, seconds [authored].
pub const FADE_SECONDS: f32 = 0.4;
/// A camera move this long in one frame is a cut: levels switch at once.
pub const CUT_METRES: f32 = 20.;
/// Width of the dither ramps in [`fade_range`], metres: so wide that the
/// camera distance (under 30 km) moves the dither level by under 0.5.
const RAMP: f32 = 1.0e6;
/// Dither steps of Bevy's crossfade (`visibility_range_dither`).
const STEPS: f32 = 16.;

pub fn enabled() -> bool {
    crate::dev::var("GRID_ORNAMENT_LOD").map_or(true, |v| v != "0")
}

pub fn fade_enabled() -> bool {
    crate::dev::var("GRID_ORNAMENT_FADE").map_or(true, |v| v != "0")
}

/// The range a level entity carries: fully drawn (`step` 0 of a fade-out),
/// or `step` of 16 into a fade-in (`appearing`) or a fade-out. The ramps
/// start at negative distances [`RAMP`] wide, so the dither step does not
/// depend on the camera distance, and only 33 distinct ranges exist (Bevy
/// never reuses a range's GPU slot). An entity carries one only while it
/// fades: Bevy checks every ranged entity each frame and re-extracts all of
/// them when one changes, and the dither variant discards, which costs the
/// main pass its early depth test (F703); [`respecialize_ranged`] keeps the
/// pipeline in step. Car levels fade with it too (`car_batch`).
pub fn fade_range(appearing: bool, step: u8) -> VisibilityRange {
    let shift = f32::from(step.min(16)) / STEPS * RAMP;
    if appearing {
        VisibilityRange {
            start_margin: -shift..RAMP - shift,
            end_margin: 10. * RAMP..11. * RAMP,
            use_aabb: false,
        }
    } else {
        VisibilityRange {
            start_margin: -3. * RAMP..-2. * RAMP,
            end_margin: -shift..RAMP - shift,
            use_aabb: false,
        }
    }
}

/// A level change in progress: `from` dithers out while `to` dithers in,
/// `t` from 0 to 1 (1: done, only `to` drawn).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fade {
    from: u8,
    to: u8,
    t: f32,
}

impl Fade {
    pub(crate) const NONE: Self = Self { from: NONE, to: NONE, t: 1. };

    /// Step to `target` for a frame of `step` (fraction of the fade).
    pub(crate) fn advance(&mut self, target: u8, step: f32, cut: bool) {
        if cut {
            *self = Self { from: target, to: target, t: 1. };
        } else if target == self.to {
            self.t = (self.t + step).min(1.);
        } else if target == self.from && self.t < 1. {
            // Back to the level that was fading out: reverse.
            *self = Self { from: self.to, to: target, t: (1. - self.t + step).min(1.) };
        } else {
            // A new change: from the level that shows most now.
            let from = if self.t >= 0.5 { self.to } else { self.from };
            *self = Self { from, to: target, t: step.min(1.) };
        }
    }

    /// How `level` is drawn: `None` hidden, else (appearing, dither step).
    pub(crate) fn draw(&self, level: u8) -> Option<(bool, u8)> {
        let step = (self.t * STEPS).round() as u8;
        if self.t >= 1. || self.from == self.to {
            (level == self.to).then_some((false, 0))
        } else if level == self.to {
            Some((true, step))
        } else if level == self.from {
            Some((false, step))
        } else {
            None
        }
    }

    /// The instance's presence fading in or out across D, as [`Self::draw`].
    fn presence(&self) -> Option<(bool, u8)> {
        let step = (self.t * STEPS).round() as u8;
        if self.t < 1. && self.from == NONE {
            Some((true, step))
        } else if self.t < 1. && self.to == NONE {
            Some((false, step))
        } else if self.to == NONE {
            None
        } else {
            Some((false, 0))
        }
    }
}

/// One prototype: `lod_distance_00..02`, its level count, whether it is
/// in the `scenery` category and whether its last level is an impostor
/// card (trees), whose copy turned to the sun casts the shadow.
#[derive(Clone, Debug)]
pub struct Type {
    pub distances: [f32; 3],
    pub levels: u8,
    pub scenery: bool,
    pub impostor: bool,
    /// `None` for trees, which use their own probe selection.
    pub route_probe_key: Option<bool>,
    /// The authored prototype participates in the independent group traversal.
    pub reflection_group: bool,
}

impl Type {
    /// Pass 0x404 replaces the non-key range before the box-distance
    /// metric (0x96FBC0). Pass 0x402 instead drops non-key types entirely.
    pub(crate) fn planar_range(&self) -> f32 {
        if self.route_probe_key == Some(false) { 70. } else { self.distances[2] }
    }
}

/// One placed instance: its type and world box.
#[derive(Clone, Debug)]
pub struct Instance {
    pub kind: u32,
    pub min: Vec3,
    pub max: Vec3,
    /// Slot-2 ID from the route's `ornaments.bin`; trees have their own namespace.
    pub authored_id: Option<u32>,
}

#[derive(Clone, Copy)]
pub(crate) struct ExternalPlacement {
    pub transform: Mat4,
    pub breakable: Option<usize>,
    pub min: Vec3,
    pub max: Vec3,
    pub range: f32,
}

pub(crate) fn placed_bounds(bounds: [f32; 6], m: Mat4) -> (Vec3, Vec3) {
    let [x0, y0, z0, x1, y1, z1] = bounds;
    let (a, b) = (Vec3::new(x0, y0, z0), Vec3::new(x1, y1, z1));
    let (lo, hi) = (a.min(b), a.max(b));
    let (mut min, mut max) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for c in 0..8 {
        let corner = Vec3::select(BVec3::new(c & 1 != 0, c & 2 != 0, c & 4 != 0), hi, lo);
        let w = m.transform_point3(corner);
        min = min.min(w);
        max = max.max(w);
    }
    (min, max)
}

impl Levels {
    pub(crate) fn collect_external(
        &mut self,
        objects: &grid_formats::pssg::Tree<'_>,
        entities: &[grid_formats::entities::Entity<'_>],
        breakables: &std::collections::BTreeMap<usize, usize>,
        library: &grid_formats::ornaments::Ornaments<'_>,
    ) {
        use std::collections::{BTreeMap, BTreeSet};

        if self.types.is_empty() {
            return;
        }
        let mut roots = BTreeMap::new();
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for (index, entity) in entities.iter().enumerate() {
            let mut placed = BTreeSet::new();
            for renderable in &entity.renderables {
                if renderable.container != b"objects.pssg" {
                    continue;
                }
                let root = *roots.entry(renderable.node).or_insert_with(|| {
                    grid_formats::scene::enclosing_root(objects, renderable.node)
                });
                if let Some(prototype) = root
                    && placed.insert(prototype)
                {
                    groups
                        .entry(prototype)
                        .or_default()
                        .push((entity.transform, breakables.get(&index).copied()));
                }
            }
        }
        for (prototype, placements) in groups {
            let Some((p, kind)) = library
                .prototypes
                .iter()
                .zip(&self.types)
                .find(|(p, _)| Some(p.name) == prototype.strip_suffix(b" Root"))
            else {
                continue;
            };
            let range = kind.planar_range();
            let instances = placements
                .into_iter()
                .map(|(matrix, breakable)| {
                    let transform = Mat4::from_cols_array(&matrix);
                    let (min, max) = placed_bounds(p.bounds, transform);
                    ExternalPlacement {
                        transform,
                        breakable,
                        min,
                        max,
                        range,
                    }
                })
                .collect();
            self.external.insert(
                prototype.to_vec(),
                (kind.levels.saturating_sub(1), instances),
            );
        }
    }
}

/// What the loader found; the spawn turns it into [`Lods`] and
/// [`OrnamentLevel`] components.
#[derive(Default)]
pub struct Levels {
    pub types: Vec<Type>,
    pub instances: Vec<Instance>,
    pub authored_count: u32,
    /// Part name -> its level and the instance of each matrix.
    pub parts: HashMap<String, (u8, Vec<u32>)>,
    /// Startup placements with no usable slot-2 box. Multiple startup
    /// renderables of one entity can refer to the same enclosing root.
    pub(crate) external: HashMap<Vec<u8>, (u8, Vec<ExternalPlacement>)>,
    /// Derived street lamps: place and height (night_shadows/places.rs).
    pub(crate) lamps: Vec<Vec4>,
}

#[derive(Resource)]
pub struct Lods {
    types: Vec<Type>,
    instances: Vec<Instance>,
    pub(crate) authored_count: u32,
    /// Per instance this frame: the level shown (`NONE` when culled) and
    /// whether it is inside D.
    shown: Vec<u8>,
    /// Per instance: the fade between the drawn levels.
    fades: Vec<Fade>,
    /// Per instance: whether this frame's step changed its fade.
    faded: Vec<bool>,
    /// The warm-up state of the last `select`; `None` before the first.
    warming: Option<bool>,
    /// The camera position of the last frame (cut detection).
    eye: Option<Vec3>,
    reach: Reach,
}

/// How far the camera may move before an instance has to be measured again
/// (row 758). An instance's distance changes by a bounded amount for each
/// metre the camera moves, so one far from every distance at which its level
/// changes keeps that level for a known stretch, whatever the direction.
#[derive(Default)]
struct Reach {
    /// The length of the camera's path since the start.
    travel: f64,
    /// Per instance the path length up to which its level holds.
    until: Vec<f64>,
    /// The view's `k` and per type [`switches`] for it.
    k: f32,
    switches: Vec<Vec<f32>>,
}

/// An instance this close to a switch, metres, is measured in every frame:
/// far more than the rounding of the distances.
const REACH_MARGIN: f32 = 0.05;

/// The distances at which a type's level can change in a view of `k`: the
/// ends of its ranges and the middle of its overlaps ([`level`]), by the
/// inverse of [`metric`].
fn switches(kind: &Type, k: f32) -> Vec<f32> {
    let far = kind.distances[2];
    let ends = (0..kind.levels.max(1)).flat_map(|i| {
        let [r0, r1, r2] = range(kind, i);
        [r0, r1, r0 + 0.5 * r2]
    });
    // `v` = 1 only means inside the box or at it: no switch.
    let distances = ends.filter(|&v| v != 1.).map(|v| {
        let y = 1. - v;
        far * (y * k / (1. + y * (k - 1.)))
    });
    distances.chain([far]).collect()
}

/// How far the camera may move from `eye` before the instance can reach a
/// switch. Its distance is that of its centre less the box's half extents
/// along the view direction. Within half the centre's distance `r` that
/// direction turns by at most `2 / r` a metre.
fn holds_for(instance: &Instance, switches: &[f32], eye: Vec3) -> f32 {
    let r = ((instance.min + instance.max) * 0.5).distance(eye);
    let half = (instance.max - instance.min).length() * 0.5;
    let d = near_distance(instance.min, instance.max, eye);
    let gap = switches.iter().map(|s| (d - s).abs()).fold(f32::INFINITY, |a, b| if a < b { a } else { b });
    let far = (gap - REACH_MARGIN) / (1. + 2. * half / r);
    // Not a number (a box at the camera, an empty type) holds for nothing.
    if far > 0. { far.min(r * 0.5) } else { 0. }
}

impl Lods {
    /// Each instance's level and fade for this frame's camera. `mode`
    /// [`Skip::Off`] measures every instance; [`Skip::Check`] too, and counts
    /// those that a skip would have left wrong. `changed` hears of each
    /// change of a level. Returns the numbers of skipped and wrong ones.
    fn follow(
        &mut self,
        (eye, k): (Vec3, f32),
        (step, cut): (f32, bool),
        mode: Skip,
        mut changed: impl FnMut(&Instance, &Type, u8, u8),
    ) -> (u64, u64) {
        let reach = &mut self.reach;
        reach.travel += self.eye.map_or(0., |last| f64::from(last.distance(eye)));
        self.eye = Some(eye);
        if reach.k != k || reach.until.len() != self.instances.len() {
            reach.k = k;
            reach.switches = self.types.iter().map(|kind| switches(kind, k)).collect();
            reach.until.clear();
        }
        if cut {
            reach.until.clear();
        }
        reach.until.resize(self.instances.len(), f64::NEG_INFINITY);
        let (mut skipped, mut wrong) = (0, 0);
        let instances = self.instances.iter().zip(&mut self.shown).zip(&mut self.fades).zip(&mut self.faded);
        for ((((instance, shown), fade), faded), until) in instances.zip(&mut reach.until) {
            let holds = reach.travel < *until;
            if holds && mode == Skip::On {
                *faded = false;
                skipped += 1;
                continue;
            }
            let kind = &self.types[instance.kind as usize];
            let new = level(kind, metric(instance.min, instance.max, eye, k, kind.distances[2]));
            if new != *shown {
                changed(instance, kind, *shown, new);
            }
            let before = *fade;
            fade.advance(new, step, cut);
            *faded = *fade != before;
            if holds {
                skipped += 1;
                wrong += u64::from(new != *shown || *faded);
            }
            *shown = new;
            // A finished fade stays as it is while the level does.
            if mode != Skip::Off && fade.t >= 1. {
                *until = reach.travel + f64::from(holds_for(instance, &reach.switches[instance.kind as usize], eye));
            }
        }
        (skipped, wrong)
    }
}

pub(crate) const NONE: u8 = u8::MAX;

#[derive(Component)]
#[require(crate::pipeline_warmup::Fades)]
pub struct OrnamentLevel {
    pub instance: u32,
    pub level: u8,
}

#[derive(Clone, Copy)]
pub(crate) struct ReflectionPlacement {
    pub(crate) id: u32,
    pub(crate) min: Vec3,
    pub(crate) max: Vec3,
    pub(crate) range: f32,
    /// Distant types are visited outside the ordinary visibility tree.
    /// Keep their authored far extent separate from the pass-specific range.
    pub(crate) distant: Option<f32>,
}

impl Lods {
    /// Select the coarse reflection section independently of ordinary colour
    /// LOD and car-cube key-feature membership.
    pub(crate) fn planar_placement(&self, part: &OrnamentLevel) -> Option<ReflectionPlacement> {
        let instance = self.instances.get(part.instance as usize)?;
        let kind = self.types.get(instance.kind as usize)?;
        kind.route_probe_key?;
        let id = instance.authored_id?;
        (part.level == kind.levels.saturating_sub(1)).then_some(ReflectionPlacement {
            id,
            min: instance.min,
            max: instance.max,
            range: kind.planar_range(),
            distant: kind.reflection_group.then_some(kind.distances[2]),
        })
    }

    pub(crate) fn reflection_placement(&self, part: &OrnamentLevel) -> Option<ReflectionPlacement> {
        let instance = self.instances.get(part.instance as usize)?;
        let kind = self.types.get(instance.kind as usize)?;
        self.planar_placement(part).filter(|_| kind.route_probe_key == Some(true))
    }

    pub(crate) fn is_route_ornament(&self, instance: u32) -> bool {
        self.types[self.instances[instance as usize].kind as usize].route_probe_key.is_some()
    }
}

impl Levels {
    pub(crate) fn route_probe_level(&self, instance: u32) -> Option<u8> {
        let kind = &self.types[self.instances[instance as usize].kind as usize];
        (kind.route_probe_key == Some(true)).then_some(kind.levels.saturating_sub(1))
    }

    /// The level that casts the type's shadow: level 1 when it has one. A
    /// tree casts through its full level where its card does not
    /// ([`crate::source_trees::card_shadows`]).
    pub fn shadow_level(&self, instance: u32) -> u8 {
        shadow_level(
            &self.types[self.instances[instance as usize].kind as usize],
            crate::source_trees::card_shadows(),
        )
    }
}

fn shadow_level(kind: &Type, cards: bool) -> u8 {
    u8::from(kind.levels >= 2 && (cards || !kind.impostor))
}

pub fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        select
            .run_if(resource_exists::<Lods>)
            .after(TransformSystems::Propagate)
            .before(VisibilitySystems::VisibilityPropagate),
    );
    if app.get_sub_app(bevy::render::RenderApp).is_some() {
        app.world_mut()
            .resource_mut::<Assets<Shader>>()
            .insert(
                SHADOW_SHADER.id(),
                Shader::from_wgsl(include_str!("ornament_shadow_fade.wgsl"), "grid_ornament_shadow_fade.wgsl"),
            )
            .expect("ornament shadow fade shader");
        app.add_plugins(MaterialPlugin::<ShadowMaterial>::default())
            .init_resource::<ShadowProxies>()
            .add_systems(
                PostUpdate,
                shadow_proxies
                    .run_if(resource_exists::<Lods>)
                    .after(select)
                    // Read the same phase as select and the range update. Advancing
                    // first moves the shadow hand-off a frame early, into bloom history.
                    // Keep the new proxies deferred until both queries have run.
                    .before_ignore_deferred(crate::pipeline_warmup::AdvanceWarmup)
                    .before(VisibilitySystems::VisibilityPropagate),
            );
    }
    // After every range change of the frame (ornaments here, car levels before
    // transform propagation, drivers in Update) and before Bevy decides which
    // meshes to re-specialize this frame (`check_entities_needing_specialization`
    // follows this system); one frame late, the mesh discards for a frame.
    app.add_systems(
        PostUpdate,
        respecialize_ranged
            .after(select)
            .after(TransformSystems::Propagate)
            .before(bevy::mesh::mark_3d_meshes_as_changed_if_their_assets_changed),
    );
}

/// A shadow-level part whose instance crosses D casts through a proxy that
/// dithers in the shadow map like the colour fade (owner 2026-11-03: nothing
/// should appear in view; F713); the part itself casts none meanwhile.
///
/// A level change keeps the shadow level, and the part casts itself through
/// its colour fade ([`select`] stops its fade-out one step short; F745). A
/// proxy starts with the part's world transform and bounds, so its first
/// frame casts where the part is and not at the origin (F743).
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn shadow_proxies(
    lods: Res<Lods>,
    mut state: ResMut<ShadowProxies>,
    parts: Query<
        (
            Entity,
            &OrnamentLevel,
            &Mesh3d,
            Option<&MeshMaterial3d<StandardMaterial>>,
            Option<&crate::mapped_ornament::ShadowBase>,
            &GlobalTransform,
            Option<&Aabb>,
            Has<NotShadowCaster>,
            Option<&crate::source_trees::ShadowTwin>,
            Option<&MeshTag>,
            Has<bevy::pbr::ReverseDirectionalShadowCulling>,
        ),
        With<RenderLayers>,
    >,
    levels: Levelled,
    mut tags: Query<&mut MeshTag, Without<OrnamentLevel>>,
    standard: Res<Assets<StandardMaterial>>,
    mut materials: ResMut<Assets<ShadowMaterial>>,
    mut commands: Commands,
    warm: Option<Res<crate::pipeline_warmup::Warmup>>,
) {
    let state = &mut *state;
    // Pipeline warm-up: every shadow-level part casts through a step-0 proxy.
    let warming = warm.is_some_and(|w| w.proxies());
    let skip = proxy_skip();
    let mut unmarked = 0;
    let presence = |fade: Fade| fade.presence().filter(|&(appearing, step)| appearing || step > 0);
    let list: Vec<Entity> = if skip == Skip::On && !warming {
        let fading: Vec<bool> = lods.fades.iter().map(|&fade| presence(fade).is_some()).collect();
        state.candidates(&levels, &fading)
    } else {
        levels.iter().map(|(part, _)| part).collect()
    };
    for (part, level, mesh, material, mapped_base, transform, aabb, shadowless, twin, tag, reverse_cull)
        in parts.iter_many(&list)
    {
        let presence = presence(lods.fades[level.instance as usize]);
        // Without a presence step or the warm-up the part casts no proxy, so
        // only a part that holds one has anything to do.
        if presence.is_none() && !warming && skip != Skip::Off && !state.marked(part) {
            if skip == Skip::On {
                continue;
            }
            unmarked += u64::from(state.proxies.contains_key(&part));
            continue;
        }
        let casts = !shadowless || state.proxies.contains_key(&part);
        let step = match presence {
            Some((appearing, step)) if casts => Some(step.min(31) as u32 | if appearing { 32 } else { 0 }),
            _ if warming && casts => Some(0),
            _ => None,
        };
        let source_flags = tag.map_or(0, |tag| tag.0 & crate::object_materials::OPAQUE_CSM_TAG);
        let step = step.map(|step| step | source_flags);
        match (step, state.proxies.get(&part).copied()) {
            (Some(tag), Some((proxy, _))) => {
                if let Ok(mut current) = tags.get_mut(proxy) {
                    current.set_if_neq(MeshTag(tag));
                }
            }
            (Some(tag), None) => {
                let Some(source) = material.map(|base| &base.0).or(mapped_base.map(|base| &base.0)) else { continue };
                let entry = state.materials.entry(source.id()).or_insert_with(|| {
                    let mut base = standard.get(source)?.clone();
                    // The fragment must run to dither: an opaque caster becomes
                    // a mask that keeps every texel; a blended one casts none.
                    base.alpha_mode = match base.alpha_mode {
                        AlphaMode::Opaque => AlphaMode::Mask(0.),
                        AlphaMode::Mask(cutoff) => AlphaMode::Mask(cutoff),
                        AlphaMode::AlphaToCoverage => AlphaMode::Mask(0.5),
                        _ => return None,
                    };
                    Some(materials.add(ShadowMaterial { base, extension: ShadowFade { marker: Vec4::ONE } }))
                });
                let Some(handle) = entry.clone() else { continue };
                // A facing placement's proxy casts its sun-facing twin's
                // quads (row 122), not the camera-facing ones.
                let mut proxy = commands.spawn((
                    Mesh3d(twin.map_or_else(|| mesh.0.clone(), |t| t.mesh.clone())),
                    MeshMaterial3d(handle),
                    transform.compute_transform(),
                    *transform,
                    MeshTag(tag),
                    crate::car_batch::shadow_layer(),
                ));
                if let Some(aabb) = aabb {
                    proxy.insert(*aabb);
                    // The same mesh has the same bounds: keep the part's, so
                    // Bevy does not walk the vertices again for each new proxy
                    // (row 173). A twin's quads differ, so Bevy bounds those.
                    if twin.is_none() {
                        proxy.insert(bevy::camera::visibility::NoAutoAabb);
                    }
                }
                if reverse_cull {
                    proxy.insert(bevy::pbr::ReverseDirectionalShadowCulling);
                }
                let proxy = proxy.id();
                commands.entity(part).insert(NotShadowCaster);
                state.proxies.insert(part, (proxy, shadowless));
                state.mark(part, true);
            }
            (None, Some((proxy, was_shadowless))) => {
                commands.entity(proxy).despawn();
                if !was_shadowless {
                    commands.entity(part).remove::<NotShadowCaster>();
                }
                state.proxies.remove(&part);
                state.mark(part, false);
            }
            (None, None) => {}
        }
    }
    if skip == Skip::Check {
        use std::sync::atomic::{AtomicU64, Ordering};
        static FRAMES: AtomicU64 = AtomicU64::new(0);
        static UNMARKED: AtomicU64 = AtomicU64::new(0);
        let frames = FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
        let unmarked = UNMARKED.fetch_add(unmarked, Ordering::Relaxed) + unmarked;
        if frames.is_multiple_of(300) {
            println!("ornament_proxy_skip_check frames={frames} unmarked={unmarked} proxies={}", state.proxies.len());
        }
    }
}

/// Bevy 0.19 re-specializes a mesh's pipeline only when its `Mesh3d` or
/// material changes (`check_entities_needing_specialization`), not when a
/// `VisibilityRange` is added or removed. A dither variant left without a
/// range reads no range and discards the whole mesh (F703), so every insert
/// and removal marks the entity's `Mesh3d` changed.
fn respecialize_ranged(
    mut meshes: Query<&mut Mesh3d>,
    added: Query<Entity, Added<VisibilityRange>>,
    mut removed: RemovedComponents<VisibilityRange>,
) {
    for entity in added.iter().chain(removed.read()) {
        if let Ok(mut mesh) = meshes.get_mut(entity) {
            mesh.set_changed();
        }
    }
}

impl Lods {
    pub fn new(levels: Levels) -> Self {
        println!(
            "ornament_lod version=1 types={} instances={} level_parts={} scenery_types={}",
            levels.types.len(),
            levels.instances.len(),
            levels.parts.len(),
            levels.types.iter().filter(|t| t.scenery).count()
        );
        Self {
            shown: vec![NONE; levels.instances.len()],
            fades: vec![Fade::NONE; levels.instances.len()],
            faded: vec![true; levels.instances.len()],
            warming: None,
            eye: None,
            reach: Reach::default(),
            types: levels.types,
            instances: levels.instances,
            authored_count: levels.authored_count,
        }
    }
}

/// The distance to the near side of a box, along the direction to its centre.
fn near_distance(min: Vec3, max: Vec3, eye: Vec3) -> f32 {
    let dir = ((min + max) * 0.5 - eye).normalize_or_zero();
    let near = Vec3::select(dir.cmpgt(Vec3::ZERO), min, max);
    (near - eye).dot(dir)
}

/// `v` of an instance (0x965790): 1 inside the box, 0 at or beyond `far`.
/// `k = tan(27.5 deg) / tan(fov/2)`.
pub fn metric(min: Vec3, max: Vec3, eye: Vec3, k: f32, far: f32) -> f32 {
    let d = near_distance(min, max, eye);
    if d <= 0. {
        1.
    } else if d >= far {
        0.
    } else {
        1. - d / ((1. - d / far) * (k - 1.) + 1.) / far
    }
}

/// Where a tree's card replaces its full tree, metres. The tree pass
/// (0x972500, thresholds from 0x986550 with `D = d1 - d0`) fades the full
/// tree in from d1 to `d0 + 0.75 D` and the card out from `d0 + 0.95 D` to
/// `d0 + 0.6 D`, both drawn in between; their weights are equal at
/// `d0 + 5/6 D` (Washington `large_tree` 30 / 150 m: 130 m). The port's
/// levels are exclusive, so it switches there with the ornament fade.
/// `GRID_TREE_SWITCH=d0` keeps the earlier switch at d0, for review.
pub fn impostor_switch(d0: f32, d1: f32) -> f32 {
    static AT_D0: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if d1 <= d0 || *AT_D0.get_or_init(|| crate::dev::var("GRID_TREE_SWITCH").is_ok_and(|v| v == "d0")) {
        d0
    } else {
        d0 + (d1 - d0) * 5. / 6.
    }
}

/// Level `i`'s range in `v` (0x95D2A0): drawn while `r0 < v <= r1`; `r2`
/// is the cross-fade width above `r0`. A tree (`impostor`) shows its full
/// tree out to [`impostor_switch`] and its card beyond.
pub fn range(kind: &Type, i: u8) -> [f32; 3] {
    let n = kind.levels.max(1);
    let [d0, d1, far] = kind.distances;
    let d = if kind.impostor { [impostor_switch(d0, d1), d1] } else { [d0, d1] };
    let v = |m: f32| (1. - m / far).clamp(0., 1.);
    if n == 1 {
        return [0., 1., 0.];
    }
    let ext = if kind.scenery { SCENERY_OVERLAP } else { 0. };
    let upper = if i == 0 { 1. } else { v(d[i as usize - 1]) };
    if i + 1 >= n {
        [0., upper, 0.]
    } else {
        let r0 = v(d[i as usize] + ext);
        [r0, upper, (v(d[i as usize]) - r0).clamp(0., 1.)]
    }
}

/// `GRID_ORNAMENT_SECTIONS=1`: every 300 frames, the mean wall time per
/// frame of `select`'s instance loop and part loop (diagnostic, row 484).
fn sections_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::dev::var("GRID_ORNAMENT_SECTIONS").is_ok_and(|v| v == "1"))
}

/// `GRID_ORNAMENT_PARTS=serial`: ask every part by itself whether it changed;
/// by default [`changed_parts`] finds the changed ones (only while quiet
/// parts are skipped: `GRID_ORNAMENT_SKIP=0` and `check` ask each part).
fn parts_scanned() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let serial = crate::dev::var("GRID_ORNAMENT_PARTS").is_ok_and(|v| v == "serial");
        if serial {
            println!("ornament_parts mode=serial");
        }
        !serial
    })
}

type PartTicks<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Ref<'static, OrnamentLevel>,
        Ref<'static, Visibility>,
        Option<Ref<'static, RenderLayers>>,
        Option<Ref<'static, VisibilityRange>>,
    ),
>;

/// The parts one of whose components changed, that lost one (`removed`), or
/// whose instance's fade stepped (`faded`, empty when none did), in table
/// order. Reads the change ticks as whole columns: nearly every part is
/// quiet, and a column of thousands of ticks compares in microseconds.
/// `false` when the components do not lie in columns.
fn changed_parts(
    parts: &PartTicks,
    faded: &[bool],
    removed: &bevy::ecs::entity::EntityHashSet,
    changed: &mut Vec<bool>,
    out: &mut Vec<Entity>,
) -> bool {
    use crate::columns::mark_changed;
    out.clear();
    let Ok(tables) = parts.contiguous_iter() else {
        return false;
    };
    for (entities, levels, visibility, layers, ranges) in tables {
        changed.clear();
        changed.resize(entities.len(), false);
        mark_changed(changed, &levels);
        mark_changed(changed, &visibility);
        if let Some(layers) = &layers {
            mark_changed(changed, layers);
        }
        if let Some(ranges) = &ranges {
            mark_changed(changed, ranges);
        }
        if !faded.is_empty() {
            for (changed, part) in changed.iter_mut().zip(levels.into_inner()) {
                *changed |= faded[part.instance as usize];
            }
        }
        if !removed.is_empty() {
            for (changed, entity) in changed.iter_mut().zip(entities) {
                *changed |= removed.contains(entity);
            }
        }
        out.extend(entities.iter().zip(&*changed).filter_map(|(&entity, &changed)| changed.then_some(entity)));
    }
    true
}

/// The colour level of an instance at `v`, `NONE` beyond D. In a scenery
/// overlap the finer level stays while its fade weight is at least one half.
pub fn level(kind: &Type, v: f32) -> u8 {
    if v <= 0. {
        return NONE;
    }
    for i in 0..kind.levels.max(1) {
        let [r0, r1, r2] = range(kind, i);
        if r0 < v && v <= r1 {
            let fading = r2 > 0. && v < r0 + r2;
            if !fading || (v - r0) / r2 >= 0.5 {
                return i;
            }
        }
    }
    // Only a fading finer level held `v`: the next one is drawn.
    (0..kind.levels.max(1))
        .rev()
        .find(|&i| {
            let [r0, r1, _] = range(kind, i);
            r0 < v && v <= r1
        })
        .unwrap_or(NONE)
}

/// `GRID_ORNAMENT_SKIP`: `0` writes every part each frame as before
/// (F1587) and measures every instance; `check` does both and counts the
/// parts and instances a skip would have left wrong.
#[derive(Clone, Copy, PartialEq)]
enum Skip {
    Off,
    On,
    Check,
}

fn skip_mode() -> Skip {
    static MODE: std::sync::OnceLock<Skip> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| match crate::dev::var("GRID_ORNAMENT_SKIP").as_deref() {
        Ok("0") => Skip::Off,
        Ok("check") => Skip::Check,
        _ => Skip::On,
    })
}

fn check_skip(frame: u64, quiet: u64, wrong: u64) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static QUIET: AtomicU64 = AtomicU64::new(0);
    static WRONG: AtomicU64 = AtomicU64::new(0);
    let quiet = QUIET.fetch_add(quiet, Ordering::Relaxed) + quiet;
    let wrong = WRONG.fetch_add(wrong, Ordering::Relaxed) + wrong;
    if frame.is_multiple_of(300) {
        println!("ornament_skip_check frames={frame} quiet_parts={quiet} wrong={wrong}");
    }
}

/// Selects each instance's level and fade, then writes the parts. A part's
/// writes depend only on its instance's fade, the warm-up state and its own
/// components, so a part is written only when one of them changed since the
/// last `select` (F1587): its fade stepped, the
/// warm-up started or ended, or a system (this one's deferred inserts and
/// removals included) added, changed or removed one of its components.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(crate) fn select(
    mut lods: ResMut<Lods>,
    camera: Query<(&GlobalTransform, &Projection), With<crate::ViewerCamera>>,
    mut parts: ParamSet<(
        PartTicks,
        Query<(
            Entity,
            Ref<OrnamentLevel>,
            &mut Visibility,
            Option<&mut RenderLayers>,
            Option<&mut VisibilityRange>,
        )>,
    )>,
    mut removed_ranges: RemovedComponents<VisibilityRange>,
    mut removed_layers: RemovedComponents<RenderLayers>,
    mut commands: Commands,
    time: Option<Res<Time>>,
    mut frame: Local<u64>,
    mut sections: Local<crate::section_timing::Sections<2>>,
    warm: Option<Res<crate::pipeline_warmup::Warmup>>,
    (mut changed, mut todo): (Local<Vec<bool>>, Local<Vec<Entity>>),
) {
    let Some((view, projection @ Projection::Perspective(lens))) = camera.iter().next() else {
        return;
    };
    let eye = view.translation();
    let k = REFERENCE_HALF_FOV.tan() / (lens.fov * 0.5).tan();
    let lods = &mut *lods;
    let cut = lods.eye.is_none_or(|last| last.distance(eye) > CUT_METRES) || !fade_enabled();
    let step = time.map_or(0., |t| t.delta_secs()) / FADE_SECONDS;
    *frame += 1;
    let trace = trace_enabled().then(|| projection.get_clip_from_view() * view.to_matrix().inverse());
    sections.start(sections_enabled());
    let mode = skip_mode();
    let (held, mut wrong) = lods.follow((eye, k), (step, cut), mode, |instance, kind, shown, new| {
        if let Some(clip_from_world) = trace
            && *frame > 1
        {
            trace_change(*frame, instance, kind, shown, new, eye, lens.fov, clip_from_world);
        }
    });
    sections.mark(0);
    let caster = RenderLayers::layer(0);
    let shadow_only = crate::car_batch::shadow_layer();
    // Pipeline warm-up (behind a cover): every level is drawn and casts; the
    // warm-up owns the ranges meanwhile.
    let warming = warm.is_some_and(|w| w.showing_all());
    let all = mode == Skip::Off || lods.warming != Some(warming);
    lods.warming = Some(warming);
    let removed: bevy::ecs::entity::EntityHashSet =
        removed_ranges.read().chain(removed_layers.read()).collect();
    let quiet = |entity: Entity, part: &Ref<OrnamentLevel>, visibility: &Mut<Visibility>, layers: &Option<Mut<RenderLayers>>, range: &Option<Mut<VisibilityRange>>| {
        !all
            && !lods.faded[part.instance as usize]
            && !part.is_changed()
            && !visibility.is_changed()
            && !layers.as_ref().is_some_and(|layers| layers.is_changed())
            && !range.as_ref().is_some_and(|range| range.is_changed())
            && !removed.contains(&entity)
    };
    let faded = if lods.faded.contains(&true) { &lods.faded[..] } else { &[] };
    let mut quiet_parts = held;
    if mode == Skip::On && !all && parts_scanned() && changed_parts(&parts.p0(), faded, &removed, &mut changed, &mut todo) {
        let mut parts = parts.p1();
        for &entity in &*todo {
            let Ok((_, part, mut visibility, mut layers, mut range)) = parts.get_mut(entity) else { continue };
            write_part(
                entity, &part, lods, warming, &caster, &shadow_only,
                &mut visibility, layers.as_mut(), range.as_mut(), &mut commands,
            );
        }
    } else {
        for (entity, part, mut visibility, mut layers, mut range) in &mut parts.p1() {
            let quiet = quiet(entity, &part, &visibility, &layers, &range);
            if quiet && mode == Skip::On {
                continue;
            }
            let wrote = write_part(
                entity, &part, lods, warming, &caster, &shadow_only,
                &mut visibility, layers.as_mut(), range.as_mut(), &mut commands,
            );
            quiet_parts += u64::from(quiet);
            wrong += u64::from(quiet && wrote);
        }
    }
    if mode == Skip::Check {
        check_skip(*frame, quiet_parts, wrong);
    }
    sections.mark(1);
    sections.finish("ornament_sections", ["instances", "parts"]);
}

/// Writes one part's visibility, layers and range; returns whether anything
/// was written or queued.
#[allow(clippy::too_many_arguments)]
fn write_part(
    entity: Entity,
    part: &OrnamentLevel,
    lods: &Lods,
    warming: bool,
    caster: &RenderLayers,
    shadow_only: &RenderLayers,
    visibility: &mut Mut<Visibility>,
    layers: Option<&mut Mut<RenderLayers>>,
    range: Option<&mut Mut<VisibilityRange>>,
    commands: &mut Commands,
) -> bool {
    let mut wrote = false;
    if warming {
        wrote |= visibility.set_if_neq(Visibility::Inherited);
        if let Some(layers) = layers
            && layers.clone().without(crate::car_reflections::LAYER) != *caster
        {
            **layers = caster.clone();
            wrote = true;
        }
        return wrote;
    }
    let fade = lods.fades[part.instance as usize];
    let colour = fade.draw(part.level);
    // The shadow level is drawn inside D, by the camera only while it is
    // a colour level; otherwise it fades with the instance's presence.
    let shadow_level = layers.is_some();
    let drawn = if shadow_level { colour.or(fade.presence()) } else { colour };
    wrote |= visibility.set_if_neq(if drawn.is_some() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    if let Some(layers) = layers {
        let want = if colour.is_some() { caster } else { shadow_only };
        if layers.clone().without(crate::car_reflections::LAYER) != *want {
            **layers = want.clone();
            wrote = true;
        }
    }
    // Bevy's light visibility check applies ranges as well: at a
    // fade-out's last step the range excludes every distance, so a
    // shadow-level part fading out as a colour level left every cascade
    // until its fade ended, and its shadow was missing for that frame
    // (row 115, F743/F745: buildings and trees flashed brighter as the car
    // approached). Bevy's shadow pass takes no dither, so the shadow level
    // stops one step short; the camera sees 1/16 of it for that frame.
    let drawn = drawn.map(|(appearing, step)| {
        (appearing, if shadow_level && !appearing { step.min(STEPS as u8 - 1) } else { step })
    });
    match (range, drawn) {
        (Some(range), Some((appearing, step))) if appearing || step > 0 => {
            wrote |= range.set_if_neq(fade_range(appearing, step));
        }
        (None, Some((appearing, step))) if appearing || step > 0 => {
            commands.entity(entity).insert(fade_range(appearing, step));
            wrote = true;
        }
        (Some(_), _) => {
            commands.entity(entity).remove::<VisibilityRange>();
            wrote = true;
        }
        (None, _) => {}
    }
    wrote
}

/// `GRID_ORNAMENT_LOD_TRACE=1`: print each on-screen level change (research).
pub fn trace_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::dev::var("GRID_ORNAMENT_LOD_TRACE").is_ok_and(|v| v == "1"))
}

/// One level change of an instance whose box centre is in the view: its
/// distance and its box diagonal in pixels of a 1080-row view.
#[allow(clippy::too_many_arguments)]
fn trace_change(frame: u64, instance: &Instance, kind: &Type, from: u8, to: u8, eye: Vec3, fov: f32, clip_from_world: Mat4) {
    let centre = (instance.min + instance.max) * 0.5;
    let clip = clip_from_world * centre.extend(1.);
    if clip.w <= 0. {
        return;
    }
    let ndc = clip.truncate() / clip.w;
    if ndc.x.abs() > 1.1 || ndc.y.abs() > 1.1 {
        return;
    }
    let distance = (centre - eye).length().max(0.1);
    let pixels = (instance.max - instance.min).length() / distance / (2. * (fov * 0.5).tan()) * 1080.;
    let name = |l: u8| if l == NONE { "none".to_string() } else { l.to_string() };
    println!(
        "ornament_change frame={frame} kind={} from={} to={} distance={distance:.1} far={:.0} levels={} scenery={} pixels={pixels:.0} ndc={:.2},{:.2}",
        instance.kind,
        name(from),
        name(to),
        kind.distances[2],
        kind.levels,
        u8::from(kind.scenery),
        ndc.x,
        ndc.y
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn building() -> Type {
        Type {
            distances: [100., 300., 700.],
            levels: 3,
            scenery: true,
            impostor: false,
            route_probe_key: Some(false),
            reflection_group: false,
        }
    }

    fn at(kind: &Type, metres: f32) -> u8 {
        let eye = Vec3::new(-metres, 0., 0.);
        level(kind, metric(Vec3::ZERO, Vec3::ONE, eye, 1., kind.distances[2]))
    }

    #[test]
    fn planar_range_replaces_only_the_non_key_ornament_distance() {
        let part = OrnamentLevel { instance: 0, level: 2 };
        let mut lods = Lods::new(Levels {
            types: vec![building()],
            instances: vec![Instance {
                kind: 0,
                // At the boundary the centre is exactly 128 m from the eye;
                // normalizing the axis does not round the near depth down.
                min: Vec3::new(-1., -1., -185.),
                max: Vec3::new(1., 1., -69.),
                authored_id: Some(12),
            }],
            authored_count: 13,
            ..Default::default()
        });
        for authored in [40., 450.] {
            lods.types[0].distances[2] = authored;
            lods.types[0].reflection_group = true;
            lods.types[0].route_probe_key = Some(false);
            let p = lods.planar_placement(&part).unwrap();
            assert_eq!(p.range, 70.);
            assert_eq!(p.distant, Some(authored));
            assert!(metric(p.min, p.max, Vec3::ZERO, 1., p.range) > 0.);
            assert_eq!(metric(p.min, p.max, Vec3::Z * 2., 1., p.range), 0.);
            assert_eq!(metric(p.min, p.max, Vec3::Z, 1., p.range), 0.);
            assert!(lods.reflection_placement(&part).is_none());
            lods.types[0].route_probe_key = Some(true);
            assert_eq!(lods.planar_placement(&part).unwrap().range, authored);
            assert_eq!(lods.reflection_placement(&part).unwrap().range, authored);
            lods.types[0].route_probe_key = None;
            assert!(lods.planar_placement(&part).is_none());
            assert!(lods.reflection_placement(&part).is_none());
        }
    }

    #[test]
    fn a_level_change_fades_over_the_fade_time() {
        let mut fade = Fade::NONE;
        fade.advance(2, 0.25, true);
        assert_eq!(fade.draw(2), Some((false, 0)));
        // 2 -> 1 over four frames: 1 dithers in while 2 dithers out.
        fade.advance(1, 0.25, false);
        assert_eq!((fade.draw(1), fade.draw(2), fade.draw(0)), (Some((true, 4)), Some((false, 4)), None));
        fade.advance(1, 0.25, false);
        fade.advance(1, 0.25, false);
        fade.advance(1, 0.25, false);
        assert_eq!((fade.draw(1), fade.draw(2)), (Some((false, 0)), None));
        // Back halfway: reversed, not restarted.
        fade.advance(2, 0.25, false);
        fade.advance(2, 0.25, false);
        fade.advance(1, 0.25, false);
        assert_eq!(fade, Fade { from: 2, to: 1, t: 0.75 });
        // Leaving D fades the presence out, a cut switches at once.
        fade.advance(NONE, 0.5, false);
        assert_eq!(fade.presence(), Some((false, 8)));
        fade.advance(1, 0., true);
        assert_eq!(fade.draw(1), Some((false, 0)));
    }

    #[test]
    fn fade_ranges_give_the_dither_step_at_any_distance() {
        // Bevy's get_visibility_range_dither_level, on the CPU.
        let dither = |r: &VisibilityRange, d: f32| -> i32 {
            let (offset, a, b) = if d >= r.end_margin.start {
                (0, r.end_margin.start, r.end_margin.end)
            } else {
                (-16, r.start_margin.start, r.start_margin.end)
            };
            offset + (((d - a) / (b - a) * 16.).round() as i32).clamp(0, 16)
        };
        for d in [0., 1., 250., 7000., 25000.] {
            for step in 0..=16u8 {
                let s = i32::from(step);
                assert_eq!(dither(&fade_range(true, step), d), s - 16, "in {step} at {d}");
                assert_eq!(dither(&fade_range(false, step), d), s, "out {step} at {d}");
                assert!(fade_range(true, step).is_visible_at_all(d));
                // The last fade-out step is culled outright.
                assert_eq!(fade_range(false, step).is_visible_at_all(d), step < 16);
            }
        }
        assert!(!fade_range(false, 0).is_abrupt());
    }

    #[test]
    fn levels_follow_the_attribute_distances() {

        let plain = Type {
            scenery: false,
            impostor: false,
            route_probe_key: Some(false),
            reflection_group: false,
            ..building()
        };
        assert_eq!(at(&plain, 50.), 0);
        assert_eq!(at(&plain, 150.), 1);
        assert_eq!(at(&plain, 400.), 2);
        assert_eq!(at(&plain, 800.), NONE);
        // Scenery keeps the finer level to the middle of its 20 m overlap.
        let scenery = building();
        assert_eq!(at(&scenery, 105.), 0);
        assert_eq!(at(&scenery, 115.), 1);
        assert_eq!(at(&scenery, 305.), 1);
        assert_eq!(at(&scenery, 315.), 2);
    }

    /// 4,000 frames of a random drive among 300 instances of every kind of
    /// type: skipping those whose level holds gives the levels, fades and
    /// marks of measuring all, through cuts, turns of the zoom and stops.
    #[test]
    fn held_levels_equal_measured_ones() {
        let mut state = 5u32;
        let mut random = move |n: u32| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) % n
        };
        let types: Vec<Type> = (0..24)
            .map(|i| {
                let d0 = 5. + random(80) as f32;
                let d1 = d0 + random(150) as f32;
                Type {
                    distances: [d0, d1, d1 + 1. + random(400) as f32],
                    levels: (i % 4) as u8,
                    scenery: i % 3 == 0,
                    impostor: i % 5 == 0,
                    route_probe_key: None,
                    reflection_group: false,
                }
            })
            .collect();
        let instances: Vec<Instance> = (0..300)
            .map(|_| {
                let mut at = |spread: u32| random(spread) as f32 - spread as f32 / 2.;
                let min = Vec3::new(at(1200), at(20), at(1200));
                let size = Vec3::new(random(60) as f32, random(20) as f32, random(9) as f32);
                Instance { kind: random(24), min, max: min + size, authored_id: None }
            })
            .collect();
        let lods = || Lods::new(Levels { types: types.clone(), instances: instances.clone(), ..Default::default() });
        let (mut all, mut held) = (lods(), lods());
        let (mut eye, mut speed, mut k) = (Vec3::ZERO, Vec3::X, 1.);
        let (mut skipped, mut changes) = (0, 0);
        for frame in 0..4000 {
            match random(200) {
                0 => k = [1., 1.3, 0.8][random(3) as usize],
                1..=20 => speed = Vec3::new(random(200) as f32 - 100., random(6) as f32 - 3., random(200) as f32 - 100.) / 70.,
                21..=23 => speed = Vec3::ZERO,
                _ => {}
            }
            if eye.length() > 700. {
                speed = -eye.normalize();
            }
            let cut = random(500) == 0;
            eye += if cut { Vec3::new(random(300) as f32, 0., random(300) as f32) } else { speed };
            let time = (0.04, cut || frame == 0);
            let (none, _) = all.follow((eye, k), time, Skip::Off, |_, _, _, _| changes += 1);
            assert_eq!(none, 0);
            skipped += held.follow((eye, k), time, Skip::On, |_, _, _, _| {}).0;
            assert_eq!(all.shown, held.shown, "frame {frame}");
            assert_eq!(all.fades, held.fades, "frame {frame}");
            assert_eq!(all.faded, held.faded, "frame {frame}");
        }
        assert!(changes > 1000, "{changes}");
        assert!(skipped > 4000 * 300 * 7 / 10, "{skipped}");
    }

    #[test]
    fn metric_measures_to_the_near_side_and_warps_by_fov() {
        // Inside the box: full detail.
        assert_eq!(metric(Vec3::ZERO, Vec3::ONE, Vec3::splat(0.5), 1., 100.), 1.);
        // 10 m to the near face at the reference FOV.
        let v = metric(Vec3::ZERO, Vec3::ONE, Vec3::new(-10., 0.5, 0.5), 1., 100.);
        assert!((v - 0.9).abs() < 1e-5, "{v}");
        // A narrower FOV (k > 1) brings it nearer, the cut-off stays at D.
        assert!(metric(Vec3::ZERO, Vec3::ONE, Vec3::new(-10., 0.5, 0.5), 2., 100.) > v);
        assert_eq!(metric(Vec3::ZERO, Vec3::ONE, Vec3::new(-101., 0.5, 0.5), 2., 100.), 0.);
    }

    #[test]
    fn two_levels_ignore_the_middle_distance() {
        let kind = Type {
            distances: [100., 9999., 400.],
            levels: 2,
            scenery: false,
            impostor: false,
            route_probe_key: Some(false),
            reflection_group: false,
        };
        assert_eq!(range(&kind, 1), [0., 0.75, 0.]);
        assert_eq!(shadow_level(&kind, true), 1);
        let single = Type { levels: 1, ..kind.clone() };
        assert_eq!(range(&single, 0), [0., 1., 0.]);
        assert_eq!(shadow_level(&single, true), 0);
        // A tree casts through its card, or in full where cards do not cast.
        let tree = Type { impostor: true, ..kind };
        assert_eq!((shadow_level(&tree, true), shadow_level(&tree, false)), (1, 0));
    }

    #[test]
    fn a_tree_switches_to_its_card_where_the_original_cross_fades() {
        let tree = Type {
            distances: [30., 150., 940.],
            levels: 2,
            scenery: false,
            impostor: true,
            route_probe_key: None,
            reflection_group: false,
        };
        assert_eq!(impostor_switch(30., 150.), 130.);
        assert_eq!(at(&tree, 100.), 0);
        assert_eq!(at(&tree, 125.), 0);
        assert_eq!(at(&tree, 135.), 1);
        assert_eq!(at(&tree, 900.), 1);
        assert_eq!(at(&tree, 950.), NONE);
        // Without a larger d1 it stays at d0.
        assert_eq!(impostor_switch(30., 30.), 30.);
    }

    #[test]
    fn installed_selector_handles_static_scene_lifecycle_without_driving() {
        // Exercise actual registration and PostUpdate selection, with no Driving
        // resource or renderer. GlobalTransform is supplied as it is after the
        // production transform-propagation boundary.
        let mut app = App::new();
        install(&mut app);
        let camera = app.world_mut().spawn((
            crate::ViewerCamera,
            GlobalTransform::from_translation(Vec3::new(-10., 0.5, 0.5)),
            Projection::Perspective(PerspectiveProjection {
                fov: REFERENCE_HALF_FOV * 2., ..default()
            }),
        )).id();
        let part = app.world_mut().spawn((
            OrnamentLevel { instance: 0, level: 0 },
            Visibility::Hidden,
        )).id();

        // Shared registration is safe before setup creates Lods (and in scenes
        // which never create one): resource_exists must prevent ResMut failure.
        app.world_mut().run_schedule(PostUpdate);
        assert_eq!(*app.world().get::<Visibility>(part).unwrap(), Visibility::Hidden);

        app.insert_resource(Lods::new(Levels {
            types: vec![building()],
            instances: vec![Instance { kind: 0, min: Vec3::ZERO, max: Vec3::ONE, authored_id: None }],
            ..Default::default()
        }));
        app.world_mut().run_schedule(PostUpdate);
        assert_eq!(*app.world().get::<Visibility>(part).unwrap(), Visibility::Inherited);

        // A real camera change must cull the same entity outside its stored D.
        *app.world_mut().get_mut::<GlobalTransform>(camera).unwrap() =
            GlobalTransform::from_translation(Vec3::new(-701., 0.5, 0.5));
        app.world_mut().run_schedule(PostUpdate);
        assert_eq!(*app.world().get::<Visibility>(part).unwrap(), Visibility::Hidden);

        // Removing a scene's Lods also leaves the shared selector safe.
        let _ = app.world_mut().remove_resource::<Lods>();
        app.world_mut().run_schedule(PostUpdate);
        assert_eq!(*app.world().get::<Visibility>(part).unwrap(), Visibility::Hidden);
    }

    #[test]
    fn a_quiet_part_follows_changes_from_other_systems() {
        // A part whose fade stands still is skipped; another system's write
        // to it is still answered at the next select, as when every part
        // was written each frame.
        let mut app = App::new();
        install(&mut app);
        app.world_mut().spawn((
            crate::ViewerCamera,
            GlobalTransform::from_translation(Vec3::new(-10., 0.5, 0.5)),
            Projection::Perspective(PerspectiveProjection {
                fov: REFERENCE_HALF_FOV * 2., ..default()
            }),
        ));
        let part = app.world_mut().spawn((
            OrnamentLevel { instance: 0, level: 0 },
            Visibility::Hidden,
        )).id();
        app.insert_resource(Lods::new(Levels {
            types: vec![building()],
            instances: vec![Instance { kind: 0, min: Vec3::ZERO, max: Vec3::ONE, authored_id: None }],
            ..Default::default()
        }));
        for _ in 0..3 {
            app.world_mut().run_schedule(PostUpdate);
        }
        assert_eq!(*app.world().get::<Visibility>(part).unwrap(), Visibility::Inherited);
        assert!(!app.world().resource::<Lods>().faded[0]);
        *app.world_mut().get_mut::<Visibility>(part).unwrap() = Visibility::Hidden;
        app.world_mut().run_schedule(PostUpdate);
        assert_eq!(*app.world().get::<Visibility>(part).unwrap(), Visibility::Inherited);
        app.world_mut().run_schedule(PostUpdate);
        assert_eq!(*app.world().get::<Visibility>(part).unwrap(), Visibility::Inherited);
    }

    /// 200 frames of random writes, inserts, removals and despawns on parts of
    /// every kind: the column scan names the parts that ask for a visit one by
    /// one, in the same order.
    #[test]
    fn the_column_scan_finds_the_parts_that_changed() {
        #[derive(Resource, Default)]
        struct Found(usize, usize);
        #[derive(Resource)]
        struct Faded(Vec<bool>);
        fn compare(
            parts: PartTicks,
            faded: Res<Faded>,
            mut removed_ranges: RemovedComponents<VisibilityRange>,
            mut removed_layers: RemovedComponents<RenderLayers>,
            mut found: ResMut<Found>,
        ) {
            let removed = removed_ranges.read().chain(removed_layers.read()).collect();
            let some = if faded.0.contains(&true) { &faded.0[..] } else { &[] };
            let (mut changed, mut scanned) = (vec![true; 3], vec![Entity::PLACEHOLDER]);
            assert!(changed_parts(&parts, some, &removed, &mut changed, &mut scanned));
            let each: Vec<Entity> = parts
                .iter()
                .filter(|(entity, part, visibility, layers, range)| {
                    faded.0[part.instance as usize]
                        || part.is_changed()
                        || visibility.is_changed()
                        || layers.as_ref().is_some_and(|l| l.is_changed())
                        || range.as_ref().is_some_and(|r| r.is_changed())
                        || removed.contains(entity)
                })
                .map(|(entity, ..)| entity)
                .collect();
            assert_eq!(scanned, each);
            found.0 += each.len();
            found.1 += parts.iter().len() - each.len();
        }
        let mut state = 5u32;
        let mut random = move |n: usize| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) as usize % n
        };
        let mut app = App::new();
        app.init_resource::<Found>().insert_resource(Faded(vec![false; 50])).add_systems(Update, compare);
        let mut parts = Vec::new();
        for frame in 0..200 {
            let world = app.world_mut();
            for _ in 0..if frame == 0 { 400 } else { random(3) } {
                let part = (OrnamentLevel { instance: random(50) as u32, level: 0 }, Visibility::Hidden);
                let mut entity = world.spawn(part);
                if random(2) == 0 {
                    entity.insert(RenderLayers::layer(0));
                }
                parts.push(entity.id());
            }
            for _ in 0..random(12) {
                let at = random(parts.len());
                let mut entity = world.entity_mut(parts[at]);
                match random(7) {
                    0 => *entity.get_mut::<Visibility>().unwrap() = Visibility::Inherited,
                    1 => drop(entity.insert(fade_range(true, 3))),
                    2 => drop(entity.remove::<VisibilityRange>()),
                    3 => drop(entity.insert(RenderLayers::layer(1))),
                    4 => drop(entity.remove::<RenderLayers>()),
                    5 => drop(entity.insert(Name::new("moved to another table"))),
                    _ => {
                        entity.despawn();
                        parts.swap_remove(at);
                    }
                }
            }
            let mut faded = vec![false; 50];
            if frame % 3 == 0 {
                faded[random(50)] = true;
            }
            world.insert_resource(Faded(faded));
            app.update();
        }
        let found = app.world().resource::<Found>();
        assert!(found.0 > 1000 && found.1 > 10_000, "{} {}", found.0, found.1);
    }

    /// 300 parts in several tables: the candidates are the marked parts and
    /// those of a fading instance, in query order, and none without either.
    #[test]
    fn only_fading_and_marked_parts_are_looked_at() {
        let mut world = World::new();
        let mut state = ShadowProxies::default();
        for i in 0..300u32 {
            let mut part = world.spawn((OrnamentLevel { instance: i % 40, level: 0 }, RenderLayers::layer(0)));
            match i % 4 {
                0 => _ = part.insert(Name::new("another table")),
                1 => _ = part.remove::<RenderLayers>(),
                _ => {}
            }
            let part = part.id();
            if i % 23 == 0 {
                state.mark(part, true);
                state.proxies.insert(part, (part, false));
            }
        }
        let mut query = bevy::ecs::system::SystemState::<Levelled>::new(&mut world);
        let parts = query.get(&world).unwrap();
        let fading: Vec<bool> = (0..40).map(|i| i % 9 == 0).collect();
        let expected: Vec<Entity> = parts
            .iter()
            .filter(|(part, level)| fading[level.instance as usize] || state.marked(*part))
            .map(|(part, _)| part)
            .collect();
        assert!((30..100).contains(&expected.len()), "{}", expected.len());
        assert_eq!(state.candidates(&parts, &fading), expected);
        state.proxies.clear();
        assert!(state.candidates(&parts, &[false; 40]).is_empty());
    }

    #[test]
    fn a_shadow_crossing_d_casts_through_a_dithered_proxy() {
        // The renderer half (MaterialPlugin, shader) is left out; the system
        // runs as `install` orders it when a RenderApp exists.
        let mut app = App::new();
        install(&mut app);
        app.init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<ShadowMaterial>>()
            .init_resource::<ShadowProxies>()
            .insert_resource(Time::<()>::default())
            .add_systems(PostUpdate, shadow_proxies.run_if(resource_exists::<Lods>).after(select));
        let material = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
        let camera = app.world_mut().spawn((
            crate::ViewerCamera,
            GlobalTransform::from_translation(Vec3::new(-705., 0.5, 0.5)),
            Projection::Perspective(PerspectiveProjection {
                fov: REFERENCE_HALF_FOV * 2., ..default()
            }),
        )).id();
        // The shadow level of a three-level building is level 1.
        let part = app.world_mut().spawn((
            OrnamentLevel { instance: 0, level: 1 },
            Mesh3d(Handle::default()),
            MeshMaterial3d(material),
            GlobalTransform::IDENTITY,
            RenderLayers::layer(0),
        )).id();
        app.insert_resource(Lods::new(Levels {
            types: vec![building()],
            instances: vec![Instance { kind: 0, min: Vec3::ZERO, max: Vec3::ONE, authored_id: None }],
            ..Default::default()
        }));
        let frame = |app: &mut App| {
            app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_millis(100));
            app.world_mut().run_schedule(PostUpdate);
        };
        let proxies = |app: &mut App| {
            app.world_mut().query::<(&MeshTag, &MeshMaterial3d<ShadowMaterial>)>().iter(app.world()).map(|(t, _)| t.0).collect::<Vec<_>>()
        };
        // Outside D: nothing casts.
        frame(&mut app);
        assert!(proxies(&mut app).is_empty());

        // Crossing D (not a cut): the part stops casting and the proxy dithers in.
        *app.world_mut().get_mut::<GlobalTransform>(camera).unwrap() =
            GlobalTransform::from_translation(Vec3::new(-695., 0.5, 0.5));
        frame(&mut app);
        let tags = proxies(&mut app);
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0] & 32, 32, "appearing");
        assert!(tags[0] & 31 > 0 && tags[0] & 31 < 16);
        assert!(app.world().get::<NotShadowCaster>(part).is_some());
        frame(&mut app);
        assert!(proxies(&mut app)[0] & 31 > tags[0] & 31);

        // At the end of the fade the part casts again and the proxy is gone.
        for _ in 0..4 {
            frame(&mut app);
        }
        assert!(proxies(&mut app).is_empty());
        assert!(app.world().get::<NotShadowCaster>(part).is_none());
    }

    #[test]
    fn the_shadow_level_casts_in_full_while_it_fades_as_a_colour_level() {
        let mut app = App::new();
        install(&mut app);
        app.init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<ShadowMaterial>>()
            .init_resource::<ShadowProxies>()
            .insert_resource(Time::<()>::default())
            .add_systems(PostUpdate, shadow_proxies.run_if(resource_exists::<Lods>).after(select));
        let material = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
        // Level 1 (the shadow level) is the colour level at 200 m.
        let camera = app.world_mut().spawn((
            crate::ViewerCamera,
            GlobalTransform::from_translation(Vec3::new(-200., 0.5, 0.5)),
            Projection::Perspective(PerspectiveProjection {
                fov: REFERENCE_HALF_FOV * 2., ..default()
            }),
        )).id();
        let placed = GlobalTransform::from_translation(Vec3::new(3., 4., 5.));
        let part = app.world_mut().spawn((
            OrnamentLevel { instance: 0, level: 1 },
            Mesh3d(Handle::default()),
            MeshMaterial3d(material),
            placed,
            Visibility::Inherited,
            RenderLayers::layer(0),
        )).id();
        app.insert_resource(Lods::new(Levels {
            types: vec![building()],
            instances: vec![Instance { kind: 0, min: Vec3::ZERO, max: Vec3::ONE, authored_id: None }],
            ..Default::default()
        }));
        let frame = |app: &mut App, ms: u64| {
            app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_millis(ms));
            app.world_mut().run_schedule(PostUpdate);
        };
        let proxies = |app: &mut App| app.world_mut().query::<&MeshMaterial3d<ShadowMaterial>>().iter(app.world()).count();
        frame(&mut app, 100);
        frame(&mut app, 100);
        assert_eq!(proxies(&mut app), 0);
        assert!(app.world().get::<NotShadowCaster>(part).is_none());

        // Approach in steps under CUT_METRES until level 1 starts to fade out
        // as a colour level, then hold the camera and run 26 ms frames, which
        // land on the fade's last step (t 0.975, step 16 uncapped). The part
        // keeps casting itself, and its range never excludes every distance
        // (that would drop it from the light's cascades).
        let mut x = 20;
        while app.world().get::<VisibilityRange>(part).is_none() && x > 5 {
            *app.world_mut().get_mut::<GlobalTransform>(camera).unwrap() =
                GlobalTransform::from_translation(Vec3::new(-10. * x as f32, 0.5, 0.5));
            frame(&mut app, 26);
            x -= 1;
        }
        let mut fading = 0;
        while let Some(range) = app.world().get::<VisibilityRange>(part) {
            fading += 1;
            assert!(range.end_margin.end > 1000., "in range at fade frame {fading}: end {:?}", range.end_margin);
            assert_eq!(proxies(&mut app), 0);
            assert!(app.world().get::<NotShadowCaster>(part).is_none());
            assert!(fading < 40);
            frame(&mut app, 26);
        }
        assert!(fading >= 15, "the colour fade ran ({fading} frames)");
        assert_eq!(proxies(&mut app), 0);
        assert!(app.world().get::<NotShadowCaster>(part).is_none());
    }
}
