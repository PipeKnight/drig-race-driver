//! Resolve spectator coverage from two actual opaque scene lanes before transparent draws.
use bevy::{
    asset::uuid_handle,
    camera::{
        primitives::{Aabb, Frustum},
        visibility::{NoFrustumCulling, RenderLayers, VisibilitySystems},
    },
    math::{Affine3A, URect, Vec3A},
    core_pipeline::{
        core_3d::{AlphaMask3d, MainTransparentPassInput, Opaque3d, main_opaque_pass_3d, main_transparent_pass_3d},
        prepass::DeferredPrepass,
        schedule::{Core3d, Core3dSystems},
    },
    pbr::{DrawMaterial, MainPassZeroAlphaMaterial, main_transmissive_pass_3d},
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        camera::{ExtractedCamera, TemporalJitter},
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        render_phase::{DrawFunctions, ViewBinnedRenderPhases},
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
const DRAW_SAMPLE: TextureUsages =
    TextureUsages::RENDER_ATTACHMENT.union(TextureUsages::TEXTURE_BINDING);

/// Set by the `no_crowd_pairs` perf switch (`perf_test.rs`, in the mobile
/// base): [`draw`] does nothing, so the crowd cards keep the single-sample
/// edges of the main pass.
pub(crate) static SKIP: AtomicBool = AtomicBool::new(false);

#[derive(Resource)]
struct Pipeline {
    resolve: CachedRenderPipelineId,
    merge: CachedRenderPipelineId,
    resolve_layout: BindGroupLayoutDescriptor,
    merge_layout: BindGroupLayoutDescriptor,
    state: Mutex<State>,
    reported: AtomicBool,
}

#[derive(Default)]
struct State {
    variants: HashMap<CachedRenderPipelineId, ([CachedRenderPipelineId; 2], bool)>,
    targets: Option<Targets>,
    centre: Option<CentreKey>,
    /// Row 412: the translated two-sample layer, handed on like the centre.
    pair: Option<CentreKey>,
    /// The pixels both layers hold this frame (`None`: the whole target).
    drawn: Option<URect>,
}

// Only the centre has stock coverage. Its private alpha is an ownership
// flag, so consumers may use RGB and depth only, after both resolves.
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

/// Hand the already consumed centre to the later replay exactly once.
/// The next crowd draw clears both textures before using them again.
/// `need` is the consumer's scissor (`None`: the whole target); the layer is
/// handed on only when the crowd replay drew all of it.
pub(crate) fn take_centre(input: &MainTransparentPassInput, need: Option<URect>) -> Option<(TextureView, TextureView)> {
    take_layer(input, 0, need)
}

/// Row 412: hand the consumed two-sample layer (one texel larger, drawn with
/// the half-pixel viewport offset) to the lamp replay exactly once. Its
/// spectator cards carry their own two-lane coverage, the same lanes the
/// resolve gave the main image; consumers may use RGB and depth only.
pub(crate) fn take_pair(input: &MainTransparentPassInput, need: Option<URect>) -> Option<(TextureView, TextureView)> {
    take_layer(input, 1, need)
}

fn take_layer(input: &MainTransparentPassInput, index: usize, need: Option<URect>) -> Option<(TextureView, TextureView)> {
    let key = CentreKey::new(input.world, input.view_entity, input.target, input.depth)?;
    let mut state = input.world.get_resource::<Pipeline>()?.state.lock().ok()?;
    let drawn = state.drawn;
    let slot = if index == 0 { &mut state.centre } else { &mut state.pair };
    if slot.take()? != key {
        return None;
    }
    consumer_need(need, holds(drawn, need));
    if !holds(drawn, need) {
        return None;
    }
    let targets = state.targets.as_ref()?;
    let layer = &targets.layers[index];
    (targets.extent == input.target.main_texture().size())
        .then(|| (layer.colour.clone(), layer.depth.clone()))
}

/// Whether a layer drawn over `drawn` holds every pixel of `need` (`None`: the whole target).
fn holds(drawn: Option<URect>, need: Option<URect>) -> bool {
    match (drawn, need) {
        (None, _) => true,
        (Some(_), None) => false,
        (Some(drawn), Some(need)) => need.is_empty() || drawn.union(need) == drawn,
    }
}

/// Where the spectators are on screen, from the main world (`crowd_area`).
/// The replays resolve coverage only where a lane holds a spectator, so both
/// layers and both resolve draws are scissored to this rectangle; a card
/// outside it would just keep the main pass's single-sample edge.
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

/// Pixels added around the consumer's last rectangle: how far it may move in a frame.
const CONSUMER_MARGIN_PX: u32 = 32;

/// The rectangle the lamp replay last asked of the layers (`Some(None)`:
/// the whole target; `None`: no request yet) and how often they held it.
#[derive(Default)]
struct Consumer {
    last: Option<Option<URect>>,
    held: u32,
    refused: u32,
}

static CONSUMER: Mutex<Consumer> = Mutex::new(Consumer { last: None, held: 0, refused: 0 });

fn consumer_need(need: Option<URect>, held: bool) {
    let Ok(mut consumer) = CONSUMER.lock() else { return };
    consumer.last = Some(need);
    if held {
        consumer.held += 1;
    } else {
        consumer.refused += 1;
    }
}

/// The layers' rectangle: the spectators' joined with what the consumer
/// needed last frame plus a margin, so the lamp keeps reusing the layers. A
/// consumer needing more this frame is refused by [`holds`] and replays its own.
fn layer_rect(spectators: Option<URect>, consumer: Option<Option<URect>>, extent: Extent3d) -> Option<URect> {
    let spectators = spectators?;
    let need = match consumer {
        None => return Some(spectators),
        Some(None) => return None,
        Some(Some(need)) => need,
    };
    let size = UVec2::new(extent.width, extent.height);
    let margin = UVec2::splat(CONSUMER_MARGIN_PX);
    let need = URect::from_corners(need.min.saturating_sub(margin), (need.max + margin).min(size));
    let rect = spectators.union(need);
    (rect.size() != size).then_some(rect)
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
        || ![COLOUR, DEPTH].into_iter().all(|format| {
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
            binding(2, false, false),
            binding(3, true, false),
            binding(4, false, true),
            binding(5, true, true),
        ],
    );
    let merge_layout =
        BindGroupLayoutDescriptor::new("crowd 2x merge", &[binding(0, false, false)]);
    let pass = |entry: &'static str, layout: &BindGroupLayoutDescriptor, defs, write_mask| {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(entry.into()),
            layout: vec![layout.clone()],
            vertex: VertexState {
                shader: SHADER,
                entry_point: Some("fullscreen".into()),
                ..default()
            },
            fragment: Some(FragmentState {
                shader: SHADER,
                shader_defs: defs,
                entry_point: Some(entry.into()),
                targets: vec![Some(ColorTargetState {
                    format: COLOUR,
                    blend: None,
                    write_mask,
                })],
            }),
            ..default()
        })
    };
    commands.insert_resource(Pipeline {
        resolve: pass(
            "resolve_pair",
            &resolve_layout,
            vec!["GRID_CROWD_PAIR_RESOLVE".into()],
            ColorWrites::ALL,
        ),
        merge: pass(
            "merge_pair",
            &merge_layout,
            Vec::new(),
            ColorWrites::ALL - ColorWrites::ALPHA,
        ),
        resolve_layout,
        merge_layout,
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
    layers: [Layer; 2],
    depth_copy: Texture,
    depth_view: TextureView,
    resolved: TextureView,
}

impl Targets {
    fn new(device: &RenderDevice, extent: Extent3d) -> Self {
        let texture = |label, size, format, sample_count| {
            device
                .create_texture(&TextureDescriptor {
                    label: Some(label),
                    size,
                    mip_level_count: 1,
                    sample_count,
                    dimension: TextureDimension::D2,
                    format,
                    usage: DRAW_SAMPLE,
                    view_formats: &[],
                })
                .create_view(&default())
        };
        let layers = std::array::from_fn(|i| {
            // Vulkan's (.25,.25)/(.75,.75) with a .5 viewport offset
            // are the native −.25/+ .25 sites around the integer raster centre.
            let offset = i as u32;
            let size = Extent3d {
                width: extent.width + offset,
                height: extent.height + offset,
                ..extent
            };
            let samples = 1 + offset;
            Layer {
                colour: texture("crowd opaque colour and owner", size, COLOUR, samples),
                depth: texture("crowd opaque depth", size, DEPTH, samples),
            }
        });
        let depth_copy = device.create_texture(&TextureDescriptor {
            label: Some("crowd source depth copy"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: DEPTH,
            usage: TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let depth_view = depth_copy.create_view(&default());
        Self {
            extent,
            layers,
            depth_copy,
            depth_view,
            resolved: texture("crowd resolved colour", extent, COLOUR, 1),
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

fn replay_variant(
    desc: &RenderPipelineDescriptor,
    two_samples: bool,
) -> Option<RenderPipelineDescriptor> {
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
    if two_samples {
        desc.multisample.count = 2;
        fragment.shader_defs.retain(|d| {
            !matches!(
                crate::foundation_backing::def_name(d),
                "GRID_PAINT_INTEGER_PHASE" | "GRID_POD_INTEGER_UV"
            )
        });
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
    let scissor = pixel_rect(area, extent);
    // No spectator on screen: nothing to resolve (the lamp replay then draws its own layers).
    let Some(scissor) = scissor else {
        scissor_stat(None, None, extent);
        return;
    };
    let consumer = if widen_for_consumer() {
        CONSUMER.lock().ok().and_then(|c| c.last)
    } else {
        None
    };
    let layers = layer_rect(scissor, consumer, extent);
    scissor_stat(Some(scissor), Some(layers), extent);
    let device = ctx.render_device();
    if extent.width.max(extent.height) >= device.limits().max_texture_dimension_2d {
        return;
    }
    let cache = world.resource::<PipelineCache>();
    let (Some(resolve), Some(merge)) = (
        cache.get_render_pipeline(pipeline.resolve),
        cache.get_render_pipeline(pipeline.merge),
    ) else {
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
    if !ids.iter().any(|&id| {
        crowd_role(cache.get_render_pipeline_descriptor(id))
            .is_some_and(|(card, standing)| card || standing)
    }) {
        return;
    }

    let Ok(mut state) = pipeline.state.lock() else {
        return;
    };
    state.centre = None;
    state.pair = None;
    state.drawn = layers;
    let mut variants = [
        bevy::platform::collections::HashMap::default(),
        bevy::platform::collections::HashMap::default(),
    ];
    let mut ready = true;
    let mut shareable = true;
    for id in ids {
        let (keys, compatible) = if let Some(entry) = state.variants.get(&id) {
            *entry
        } else {
            let desc = cache.get_render_pipeline_descriptor(id);
            let (Some(centre), Some(pair)) =
                (replay_variant(desc, false), replay_variant(desc, true))
            else {
                return;
            };
            let owner = crowd_role(desc).is_some_and(|(card, standing)| card || standing);
            let compatible = desc.fragment.as_ref()
                .and_then(|f| f.targets.first()?.as_ref())
                .is_some_and(|t| independent_rgb(t.blend, owner));
            let keys = [
                cache.queue_render_pipeline(centre),
                cache.queue_render_pipeline(pair),
            ];
            state.variants.insert(id, (keys, compatible));
            (keys, compatible)
        };
        shareable &= compatible;
        for (map, key) in variants.iter_mut().zip(keys) {
            if let (Some(stock), Some(replay)) = (
                cache.get_render_pipeline(id),
                cache.get_render_pipeline(key),
            ) {
                map.insert(stock.id(), replay);
            } else {
                ready = false;
            }
        }
    }
    if !ready {
        return;
    }
    if state
        .targets
        .as_ref()
        .is_none_or(|targets| targets.extent != extent)
    {
        state.targets = Some(Targets::new(device, extent));
    }
    let targets = state.targets.as_ref().expect("paired targets allocated");
    for (i, (layer, variants)) in targets.layers.iter().zip(variants).enumerate() {
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some(if i == 0 {
                "crowd centre ownership"
            } else {
                "crowd paired ownership and colour"
            }),
            color_attachments: &[Some(colour_attachment(&layer.colour, true))],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &layer.depth,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(0.0),
                    store: StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..default()
        });
        pass.set_pipeline_variants(variants);
        if i == 1 {
            pass.set_viewport(
                0.5,
                0.5,
                extent.width as f32,
                extent.height as f32,
                0.0,
                1.0,
            );
            pass.set_scissor_rect(0, 0, extent.width, extent.height);
        }
        // The pair's texel p holds the lanes of pixel p, so one rectangle serves both layers.
        if let Some(rect) = layers {
            pass.set_scissor_rect(rect.min.x, rect.min.y, rect.width(), rect.height());
        }
        if let Err(error) = opaque
            .render(&mut pass, world, view_entity)
            .and_then(|()| cutout.render(&mut pass, world, view_entity))
        {
            warn!("crowd opaque replay declined: {error:?}");
            return;
        }
    }

    let [centre, pair] = &targets.layers;
    let scene_depth = if depth
        .texture
        .usage()
        .contains(TextureUsages::TEXTURE_BINDING)
    {
        depth.view()
    } else {
        let mut source = depth.texture.as_image_copy();
        source.aspect = TextureAspect::DepthOnly;
        let mut copy = targets.depth_copy.as_image_copy();
        copy.aspect = TextureAspect::DepthOnly;
        ctx.command_encoder()
            .copy_texture_to_texture(source, copy, extent);
        &targets.depth_view
    };
    let resolve_group = ctx.render_device().create_bind_group(
        "crowd 2x resolve",
        &cache.get_bind_group_layout(&pipeline.resolve_layout),
        &BindGroupEntries::sequential((
            target.main_texture_view(),
            scene_depth,
            &centre.colour,
            &centre.depth,
            &pair.colour,
            &pair.depth,
        )),
    );
    let merge_group = ctx.render_device().create_bind_group(
        "crowd 2x merge",
        &cache.get_bind_group_layout(&pipeline.merge_layout),
        &BindGroupEntries::sequential((&targets.resolved,)),
    );
    for (shader, group, attachment) in [
        (
            resolve,
            &resolve_group,
            colour_attachment(&targets.resolved, true),
        ),
        (merge, &merge_group, target.get_color_attachment()),
    ] {
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("crowd paired resolve"),
            color_attachments: &[Some(attachment)],
            ..default()
        });
        pass.set_render_pipeline(shader);
        pass.set_bind_group(0, group, &[]);
        if let Some(rect) = scissor {
            pass.set_scissor_rect(rect.min.x, rect.min.y, rect.width(), rect.height());
        }
        pass.draw(0..3, 0..1);
    }
    if shareable {
        state.centre = CentreKey::new(world, view_entity, target, depth);
        state.pair = CentreKey::new(world, view_entity, target, depth);
    }
    if !pipeline.reported.swap(true, Ordering::Relaxed) {
        println!(
            "crowd_paired_coverage samples=2 independent_depth=true centre_verified_in_shader=true"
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
    assert_eq!(layer_rect(None, Some(Some(crowd)), extent), None);
    assert_eq!(layer_rect(Some(crowd), None, extent), Some(crowd));
    assert_eq!(layer_rect(Some(crowd), Some(None), extent), None);
    let lamp = URect::new(10, 300, 400, 490);
    assert_eq!(layer_rect(Some(crowd), Some(Some(lamp)), extent), Some(URect::new(0, 100, 432, 500)));
    assert_eq!(layer_rect(Some(crowd), Some(Some(URect::new(20, 20, 990, 480))), extent), None);
}

#[test]
fn layers_are_handed_on_only_when_they_hold_the_consumer_rect() {
    assert!(holds(None, None));
    assert!(holds(None, Some(URect::new(0, 0, 5, 5))));
    assert!(!holds(Some(URect::new(0, 0, 10, 10)), None));
    assert!(holds(Some(URect::new(0, 0, 10, 10)), Some(URect::new(2, 2, 8, 8))));
    assert!(!holds(Some(URect::new(0, 0, 10, 10)), Some(URect::new(2, 2, 12, 8))));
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
