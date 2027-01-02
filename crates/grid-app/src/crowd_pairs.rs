//! Two-sample edges for the spectators, resolved right after the opaque pass.
//!
//! The scene itself is drawn a second time only where somebody reads it:
//! 1. the centre layer, which only the lamp replay reads, is a copy of the main
//!    image and its depth;
//! 2. the spectators alone mark the pixels they touch (`owner`, `lanes`);
//! 3. a fullscreen draw puts the near depth on every other pixel of the
//!    two-sample layer, except in the areas the lamp replay asked for, and
//!    the prepass batches put the scene's depth on the rest;
//! 4. the opaque and cutout batches fill the two-sample layer, so the depth
//!    test rejects every hidden or unread fragment before it is shaded;
//! 5. the resolve writes the mean of the two lanes into the main image.
use bevy::{
    asset::uuid_handle,
    camera::{
        primitives::{Aabb, Frustum},
        visibility::{NoFrustumCulling, RenderLayers, VisibilitySystems},
    },
    math::{Affine3A, URect, Vec3A},
    core_pipeline::{
        core_3d::{AlphaMask3d, MainTransparentPassInput, Opaque3d, main_opaque_pass_3d, main_transparent_pass_3d},
        prepass::{AlphaMask3dPrepass, DeferredPrepass, Opaque3dPrepass},
        schedule::{Core3d, Core3dSystems},
    },
    pbr::{DrawMaterial, MainPassZeroAlphaMaterial, main_transmissive_pass_3d},
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        camera::{ExtractedCamera, TemporalJitter},
        diagnostic::RecordDiagnostics,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        render_phase::{BinnedPhaseItem, BinnedRenderPhase, DrawFunctions, TrackedRenderPass, ViewBinnedRenderPhases},
        render_resource::*,
        renderer::{RenderAdapter, RenderContext, RenderDevice, ViewQuery},
        view::{ExtractedView, ViewDepthTexture, ViewTarget},
    },
    shader::ShaderDefVal,
};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

const SHADER: Handle<Shader> = uuid_handle!("d7af8795-9713-408c-a75f-68c64048bc3d");
const COLOUR: TextureFormat = TextureFormat::Rgba16Float;
const DEPTH: TextureFormat = TextureFormat::Depth32Float;
const OWNER: TextureFormat = TextureFormat::R8Unorm;
const DRAW_SAMPLE: TextureUsages =
    TextureUsages::RENDER_ATTACHMENT.union(TextureUsages::TEXTURE_BINDING);

/// Set by the `no_crowd_pairs` perf switch (`perf_test.rs`, in the mobile
/// base): [`draw`] does nothing, so the crowd cards keep the single-sample
/// edges of the main pass.
pub(crate) static SKIP: AtomicBool = AtomicBool::new(false);

#[derive(Resource)]
struct Pipeline {
    resolve: CachedRenderPipelineId,
    close: CachedRenderPipelineId,
    open: CachedRenderPipelineId,
    copy_depth: CachedRenderPipelineId,
    resolve_layout: BindGroupLayoutDescriptor,
    close_layout: BindGroupLayoutDescriptor,
    copy_layout: BindGroupLayoutDescriptor,
    state: Mutex<State>,
    reported: AtomicBool,
}

/// The replay pipelines of one stock pipeline.
#[derive(Clone, Copy)]
struct Variant {
    pair: CachedRenderPipelineId,
    /// A spectator's coverage at one and at two samples.
    owner: Option<[CachedRenderPipelineId; 2]>,
    /// Its colour does not depend on the attachment's private alpha.
    shareable: bool,
}

#[derive(Default)]
struct State {
    variants: HashMap<CachedRenderPipelineId, Variant>,
    /// The two-sample depth pipeline of each prepass pipeline (`None`: left out).
    depth_variants: HashMap<CachedRenderPipelineId, Option<CachedRenderPipelineId>>,
    targets: Option<Targets>,
    centre: Option<CentreKey>,
    /// Row 412: the translated two-sample layer, handed on like the centre.
    pair: Option<CentreKey>,
    /// The rectangles in which the two-sample layer holds every pixel this frame.
    opened: Vec<URect>,
}

// The two-sample layer's private alpha is an ownership flag, so consumers may
// use RGB and depth only, after the resolve.
#[derive(PartialEq, Eq)]
struct CentreKey {
    frame: u32,
    view: Entity,
    colour: TextureId,
    depth: TextureId,
}

impl CentreKey {
    fn new(world: &World, view: Entity, target: &ViewTarget, depth: &ViewDepthTexture) -> Option<Self> {
        Some(Self {
            frame: world.get_resource::<bevy::diagnostic::FrameCount>()?.0,
            view,
            colour: target.main_texture().id(),
            depth: depth.texture.id(),
        })
    }
}

/// Hand the centre, the main image and depth as the opaque pass left them, to
/// the later replay exactly once. It covers the whole target.
pub(crate) fn take_centre(input: &MainTransparentPassInput, _need: Option<URect>) -> Option<(TextureView, TextureView)> {
    let mut state = input.world.get_resource::<Pipeline>()?.state.lock().ok()?;
    let key = state.centre.take()?;
    take_layer(input, &state, key, 0)
}

/// Row 412: hand the consumed two-sample layer (one texel larger, drawn with
/// the half-pixel viewport offset) to the lamp replay exactly once. Its
/// spectator cards carry their own two-lane coverage, the same lanes the
/// resolve gave the main image; consumers may use RGB and depth only.
/// `need` are the rectangles the consumer reads (none: the whole target); the
/// layer is handed on only when the crowd replay drew all of them.
pub(crate) fn take_pair(
    input: &MainTransparentPassInput,
    need: impl IntoIterator<Item = URect>,
) -> Option<(TextureView, TextureView)> {
    let mut need: Vec<_> = need.into_iter().collect();
    if need.is_empty() {
        need.push(whole(input.target.main_texture().size()));
    }
    let mut state = input.world.get_resource::<Pipeline>()?.state.lock().ok()?;
    let held = holds(&state.opened, &need);
    consumer_need(need, held);
    let key = state.pair.take()?;
    if !held {
        return None;
    }
    take_layer(input, &state, key, 1)
}

fn take_layer(
    input: &MainTransparentPassInput,
    state: &State,
    key: CentreKey,
    index: usize,
) -> Option<(TextureView, TextureView)> {
    if key != CentreKey::new(input.world, input.view_entity, input.target, input.depth)? {
        return None;
    }
    let targets = state.targets.as_ref()?;
    let layer = &targets.layers[index];
    (targets.extent == input.target.main_texture().size())
        .then(|| (layer.colour.clone(), layer.depth.clone()))
}

fn whole(extent: Extent3d) -> URect {
    URect::new(0, 0, extent.width, extent.height)
}

/// Whether a layer drawn in the rectangles `drawn` holds every one of `need`.
fn holds(drawn: &[URect], need: &[URect]) -> bool {
    need.iter().all(|need| need.is_empty() || drawn.iter().any(|drawn| drawn.union(*need) == *drawn))
}

/// Where the spectators are on screen, from the main world (`crowd_area`).
/// The resolve and the spectators' marks are scissored to this rectangle; a
/// card outside it would just keep the main pass's single-sample edge.
#[derive(Clone, Copy, Component, ExtractComponent, Default, PartialEq, Debug)]
pub(crate) enum CrowdArea {
    /// A spectator crosses the near plane, or the scissor is off.
    #[default]
    Full,
    /// No spectator in the view.
    Empty,
    /// NDC rectangle (lower left, upper right) of every visible spectator.
    Ndc(Vec2, Vec2),
}

/// Bounds of a skinned near body (`NoFrustumCulling`) around its origin, m:
/// more than any pose reaches.
const BODY_RADIUS: f32 = 4.0;
/// Pixels added around the rectangle: the pair's half-pixel offset, the card
/// edges' two-lane coverage and rounding.
const MARGIN_PX: u32 = 8;

/// `GRID_CROWD_SCISSOR=0`: replay the whole target (A/B timing).
fn scissor_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::dev::var("GRID_CROWD_SCISSOR").ok().as_deref() != Some("0"))
}

/// `GRID_CROWD_SCISSOR=spectators`: the layers cover the spectators only,
/// so the lamp replays its own wherever it needs more (A/B timing).
fn widen_for_consumer() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::dev::var("GRID_CROWD_SCISSOR").ok().as_deref() != Some("spectators"))
}

/// Which prepass batches (opaque, cutout) fill the two-sample depth first, and
/// the names of the GPU spans: `GRID_CROWD_DEPTH=0` none, `=opaque` the opaque
/// ones, `=ab` all of them every other frame, timed apart.
fn depth_first(world: &World) -> ([bool; 2], [&'static str; 2]) {
    static MODE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    let spans = ["crowd_depth", "crowd_pair"];
    match MODE.get_or_init(|| crate::dev::var("GRID_CROWD_DEPTH").ok()).as_deref() {
        Some("0") => ([false; 2], spans),
        Some("opaque") => ([true, false], spans),
        Some("ab") if world.get_resource::<bevy::diagnostic::FrameCount>().is_some_and(|f| f.0 % 2 == 0) => {
            ([false; 2], ["crowd_depth_off", "crowd_pair_off"])
        }
        Some("ab") => ([true; 2], ["crowd_depth_on", "crowd_pair_on"]),
        _ => ([true; 2], spans),
    }
}

/// Pixels added around the consumer's last rectangles: how far they may move in a frame.
const CONSUMER_MARGIN_PX: u32 = 32;

/// The rectangles the lamp replay last asked of the two-sample layer (none:
/// no request yet) and how often it held them.
#[derive(Default)]
struct Consumer {
    last: Vec<URect>,
    held: u32,
    refused: u32,
}

static CONSUMER: Mutex<Consumer> = Mutex::new(Consumer { last: Vec::new(), held: 0, refused: 0 });

fn consumer_need(need: Vec<URect>, held: bool) {
    let Ok(mut consumer) = CONSUMER.lock() else { return };
    consumer.last = need;
    if held {
        consumer.held += 1;
    } else {
        consumer.refused += 1;
    }
}

/// Where the two-sample layer is drawn in full: what the consumer needed last
/// frame plus a margin, so the lamp keeps reusing the layer. A consumer needing
/// more this frame is refused by [`holds`] and replays its own.
fn opened_rects(consumer: &[URect], extent: Extent3d) -> Vec<URect> {
    let whole = whole(extent);
    let margin = UVec2::splat(CONSUMER_MARGIN_PX);
    let grown = |need: &URect| {
        URect { min: need.min.saturating_sub(margin), max: need.max + margin }.intersect(whole)
    };
    let mut rects: Vec<_> = consumer.iter().filter(|need| !need.is_empty()).map(grown).collect();
    if rects.contains(&whole) {
        rects = vec![whole];
    }
    rects
}

/// The rectangle holding the spectators (`None`: none on screen, `Some(None)`: all over it) and
/// the opened rectangles. `None`: the whole target.
fn layer_rect(spectators: Option<Option<URect>>, opened: &[URect], extent: Extent3d) -> Option<URect> {
    let spectators = spectators.map(|rect| rect.unwrap_or(whole(extent)));
    let rect = spectators.into_iter().chain(opened.iter().copied()).reduce(|a, b| a.union(b))?;
    (rect != whole(extent)).then_some(rect)
}

type Spectators<'w, 's> = Query<
    'w,
    's,
    (
        &'static GlobalTransform,
        Option<&'static Aabb>,
        &'static ViewVisibility,
        Has<NoFrustumCulling>,
        Option<&'static RenderLayers>,
    ),
    With<MeshMaterial3d<crate::crowd_preview::CrowdMaterial>>,
>;

#[allow(clippy::type_complexity)]
fn crowd_area(
    mut commands: Commands,
    mut cameras: Query<
        (Entity, &Camera, &GlobalTransform, &Frustum, Option<&RenderLayers>, Option<&mut CrowdArea>),
        // The replay runs only for such views (`draw`).
        (With<Camera3d>, With<MainPassZeroAlphaMaterial>),
    >,
    spectators: Spectators,
) {
    for (entity, camera, transform, frustum, layers, area) in &mut cameras {
        let new = if scissor_on() {
            let clip_from_world = camera.clip_from_view() * transform.to_matrix().inverse();
            spectator_area(frustum, &clip_from_world, layers.unwrap_or(&RenderLayers::default()), &spectators)
        } else {
            CrowdArea::Full
        };
        match area {
            Some(mut area) => {
                if *area != new {
                    *area = new;
                }
            }
            None => {
                commands.entity(entity).insert(new);
            }
        }
    }
}

fn spectator_area(
    frustum: &Frustum,
    clip_from_world: &Mat4,
    layers: &RenderLayers,
    spectators: &Spectators,
) -> CrowdArea {
    let mut rect: Option<(Vec2, Vec2)> = None;
    for (transform, aabb, visible, unculled, own_layers) in spectators {
        if !visible.get() || !layers.intersects(own_layers.unwrap_or(&RenderLayers::default())) {
            continue;
        }
        let (aabb, affine) = match (unculled, aabb) {
            (false, Some(aabb)) => (*aabb, transform.affine()),
            // Skinned bodies: their mesh bounds do not follow the pose.
            (true, _) => (
                Aabb { center: transform.translation_vec3a(), half_extents: Vec3A::splat(BODY_RADIUS) },
                Affine3A::IDENTITY,
            ),
            (false, None) => return CrowdArea::Full,
        };
        if !frustum.intersects_obb(&aabb, &affine, true, false) {
            continue;
        }
        for i in 0..8 {
            let sign = Vec3A::new(
                if i & 1 == 0 { -1.0 } else { 1.0 },
                if i & 2 == 0 { -1.0 } else { 1.0 },
                if i & 4 == 0 { -1.0 } else { 1.0 },
            );
            let world = affine.transform_point3a(aabb.center + sign * aabb.half_extents);
            let clip = *clip_from_world * Vec3::from(world).extend(1.0);
            if clip.w <= 1.0e-3 {
                return CrowdArea::Full;
            }
            let ndc = clip.truncate().truncate() / clip.w;
            rect = Some(rect.map_or((ndc, ndc), |(lo, hi)| (lo.min(ndc), hi.max(ndc))));
        }
    }
    rect.map_or(CrowdArea::Empty, |(lo, hi)| CrowdArea::Ndc(lo, hi))
}

/// The pixels of `area` in a target of `extent`, with the margin
/// (`Some(None)`: the whole target; `None`: nothing).
fn pixel_rect(area: CrowdArea, extent: Extent3d) -> Option<Option<URect>> {
    let (lo, hi) = match area {
        CrowdArea::Full => return Some(None),
        CrowdArea::Empty => return None,
        CrowdArea::Ndc(lo, hi) => (lo, hi),
    };
    let size = Vec2::new(extent.width as f32, extent.height as f32);
    // NDC y points up, pixel rows down.
    let min = ((Vec2::new(lo.x, -hi.y) * 0.5 + 0.5) * size).floor();
    let max = ((Vec2::new(hi.x, -lo.y) * 0.5 + 0.5) * size).ceil();
    let margin = Vec2::splat(MARGIN_PX as f32);
    let min = (min - margin).clamp(Vec2::ZERO, size).as_uvec2();
    let max = (max + margin).clamp(Vec2::ZERO, size).as_uvec2();
    if min.x >= max.x || min.y >= max.y {
        return None;
    }
    let rect = URect::from_corners(min, max);
    Some((rect.size() != UVec2::new(extent.width, extent.height)).then_some(rect))
}

/// Per-window means of the scissored share of the target, printed as
/// `crowd_scissor` every 600 frames.
#[derive(Default)]
struct ScissorStats {
    frames: u32,
    full: u32,
    empty: u32,
    share: f64,
    layer_share: f64,
}

static SCISSOR_STATS: Mutex<Option<ScissorStats>> = Mutex::new(None);

fn scissor_stat(rect: Option<Option<URect>>, layers: Option<Option<URect>>, extent: Extent3d) {
    let Ok(mut guard) = SCISSOR_STATS.lock() else { return };
    let stats = guard.get_or_insert_with(Default::default);
    stats.frames += 1;
    let share = |rect: Option<URect>| {
        rect.map_or(1.0, |r| f64::from(r.width() * r.height()) / f64::from(extent.width * extent.height))
    };
    match rect {
        None => stats.empty += 1,
        Some(rect) => {
            stats.full += u32::from(rect.is_none());
            stats.share += share(rect);
            stats.layer_share += share(layers.flatten());
        }
    }
    if stats.frames >= 600 {
        let (held, refused) = CONSUMER
            .lock()
            .map(|mut c| (std::mem::take(&mut c.held), std::mem::take(&mut c.refused)))
            .unwrap_or_default();
        let frames = f64::from(stats.frames);
        println!(
            "crowd_scissor frames={} full={} empty={} mean_share={:.3} layer_share={:.3} consumer_held={held} consumer_refused={refused}",
            stats.frames, stats.full, stats.empty, stats.share / frames, stats.layer_share / frames
        );
        *stats = ScissorStats::default();
    }
}

// Neither the changed attachment alpha nor the owner shader's changed
// output alpha may feed a subsequent RGB blend.
pub(crate) fn independent_rgb(blend: Option<BlendState>, owner: bool) -> bool {
    let Some(blend) = blend else { return true };
    [blend.color.src_factor, blend.color.dst_factor].into_iter().all(|factor| match factor {
        BlendFactor::DstAlpha | BlendFactor::OneMinusDstAlpha | BlendFactor::SrcAlphaSaturated => false,
        BlendFactor::SrcAlpha | BlendFactor::OneMinusSrcAlpha => !owner,
        _ => true,
    })
}

pub(crate) fn install(app: &mut App) {
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wgsl(include_str!("crowd_pairs.wgsl"), "crowd_pairs.wgsl"),
        )
        .expect("install paired crowd resolve shader");
    // The resolve shader imports the lamp attachment codes (row 350).
    crate::car_reflection_overlay::lamp_linear_trial::encoded_lamp_owner::register_attachments(app)
        .expect("install the lamp attachment import of the paired crowd resolve");
    app.add_plugins(ExtractComponentPlugin::<CrowdArea>::default())
        .add_systems(PostUpdate, crowd_area.after(VisibilitySystems::CheckVisibility));
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(RenderStartup, prepare).add_systems(
            Core3d,
            draw.in_set(Core3dSystems::MainPass)
                .after(main_opaque_pass_3d)
                .before(main_transmissive_pass_3d)
                .before(main_transparent_pass_3d),
        );
    }
}

fn binding(binding: u32, depth: bool, multisampled: bool) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::FRAGMENT,
        ty: BindingType::Texture {
            sample_type: if depth {
                TextureSampleType::Depth
            } else {
                TextureSampleType::Float { filterable: false }
            },
            view_dimension: TextureViewDimension::D2,
            multisampled,
        },
        count: None,
    }
}

fn prepare(
    mut commands: Commands,
    cache: Res<PipelineCache>,
    adapter: Res<RenderAdapter>,
    device: Res<RenderDevice>,
) {
    if !device
        .features()
        .contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
        || ![COLOUR, DEPTH, OWNER].into_iter().all(|format| {
            let caps = adapter.get_texture_format_features(format);
            caps.allowed_usages.contains(DRAW_SAMPLE)
                && caps
                    .flags
                    .contains(TextureFormatFeatureFlags::MULTISAMPLE_X2)
        })
    {
        return;
    }
    let resolve_layout = BindGroupLayoutDescriptor::new(
        "crowd 2x resolve",
        &[
            binding(0, false, false),
            binding(1, true, false),
            binding(2, false, true),
            binding(3, true, true),
        ],
    );
    let close_layout = BindGroupLayoutDescriptor::new(
        "crowd 2x close",
        &[binding(0, false, false), binding(1, false, true)],
    );
    let copy_layout = BindGroupLayoutDescriptor::new("crowd depth copy", &[binding(0, true, false)]);
    let vertex = |entry: &'static str| VertexState {
        shader: SHADER,
        entry_point: Some(entry.into()),
        ..default()
    };
    let fragment = |entry: &'static str, define: &'static str, targets| {
        Some(FragmentState {
            shader: SHADER,
            shader_defs: vec![define.into()],
            entry_point: Some(entry.into()),
            targets,
        })
    };
    let depth_only = |samples: u32| {
        (
            Some(DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                // One direction only: a farther value over a nearer one would
                // cost the GPU its coarse depth rejection.
                depth_compare: Some(CompareFunction::GreaterEqual),
                stencil: default(),
                bias: default(),
            }),
            MultisampleState { count: samples, ..default() },
        )
    };
    let (two_sample_depth, two_samples) = depth_only(2);
    let (one_sample_depth, one_sample) = depth_only(1);
    commands.insert_resource(Pipeline {
        resolve: cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("resolve_pair".into()),
            layout: vec![resolve_layout.clone()],
            vertex: vertex("fullscreen"),
            fragment: fragment(
                "resolve_pair",
                "GRID_CROWD_PAIR_RESOLVE",
                vec![Some(ColorTargetState {
                    format: COLOUR,
                    blend: None,
                    write_mask: ColorWrites::ALL - ColorWrites::ALPHA,
                })],
            ),
            ..default()
        }),
        close: cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("crowd_pair_close".into()),
            layout: vec![close_layout.clone()],
            vertex: vertex("fullscreen_near"),
            fragment: fragment("close_unread", "GRID_CROWD_PAIR_CLOSE", Vec::new()),
            depth_stencil: two_sample_depth,
            multisample: two_samples,
            ..default()
        }),
        open: cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("crowd_pair_open".into()),
            vertex: vertex("fullscreen"),
            fragment: fragment("keep_open", "GRID_CROWD_PAIR_OPEN", vec![Some(ColorTargetState { format: OWNER, blend: None, write_mask: ColorWrites::ALL })]),
            multisample: two_samples,
            ..default()
        }),
        copy_depth: cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("crowd_copy_depth".into()),
            layout: vec![copy_layout.clone()],
            vertex: vertex("fullscreen"),
            fragment: fragment("copy_depth", "GRID_CROWD_COPY_DEPTH", Vec::new()),
            depth_stencil: one_sample_depth,
            multisample: one_sample,
            ..default()
        }),
        resolve_layout,
        close_layout,
        copy_layout,
        state: Mutex::default(),
        reported: AtomicBool::new(false),
    });
}

struct Layer {
    colour: TextureView,
    depth: TextureView,
}

struct Targets {
    extent: Extent3d,
    /// The centre (1x) and the pair (2x, one texel larger).
    layers: [Layer; 2],
    centre_colour: Texture,
    centre_depth: Texture,
    /// 1 where the main image shows a spectator.
    owner: TextureView,
    /// 1 on the lanes a spectator covers, whatever stands in front, and in
    /// the opened rectangles.
    lanes: TextureView,
}

impl Targets {
    fn new(device: &RenderDevice, extent: Extent3d) -> Self {
        // Vulkan's (.25,.25)/(.75,.75) with a .5 viewport offset
        // are the native −.25/+ .25 sites around the integer raster centre.
        let texture = |label, format, pair: bool, usage| {
            let offset = u32::from(pair);
            device.create_texture(&TextureDescriptor {
                label: Some(label),
                size: Extent3d {
                    width: extent.width + offset,
                    height: extent.height + offset,
                    ..extent
                },
                mip_level_count: 1,
                sample_count: 1 + offset,
                dimension: TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let copied = DRAW_SAMPLE | TextureUsages::COPY_DST;
        let centre_colour = texture("crowd centre colour", COLOUR, false, copied);
        let centre_depth = texture("crowd centre depth", DEPTH, false, copied);
        let view = |label, format, pair| texture(label, format, pair, DRAW_SAMPLE).create_view(&default());
        Self {
            extent,
            layers: [
                Layer {
                    colour: centre_colour.create_view(&default()),
                    depth: centre_depth.create_view(&default()),
                },
                Layer {
                    colour: view("crowd opaque colour and owner", COLOUR, true),
                    depth: view("crowd opaque depth", DEPTH, true),
                },
            ],
            centre_colour,
            centre_depth,
            owner: view("crowd owner", OWNER, false),
            lanes: view("crowd lanes", OWNER, true),
        }
    }
}

fn crowd_role(desc: &RenderPipelineDescriptor) -> Option<(bool, bool)> {
    let fragment = desc.fragment.as_ref()?;
    let has = |name| {
        fragment
            .shader_defs
            .iter()
            .any(|d| crate::foundation_backing::def_name(d) == name)
    };
    let card = fragment.shader == crate::crowd_preview::SHADER && has("GRID_CROWD_DISTANCE_FADE");
    let standing =
        fragment.shader == crate::crowd_preview::SHADER && has("GRID_CROWD_STANDING_COVERAGE");
    Some((card, standing))
}

/// The main pass's opaque draw at two samples, with the owner flag in alpha.
fn pair_variant(desc: &RenderPipelineDescriptor) -> Option<RenderPipelineDescriptor> {
    if desc.multisample.count != 1
        || desc.multisample.alpha_to_coverage_enabled
        || desc
            .depth_stencil
            .as_ref()
            .is_none_or(|depth| depth.format != DEPTH)
    {
        return None;
    }
    let (card, standing) = crowd_role(desc)?;
    let mut desc = desc.clone();
    let fragment = desc.fragment.as_mut()?;
    let [Some(target)] = fragment.targets.as_mut_slice() else {
        return None;
    };
    if target.format != COLOUR
        || !target
            .write_mask
            .contains(ColorWrites::ALL - ColorWrites::ALPHA)
    {
        return None;
    }
    let replace_alpha = if card || standing {
        fragment.shader_defs.push("GRID_CROWD_PAIR_OWNER".into());
        BlendComponent::REPLACE
    } else {
        BlendComponent {
            src_factor: BlendFactor::Zero,
            dst_factor: BlendFactor::Zero,
            operation: BlendOperation::Add,
        }
    };
    target.write_mask |= ColorWrites::ALPHA;
    target.blend = Some(BlendState {
        color: target
            .blend
            .map_or(BlendComponent::REPLACE, |blend| blend.color),
        alpha: replace_alpha,
    });
    fragment.shader_defs.retain(|d| {
        !matches!(
            crate::foundation_backing::def_name(d),
            "GRID_PAINT_INTEGER_PHASE" | "GRID_POD_INTEGER_UV"
        )
    });
    two_lanes(fragment, card);
    desc.multisample.count = 2;
    Some(desc)
}

/// A card covers its two lanes by the original's alpha steps.
fn two_lanes(fragment: &mut FragmentState, card: bool) {
    if card {
        fragment
            .shader_defs
            .retain(|d| crate::foundation_backing::def_name(d) != "ALPHA_TO_COVERAGE");
        fragment.shader_defs.extend(
            [
                "GRID_CROWD_PAIR_CARD",
                "GRID_SOURCE_CARD_COVERAGE",
                "GRID_CARD_COVERAGE_2",
            ]
            .map(ShaderDefVal::from),
        );
    }
}

/// A spectator's coverage alone: at one sample against the finished scene
/// depth, at two samples without one, so that no lane it may own is missed.
/// The scene's depth on the two lanes, from a prepass pipeline. `None` for a
/// spectator, whose lanes come from its own coverage in the colour draw.
fn depth_variant(desc: &RenderPipelineDescriptor) -> Option<RenderPipelineDescriptor> {
    let depth = desc.depth_stencil.as_ref()?;
    let spectator = desc.fragment.as_ref().is_some_and(|fragment| {
        fragment.shader_defs.iter().any(|d| crate::foundation_backing::def_name(d).starts_with("GRID_CROWD"))
    });
    if spectator || depth.format != DEPTH || desc.multisample.count != 1 || desc.multisample.alpha_to_coverage_enabled {
        return None;
    }
    let mut desc = desc.clone();
    if let Some(fragment) = &mut desc.fragment {
        // It still discards what the prepass discards.
        fragment.targets.clear();
    }
    desc.multisample.count = 2;
    Some(desc)
}

fn pipelines_of<P: BinnedPhaseItem>(
    phase: &BinnedRenderPhase<P>,
    pipeline: impl Fn(&P::BatchSetKey) -> CachedRenderPipelineId,
) -> HashSet<CachedRenderPipelineId> {
    phase
        .multidrawable_meshes
        .keys()
        .chain(phase.batchable_meshes.keys().map(|(key, _)| key))
        .chain(phase.unbatchable_meshes.keys().map(|(key, _)| key))
        .map(pipeline)
        .collect()
}

fn owner_variant(desc: &RenderPipelineDescriptor, two_samples: bool) -> Option<RenderPipelineDescriptor> {
    let (card, _) = crowd_role(desc)?;
    let mut desc = desc.clone();
    let fragment = desc.fragment.as_mut()?;
    fragment.shader_defs.push("GRID_CROWD_OWNER_MASK".into());
    fragment.targets = vec![Some(ColorTargetState {
        format: OWNER,
        blend: None,
        write_mask: ColorWrites::ALL,
    })];
    if two_samples {
        two_lanes(fragment, card);
        desc.multisample.count = 2;
        desc.depth_stencil = None;
    } else {
        desc.depth_stencil.as_mut()?.depth_write_enabled = Some(false);
    }
    Some(desc)
}

fn draw(
    world: &World,
    view: ViewQuery<(
        &ExtractedView,
        &ExtractedCamera,
        &ViewTarget,
        &ViewDepthTexture,
        &Msaa,
    )>,
    mut ctx: RenderContext,
) {
    let view_entity = view.entity();
    // MetalFX views already have a complete centre sample. Keep the
    // ordinary spectators and avoid two more full opaque/cutout passes.
    #[cfg(target_os = "macos")]
    if crate::spatial::uses_scene_sample(world, view_entity) {
        return;
    }
    let (view, camera, target, depth, msaa) = view.into_inner();
    let extent = target.main_texture().size();
    if SKIP.load(Ordering::Relaxed)
        || *msaa != Msaa::Off
        || world
            .get::<MainPassZeroAlphaMaterial>(view_entity)
            .is_none()
        || world.get::<DeferredPrepass>(view_entity).is_some()
        || world.get::<TemporalJitter>(view_entity).is_some()
        || camera.viewport.is_some()
        || camera.physical_target_size != Some(UVec2::new(extent.width, extent.height))
        || target.main_texture().format() != COLOUR
        || depth.texture.size() != extent
        || depth.texture.format() != DEPTH
        || !depth
            .texture
            .usage()
            .intersects(TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC)
    {
        return;
    }
    let Some(pipeline) = world.get_resource::<Pipeline>() else {
        return;
    };
    let area = if scissor_on() {
        world.get::<CrowdArea>(view_entity).copied().unwrap_or_default()
    } else {
        CrowdArea::Full
    };
    let spectators_at = pixel_rect(area, extent);
    // The lamp replay's rectangles of this frame, planned here, or else the last frame's, widened.
    let ahead = if widen_for_consumer() {
        crate::car_reflection_overlay::lamp_linear_trial::encoded_lamp_owner::plan_ahead(
            world, view_entity, view, depth, extent,
        )
    } else {
        None
    };
    // With no spectator on screen there is nothing to resolve; the layers are then drawn for the
    // lamp replay alone, if it asked for this frame.
    let serve = ahead.as_ref().is_some_and(|need| !need.is_empty());
    if spectators_at.is_none() && !serve {
        scissor_stat(None, None, extent);
        return;
    }
    let opened = ahead.unwrap_or_else(|| {
        let consumer = if widen_for_consumer() {
            CONSUMER.lock().map(|c| c.last.clone()).unwrap_or_default()
        } else {
            Vec::new()
        };
        opened_rects(&consumer, extent)
    });
    let layers = layer_rect(spectators_at, &opened, extent);
    scissor_stat(spectators_at, Some(layers), extent);
    let device = ctx.render_device();
    if extent.width.max(extent.height) >= device.limits().max_texture_dimension_2d {
        return;
    }
    let cache = world.resource::<PipelineCache>();
    let [Some(resolve), Some(close), Some(open), Some(copy_depth)] =
        [pipeline.resolve, pipeline.close, pipeline.open, pipeline.copy_depth]
            .map(|id| cache.get_render_pipeline(id))
    else {
        return;
    };
    let Some(opaque) = world
        .resource::<ViewBinnedRenderPhases<Opaque3d>>()
        .get(&view.retained_view_entity)
    else {
        return;
    };
    let Some(cutout) = world
        .resource::<ViewBinnedRenderPhases<AlphaMask3d>>()
        .get(&view.retained_view_entity)
    else {
        return;
    };
    let mut ids = HashSet::new();
    // Both phases retain the prepared draw order and the physical main view's bindings.
    macro_rules! collect_bins {
        ($phase:expr, $item:ty) => {{
            let Some(draw) = world
                .resource::<DrawFunctions<$item>>()
                .read()
                .get_id::<DrawMaterial>()
            else {
                return;
            };
            if !$phase.non_mesh_items.is_empty() {
                return;
            }
            for key in $phase
                .multidrawable_meshes
                .keys()
                .chain($phase.batchable_meshes.keys().map(|(key, _)| key))
                .chain($phase.unbatchable_meshes.keys().map(|(key, _)| key))
            {
                if key.draw_function != draw {
                    return;
                }
                ids.insert(key.pipeline);
            }
        }};
    }
    collect_bins!(opaque, Opaque3d);
    collect_bins!(cutout, AlphaMask3d);
    let crowd = spectators_at.is_some()
        && ids.iter().any(|&id| {
            crowd_role(cache.get_render_pipeline_descriptor(id))
                .is_some_and(|(card, standing)| card || standing)
        });
    if !crowd && !serve {
        return;
    }
    let scissor = spectators_at.flatten();

    let Ok(mut state) = pipeline.state.lock() else {
        return;
    };
    state.centre = None;
    state.pair = None;
    state.opened.clone_from(&opened);
    let mut pair_pipelines = bevy::platform::collections::HashMap::default();
    let mut owner_pipelines = [
        bevy::platform::collections::HashMap::default(),
        bevy::platform::collections::HashMap::default(),
    ];
    let mut spectators = HashSet::new();
    let mut ready = true;
    let mut shareable = true;
    for id in ids {
        let variant = if let Some(variant) = state.variants.get(&id) {
            *variant
        } else {
            let desc = cache.get_render_pipeline_descriptor(id);
            let Some(pair) = pair_variant(desc) else {
                return;
            };
            let spectator = crowd_role(desc).is_some_and(|(card, standing)| card || standing);
            let owner = if spectator {
                let (Some(one), Some(two)) = (owner_variant(desc, false), owner_variant(desc, true)) else {
                    return;
                };
                Some([one, two].map(|desc| cache.queue_render_pipeline(desc)))
            } else {
                None
            };
            let variant = Variant {
                shareable: desc.fragment.as_ref()
                    .and_then(|f| f.targets.first()?.as_ref())
                    .is_some_and(|t| independent_rgb(t.blend, spectator)),
                pair: cache.queue_render_pipeline(pair),
                owner,
            };
            state.variants.insert(id, variant);
            variant
        };
        shareable &= variant.shareable;
        let mut replace = |map: &mut bevy::platform::collections::HashMap<_, _>, replay| {
            if let (Some(stock), Some(replay)) = (cache.get_render_pipeline(id), cache.get_render_pipeline(replay)) {
                map.insert(stock.id(), replay);
            } else {
                ready = false;
            }
        };
        replace(&mut pair_pipelines, variant.pair);
        if let Some(owner) = variant.owner {
            spectators.insert(id);
            for (map, id) in owner_pipelines.iter_mut().zip(owner) {
                replace(map, id);
            }
        }
    }
    if !ready {
        return;
    }
    if !crowd {
        // Only the clears and the opened rectangles count.
        spectators.clear();
    }
    let (depth_first, span_names) = depth_first(world);
    let opaque_depth = depth_first[0]
        .then(|| world.get_resource::<ViewBinnedRenderPhases<Opaque3dPrepass>>()?.get(&view.retained_view_entity))
        .flatten();
    let cutout_depth = depth_first[1]
        .then(|| world.get_resource::<ViewBinnedRenderPhases<AlphaMask3dPrepass>>()?.get(&view.retained_view_entity))
        .flatten();
    let mut depth_ids = HashSet::new();
    if let Some(phase) = opaque_depth {
        depth_ids.extend(pipelines_of(phase, |key| key.pipeline));
    }
    if let Some(phase) = cutout_depth {
        depth_ids.extend(pipelines_of(phase, |key| key.pipeline));
    }
    let mut depth_pipelines = bevy::platform::collections::HashMap::default();
    // Depth first is only a saving: a batch without its pipeline is left out.
    depth_ids.retain(|&id| {
        let variant = *state.depth_variants.entry(id).or_insert_with(|| {
            depth_variant(cache.get_render_pipeline_descriptor(id)).map(|desc| cache.queue_render_pipeline(desc))
        });
        let pipelines = cache.get_render_pipeline(id).zip(variant.and_then(|id| cache.get_render_pipeline(id)));
        if let Some((stock, variant)) = pipelines {
            depth_pipelines.insert(stock.id(), variant);
        }
        pipelines.is_some()
    });
    if state
        .targets
        .as_ref()
        .is_none_or(|targets| targets.extent != extent)
    {
        state.targets = Some(Targets::new(device, extent));
    }
    let targets = state.targets.as_ref().expect("paired targets allocated");
    let [centre, pair] = &targets.layers;
    // GPU spans for `GRID_GPU_PASSES=1` (`gpu_passes`); no recorder otherwise.
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let scissored = |pass: &mut TrackedRenderPass, rect: Option<URect>| match rect {
        Some(rect) => pass.set_scissor_rect(rect.min.x, rect.min.y, rect.width(), rect.height()),
        None => pass.set_scissor_rect(0, 0, extent.width, extent.height),
    };

    // 1. The centre, for the lamp replay: the image before the resolve.
    let handed_on = !opened.is_empty();
    let sampled_depth = depth.texture.usage().contains(TextureUsages::TEXTURE_BINDING);
    let timed = diagnostics.time_span(ctx.command_encoder(), "crowd_copy");
    if handed_on {
        ctx.command_encoder().copy_texture_to_texture(
            target.main_texture().as_image_copy(),
            targets.centre_colour.as_image_copy(),
            extent,
        );
    }
    if depth.texture.usage().contains(TextureUsages::COPY_SRC) {
        if handed_on || !sampled_depth {
            ctx.command_encoder().copy_texture_to_texture(
                depth.texture.as_image_copy(),
                targets.centre_depth.as_image_copy(),
                extent,
            );
        }
    } else if handed_on {
        let group = ctx.render_device().create_bind_group(
            "crowd depth copy",
            &cache.get_bind_group_layout(&pipeline.copy_layout),
            &BindGroupEntries::sequential((depth.view(),)),
        );
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("crowd depth copy"),
            depth_stencil_attachment: Some(depth_attachment(&centre.depth, LoadOp::Clear(0.0))),
            ..default()
        });
        pass.set_render_pipeline(copy_depth);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
    timed.end(ctx.command_encoder());
    let scene_depth = if sampled_depth { depth.view() } else { &centre.depth };

    // 2. The spectators alone, against the finished scene and on both lanes.
    let timed = diagnostics.time_span(ctx.command_encoder(), "crowd_owner");
    for (i, pipelines) in owner_pipelines.into_iter().enumerate() {
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some(["crowd owner", "crowd lanes"][i]),
            color_attachments: &[Some(colour_attachment([&targets.owner, &targets.lanes][i], true))],
            depth_stencil_attachment: (i == 0).then_some(RenderPassDepthStencilAttachment {
                view: depth.view(),
                depth_ops: None,
                stencil_ops: None,
            }),
            ..default()
        });
        pass.set_pipeline_variants(pipelines);
        if i == 1 {
            pass.set_viewport(0.5, 0.5, extent.width as f32, extent.height as f32, 0.0, 1.0);
        }
        scissored(&mut pass, scissor);
        if let Err(error) = opaque
            .render_where(&mut pass, world, view_entity, &|key| spectators.contains(&key.pipeline))
            .and_then(|()| cutout.render_where(&mut pass, world, view_entity, &|key| spectators.contains(&key.pipeline)))
        {
            warn!("crowd owner replay declined: {error:?}");
            return;
        }
        if i == 1 {
            // The areas the lamp replay reads stay open as well.
            pass.set_viewport(0.0, 0.0, extent.width as f32, extent.height as f32, 0.0, 1.0);
            pass.set_render_pipeline(open);
            for rect in &opened {
                scissored(&mut pass, Some(*rect));
                pass.draw(0..3, 0..1);
            }
        }
    }
    timed.end(ctx.command_encoder());

    // 3. The near depth on every pixel nobody reads, the scene's on the rest.
    let timed = diagnostics.time_span(ctx.command_encoder(), span_names[0]);
    let close_group = ctx.render_device().create_bind_group(
        "crowd 2x close",
        &cache.get_bind_group_layout(&pipeline.close_layout),
        &BindGroupEntries::sequential((&targets.owner, &targets.lanes)),
    );
    {
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("crowd paired depth"),
            depth_stencil_attachment: Some(depth_attachment(&pair.depth, LoadOp::Clear(0.0))),
            ..default()
        });
        scissored(&mut pass, layers);
        if opened != [whole(extent)] {
            pass.set_render_pipeline(close);
            pass.set_bind_group(0, &close_group, &[]);
            pass.draw(0..3, 0..1);
        }
        pass.set_pipeline_variants(depth_pipelines);
        pass.set_viewport(0.5, 0.5, extent.width as f32, extent.height as f32, 0.0, 1.0);
        let opaque = opaque_depth.map_or(Ok(()), |phase| {
            phase.render_where(&mut pass, world, view_entity, &|key| depth_ids.contains(&key.pipeline))
        });
        let cutout = cutout_depth.map_or(Ok(()), |phase| {
            phase.render_where(&mut pass, world, view_entity, &|key| depth_ids.contains(&key.pipeline))
        });
        if let Err(error) = opaque.and(cutout) {
            warn!("crowd depth replay declined: {error:?}");
            return;
        }
    }
    timed.end(ctx.command_encoder());

    // 4. The scene.
    let timed = diagnostics.time_span(ctx.command_encoder(), span_names[1]);
    {
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("crowd paired ownership and colour"),
            color_attachments: &[Some(colour_attachment(&pair.colour, true))],
            depth_stencil_attachment: Some(depth_attachment(&pair.depth, LoadOp::Load)),
            ..default()
        });
        pass.set_pipeline_variants(pair_pipelines);
        pass.set_viewport(0.5, 0.5, extent.width as f32, extent.height as f32, 0.0, 1.0);
        // The pair's texel p holds the lanes of pixel p.
        scissored(&mut pass, layers);
        if let Err(error) = opaque
            .render(&mut pass, world, view_entity)
            .and_then(|()| cutout.render(&mut pass, world, view_entity))
        {
            warn!("crowd opaque replay declined: {error:?}");
            return;
        }
    }
    timed.end(ctx.command_encoder());

    // 5. The mean of the two lanes.
    if crowd {
        let resolve_group = ctx.render_device().create_bind_group(
            "crowd 2x resolve",
            &cache.get_bind_group_layout(&pipeline.resolve_layout),
            &BindGroupEntries::sequential((
                &targets.owner,
                scene_depth,
                &pair.colour,
                &pair.depth,
            )),
        );
        let timed = diagnostics.time_span(ctx.command_encoder(), "crowd_resolve");
        {
            let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
                label: Some("crowd paired resolve"),
                color_attachments: &[Some(target.get_color_attachment())],
                ..default()
            });
            pass.set_render_pipeline(resolve);
            pass.set_bind_group(0, &resolve_group, &[]);
            scissored(&mut pass, scissor);
            pass.draw(0..3, 0..1);
        }
        timed.end(ctx.command_encoder());
    }
    if handed_on {
        state.centre = CentreKey::new(world, view_entity, target, depth);
        if shareable {
            state.pair = CentreKey::new(world, view_entity, target, depth);
        }
    }
    if !pipeline.reported.swap(true, Ordering::Relaxed) {
        println!(
            "crowd_paired_coverage samples=2 independent_depth=true centre=copied"
        );
    }
}

#[test]
fn scissor_rect_covers_the_spectators_with_a_margin() {
    let extent = Extent3d { width: 1000, height: 500, depth_or_array_layers: 1 };
    assert_eq!(pixel_rect(CrowdArea::Full, extent), Some(None));
    assert_eq!(pixel_rect(CrowdArea::Empty, extent), None);
    // NDC x -0.5..0 is columns 250..500, y 0..0.5 rows 125..250, then 8 px around.
    let rect = pixel_rect(CrowdArea::Ndc(Vec2::new(-0.5, 0.0), Vec2::new(0.0, 0.5)), extent);
    assert_eq!(rect, Some(Some(URect::new(242, 117, 508, 258))));
    assert_eq!(pixel_rect(CrowdArea::Ndc(Vec2::splat(-3.0), Vec2::splat(3.0)), extent), Some(None));
    assert_eq!(pixel_rect(CrowdArea::Ndc(Vec2::splat(-3.0), Vec2::splat(-2.0)), extent), None);
}

#[test]
fn layers_cover_the_consumers_last_rect_with_a_margin() {
    let extent = Extent3d { width: 1000, height: 500, depth_or_array_layers: 1 };
    let crowd = URect::new(100, 100, 200, 200);
    let all = whole(extent);
    assert_eq!(opened_rects(&[], extent), []);
    assert_eq!(opened_rects(&[all], extent), [all]);
    let lamps = [URect::new(10, 300, 400, 490), URect::new(600, 200, 620, 210), URect::new(5, 5, 5, 5)];
    let lamps = opened_rects(&lamps, extent);
    assert_eq!(lamps, [URect::new(0, 268, 432, 500), URect::new(568, 168, 652, 242)]);
    assert_eq!(opened_rects(&[lamps[1], URect::new(20, 20, 990, 480)], extent), [all]);
    // The whole target as soon as one of the two is.
    assert_eq!(layer_rect(Some(None), &lamps, extent), None);
    assert_eq!(layer_rect(Some(Some(crowd)), &[all], extent), None);
    assert_eq!(layer_rect(Some(Some(crowd)), &[], extent), Some(crowd));
    assert_eq!(layer_rect(Some(Some(crowd)), &lamps[..1], extent), Some(URect::new(0, 100, 432, 500)));
    // Without a spectator the layers hold the lamps' rectangles alone.
    assert_eq!(layer_rect(None, &lamps[..1], extent), Some(lamps[0]));
}

#[test]
fn layers_are_handed_on_only_when_they_hold_the_consumer_rect() {
    let drawn = [URect::new(0, 0, 10, 10), URect::new(20, 0, 30, 10)];
    assert!(!holds(&[], &[URect::new(0, 0, 5, 5)]));
    assert!(holds(&drawn, &[URect::new(2, 2, 8, 8), URect::new(20, 0, 30, 10), URect::new(15, 5, 15, 5)]));
    assert!(!holds(&drawn, &[URect::new(2, 2, 8, 8), URect::new(2, 2, 12, 8)]));
    // Across the gap between two of them.
    assert!(!holds(&drawn, &[URect::new(5, 0, 25, 10)]));
}

#[test]
fn private_alpha_must_not_affect_centre_rgb() {
    assert!(independent_rgb(None, true));
    assert!(independent_rgb(Some(BlendState::REPLACE), true));
    assert!(independent_rgb(Some(BlendState::ALPHA_BLENDING), false));
    assert!(!independent_rgb(Some(BlendState::ALPHA_BLENDING), true));
    for factor in [BlendFactor::DstAlpha, BlendFactor::OneMinusDstAlpha, BlendFactor::SrcAlphaSaturated] {
        let mut blend = BlendState::REPLACE;
        blend.color.src_factor = factor;
        assert!(!independent_rgb(Some(blend), false));
        blend.color = BlendComponent { dst_factor: factor, ..BlendComponent::REPLACE };
        assert!(!independent_rgb(Some(blend), false));
    }
}

fn depth_attachment(view: &TextureView, load: LoadOp<f32>) -> RenderPassDepthStencilAttachment<'_> {
    RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(Operations { load, store: StoreOp::Store }),
        stencil_ops: None,
    }
}

fn colour_attachment(view: &TextureView, clear: bool) -> RenderPassColorAttachment<'_> {
    RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: Operations {
            load: if clear {
                LoadOp::Clear(wgpu::Color::TRANSPARENT)
            } else {
                LoadOp::Load
            },
            store: StoreOp::Store,
        },
    }
}
