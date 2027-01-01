//! Encoded replay at the one stock transparent owner.
#[path = "encoded_lamp_owner/opaque_backing.rs"]
mod opaque_backing;
#[path = "encoded_lamp_owner/marking_bounds.rs"]
mod marking_bounds;

use super::{Draw, DrawKind};
use crate::cockpit::windscreen;
use crate::track_decals::source_light::{DecalMaterial, SHADER as DECAL_SHADER};
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::{
    asset::{UntypedAssetId, uuid_handle},
    camera::{CompositingSpace, primitives::Aabb, visibility::NoFrustumCulling},
    core_pipeline::{
        core_3d::{MainTransparentPassDelegate, MainTransparentPassInput, Transparent3d},
        prepass::DeferredPrepass,
    },
    pbr::{
        DrawMaterial, MainPassZeroAlphaMaterial, MaterialBindGroupAllocators, PreparedMaterial,
        RenderMaterialInstances,
    },
    platform::collections::HashMap,
    prelude::*,
    render::{
        Extract, ExtractSchedule, RenderApp, RenderStartup,
        camera::TemporalJitter,
        erased_render_asset::ErasedRenderAssets,
        render_phase::{DrawFunctions, PhaseItem, SortedRenderPhase},
        render_resource::{binding_types::texture_2d, *},
        renderer::{RenderAdapter, RenderContext, RenderDevice},
        sync_world::MainEntity,
    },
    shader::ShaderDefVal,
};
use std::{
    ops::Range,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

const SHADER: Handle<Shader> = uuid_handle!("3dd5cff1-9608-4ed1-a5b1-e1491c14e418");
const MAIN: TextureFormat = TextureFormat::Rgba16Float;
const CODE: TextureFormat = TextureFormat::Rgb10a2Unorm;
const MASK: TextureFormat = TextureFormat::R8Unorm;
const DEPTH: TextureFormat = TextureFormat::Depth32Float;
const USAGE: TextureUsages = TextureUsages::RENDER_ATTACHMENT.union(TextureUsages::TEXTURE_BINDING);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Optics,
    Decal,
    Windscreen,
}

#[derive(Clone, Copy)]
struct Cover {
    asset: UntypedAssetId,
    kind: Kind,
    window: bool,
}

#[derive(Resource, Default)]
struct Covers {
    optics: bool,
    decals: bool,
    windscreens: bool,
    viewer: Option<Entity>,
    materials: HashMap<MainEntity, Cover>,
    /// Current world boxes for last frame's phase and newly visible covers.
    bounds: HashMap<MainEntity, (Vec3, Vec3)>,
    markings: marking_bounds::Markings,
    /// Main entities of the last replayed phase: whose boxes to extract next.
    wanted: Mutex<Vec<MainEntity>>,
}

impl Covers {
    fn enable(&mut self, kind: Kind) {
        match kind {
            Kind::Optics => self.optics = true,
            Kind::Decal => self.decals = true,
            Kind::Windscreen => self.windscreens = true,
        }
    }
}

#[derive(Resource)]
struct Transfer {
    seed_layout: BindGroupLayoutDescriptor,
    merge_layout: BindGroupLayoutDescriptor,
    seed: CachedRenderPipelineId,
    merge: CachedRenderPipelineId,
    fused: Option<CachedRenderPipelineId>,
    samples: Option<SampleTransfer>,
    state: Mutex<Cache>,
    failed: AtomicBool,
    reported: AtomicBool,
    windows_reported: AtomicBool,
    decals_reported: AtomicBool,
    samples_reported: AtomicBool,
    backing_reported: AtomicBool,
    windscreens_reported: AtomicBool,
}

struct SampleTransfer {
    seed_layout: BindGroupLayoutDescriptor,
    merge_layout: BindGroupLayoutDescriptor,
    seed: CachedRenderPipelineId,
    merge: CachedRenderPipelineId,
    fused: Option<CachedRenderPipelineId>,
    backing: Option<opaque_backing::Pipelines>,
}

#[derive(Default)]
struct Variants {
    encoded: HashMap<(CachedRenderPipelineId, Kind, u32), CachedRenderPipelineId>,
    centre_depth: HashMap<CachedRenderPipelineId, CachedRenderPipelineId>,
}

#[derive(Default)]
struct Cache {
    variants: Variants,
    scratch: Option<Scratch>,
    backing: opaque_backing::State,
}

struct Scratch {
    extent: Extent3d,
    code: TextureView,
    mask: TextureView,
    samples: Option<SampleScratch>,
}

struct SampleScratch {
    depth_copy: Texture,
    depth_source: TextureView,
    depth_lanes: TextureView,
    centre_discard: Option<[TextureView; 2]>,
    code: TextureView,
    mask: TextureView,
}

pub(super) fn install_optics(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    install(app, Kind::Optics)
}

pub(crate) fn install_decals(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    install(app, Kind::Decal)
}

pub(crate) fn install_windscreens(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    install(app, Kind::Windscreen)
}

/// Registers the `grid_app::encoded_lamp_attachments` import module. Every
/// shader that imports it calls this from its own install, not only the lamp
/// replay: a pipeline whose import is missing waits forever (row 350: the
/// crowd pair passes stayed waiting in scenes without cars, so the pipeline
/// warm-up never went quiet and always ran to its frame cap). Registering
/// twice replaces the module with the same source.
pub(crate) fn register_attachments(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    app.world_mut().resource_mut::<Assets<Shader>>().insert(
        SHADER.id(),
        Shader::from_wgsl(
            include_str!("encoded_lamp_attachments.wgsl"),
            "grid_encoded_lamp_attachments.wgsl",
        ),
    )?;
    Ok(())
}

fn install(app: &mut App, kind: Kind) -> Result<(), Box<dyn std::error::Error>> {
    let Some(render) = app.get_sub_app_mut(RenderApp) else {
        println!("lamp_replay_trace install missing RenderApp");
        return Ok(());
    };
    if let Some(mut covers) = render.world_mut().get_resource_mut::<Covers>() {
        covers.enable(kind);
        return Ok(());
    }
    if render
        .world()
        .contains_resource::<MainTransparentPassDelegate>()
    {
        return Err("main transparent pass already has a delegate".into());
    }
    register_attachments(app)?;
    let mut covers = Covers::default();
    covers.enable(kind);
    app.sub_app_mut(RenderApp)
        .insert_resource(MainTransparentPassDelegate(replay))
        .insert_resource(covers)
        .add_systems(ExtractSchedule, extract)
        .add_systems(RenderStartup, initialize);
    println!("lamp_replay_trace delegate installed");
    Ok(())
}

type CoverDiagnostics = (
    Option<&'static Name>,
    Option<&'static ChildOf>,
    Has<Aabb>,
    Has<NoFrustumCulling>,
    Has<GlobalTransform>,
);

#[allow(clippy::too_many_arguments, clippy::type_complexity)] // Bevy queries for the three material owners and their geometry.
fn extract(
    camera: Extract<Query<Entity, With<crate::ViewerCamera>>>,
    draws: Extract<Query<(Entity, &Draw)>>,
    visible: Extract<Query<(&GlobalTransform, &Aabb, &ViewVisibility), Without<NoFrustumCulling>>>,
    decals: Extract<Query<(Entity, &MeshMaterial3d<DecalMaterial>, &Mesh3d)>>,
    meshes: Extract<Res<Assets<Mesh>>>,
    windscreens: Extract<Query<(Entity, &MeshMaterial3d<windscreen::Material>)>>,
    boxes: Extract<Query<(&GlobalTransform, &Aabb), Without<NoFrustumCulling>>>,
    names: Extract<Query<CoverDiagnostics>>,
    mut covers: ResMut<Covers>,
) {
    covers.viewer = camera.single().ok();
    covers.materials.clear();
    let wanted = std::mem::take(covers.wanted.get_mut().unwrap_or_else(|e| e.into_inner()));
    covers.bounds.clear();
    covers.markings.clear();
    static FRAME: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let frame = FRAME.fetch_add(1, Ordering::Relaxed);
    for entity in wanted {
        if let Ok((transform, aabb)) = boxes.get(entity.id()) {
            covers.bounds.insert(entity, world_box(transform, aabb));
            if tuning().markings && covers.decals
                && let Ok((_, _, handle)) = decals.get(entity.id())
                && let Some(mesh) = meshes.get(handle.id())
            {
                covers.markings.add(entity, transform, mesh);
            }
        } else {
            fallback(Fallback::Unboxed);
            unboxed_report(&names, entity.id(), frame);
        }
    }
    if covers.optics {
        covers.materials.extend(
            draws
                .iter()
                .filter(|(_, draw)| matches!(draw.kind, DrawKind::Cover | DrawKind::Window | DrawKind::Grill))
                .map(|(entity, draw)| {
                    (
                        entity.into(),
                        Cover {
                            asset: draw.asset_id(),
                            kind: Kind::Optics,
                            window: draw.kind == DrawKind::Window,
                        },
                    )
                }),
        );
    }
    if covers.decals {
        covers.materials.extend(decals.iter().map(|(entity, material, _)| {
            (
                entity.into(),
                Cover {
                    asset: material.id().untyped(),
                    kind: Kind::Decal,
                    window: false,
                },
            )
        }));
    }
    if covers.windscreens {
        covers.materials.extend(windscreens.iter().map(|(entity, material)| {
            (
                entity.into(),
                Cover {
                    asset: material.id().untyped(),
                    kind: Kind::Windscreen,
                    window: false,
                },
            )
        }));
    }

    // A turn or a camera change can bring an entire grid into view before
    // it reaches wanted. Use the same conservative boxes on that first
    // frame too. Visibility is only a hint to prefetch, never a draw filter.
    let Covers { materials, bounds, .. } = &mut *covers;
    for &entity in materials.keys() {
        if !bounds.contains_key(&entity)
            && let Ok((transform, aabb, visibility)) = visible.get(entity.id())
            && visibility.get()
        {
            bounds.insert(entity, world_box(transform, aabb));
        }
    }
}

fn initialize(
    mut commands: Commands,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    adapter: Res<RenderAdapter>,
) {
    let limits = device.limits();
    let usable = |format: TextureFormat| {
        let caps = format.guaranteed_format_features(device.features());
        caps.allowed_usages.contains(USAGE)
            && caps.flags.contains(TextureFormatFeatureFlags::BLENDABLE)
    };
    if limits.max_color_attachments < 2
        || limits.max_color_attachment_bytes_per_sample < 9
        || ![MAIN, CODE, MASK].into_iter().all(usable)
    {
        warn!("encoded lamp owner: unsupported attachment limits; using linear");
        return;
    }
    let image = || texture_2d(TextureSampleType::Float { filterable: false });
    let seed_layout = BindGroupLayoutDescriptor::new(
        "lamp seed",
        &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (image(),)),
    );
    let merge_layout = BindGroupLayoutDescriptor::new(
        "lamp merge",
        &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (image(), image())),
    );
    let resolve_targets = || {
        vec![Some(ColorTargetState { format: MAIN, blend: None, write_mask: ColorWrites::ALL })]
    };
    let pipeline = |name: &'static str, targets, layout: &BindGroupLayoutDescriptor, samples,
                    shader_defs: Vec<ShaderDefVal>, depth_stencil| {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(name.into()),
            layout: vec![layout.clone()],
            vertex: VertexState {
                shader: SHADER,
                entry_point: Some("fullscreen".into()),
                ..default()
            },
            fragment: Some(FragmentState {
                shader: SHADER,
                entry_point: Some(name.into()),
                shader_defs,
                targets,
            }),
            multisample: MultisampleState { count: samples, ..default() },
            depth_stencil,
            ..default()
        })
    };
    let fuse = metal_optical_batch();
    let samples = if device.features().contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
        && adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::DEPTH_TEXTURE_AND_BUFFER_COPIES)
        && [CODE, MASK, DEPTH].into_iter().all(|format| {
            let caps = adapter.get_texture_format_features(format);
            caps.allowed_usages.contains(USAGE) && caps.flags.contains(TextureFormatFeatureFlags::MULTISAMPLE_X2)
        })
    {
        let seed_layout = BindGroupLayoutDescriptor::new(
            "lamp sample seed",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (image(), texture_2d(TextureSampleType::Depth)),
            ),
        );
        let sample_binding = |binding| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::FRAGMENT,
            ty: BindingType::Texture {
                sample_type: TextureSampleType::Float { filterable: false },
                view_dimension: TextureViewDimension::D2,
                multisampled: true,
            },
            count: None,
        };
        let merge_layout = BindGroupLayoutDescriptor::new(
            "lamp sample resolve",
            &[sample_binding(0), sample_binding(1)],
        );
        let seed = pipeline(
            "seed_samples",
            seed_targets(),
            &seed_layout,
            2,
            vec!["GRID_LAMP_SEED_SAMPLES".into()],
            Some(seed_depth(true)),
        );
        let merge = pipeline(
            "merge_samples",
            resolve_targets(),
            &merge_layout,
            1,
            vec!["GRID_LAMP_RESOLVE_SAMPLES".into()],
            None,
        );
        let backing = opaque_backing::Pipelines::new(&cache, &adapter, &device, &merge_layout);
        let fused = fuse.then(|| pipeline(
            "merge_samples", resolve_targets(), &merge_layout, 1,
            vec!["GRID_LAMP_RESOLVE_SAMPLES".into()], Some(seed_depth(false)),
        ));
        Some(SampleTransfer { seed_layout, merge_layout, seed, merge, fused, backing })
    } else {
        None
    };
    println!("lamp_replay_trace transfer initialized");
    commands.insert_resource(Transfer {
        seed: pipeline("seed", seed_targets(), &seed_layout, 1, vec![], Some(seed_depth(false))),
        merge: pipeline("merge", resolve_targets(), &merge_layout, 1, vec![], None),
        fused: fuse.then(|| pipeline(
            "merge", resolve_targets(), &merge_layout, 1, vec![], Some(seed_depth(false)),
        )),
        samples,
        seed_layout,
        merge_layout,
        state: Mutex::default(),
        failed: AtomicBool::new(false),
        reported: AtomicBool::new(false),
        windows_reported: AtomicBool::new(false),
        decals_reported: AtomicBool::new(false),
        samples_reported: AtomicBool::new(false),
        backing_reported: AtomicBool::new(false),
        windscreens_reported: AtomicBool::new(false),
    });
}

// Seed and cover draws share a render pass. The seed initializes RGB10A2 and
// clears the coverage mask inside its transfer area; everything after it reads
// only that area, so the span targets are loaded, not cleared (issue 102).
fn seed_targets() -> Vec<Option<ColorTargetState>> {
    vec![
        Some(ColorTargetState { format: CODE, blend: None, write_mask: ColorWrites::ALL }),
        Some(ColorTargetState { format: MASK, blend: None, write_mask: ColorWrites::RED }),
    ]
}

// Only the multisampled seed initializes private depth lanes. A single-sample
// seed must leave scene depth untouched for the subsequent ordered draws.
fn seed_depth(lanes: bool) -> DepthStencilState {
    DepthStencilState {
        format: DEPTH,
        depth_write_enabled: Some(lanes),
        depth_compare: Some(CompareFunction::Always),
        stencil: default(),
        bias: default(),
    }
}

fn encoded_descriptor(
    mut descriptor: RenderPipelineDescriptor,
    kind: Kind,
    samples: u32,
) -> Option<RenderPipelineDescriptor> {
    let depth = descriptor.depth_stencil.as_mut()?;
    if descriptor.multisample.count != 1
        || descriptor.multisample.alpha_to_coverage_enabled
        || depth.format != TextureFormat::Depth32Float
        || depth.depth_compare != Some(CompareFunction::GreaterEqual)
        || depth.depth_write_enabled != Some(kind == Kind::Optics)
    {
        return None;
    }
    let native = BlendComponent {
        src_factor: BlendFactor::SrcAlpha,
        dst_factor: BlendFactor::OneMinusSrcAlpha,
        operation: BlendOperation::Add,
    };
    let fragment = descriptor.fragment.as_mut()?;
    let has = |name| {
        fragment
            .shader_defs
            .iter()
            .any(|def| matches!(def, ShaderDefVal::Bool(key, true) if key == name))
    };
    let (alpha, definition, label) = match kind {
        Kind::Optics
            if fragment.shader.id() == super::SHADER.id() && has("GRID_LINEAR_LAMP_COVER") =>
        {
            (native, "GRID_ENCODED_LAMP_COVER", "grid_encoded_lamp_cover")
        }
        Kind::Decal
            if fragment.shader.id() == DECAL_SHADER.id()
                && has("GRID_DECAL_SOURCE_BASIS")
                && matches!(fragment.entry_point.as_deref(), None | Some("fragment"))
                && !descriptor.primitive.unclipped_depth
                && ![
                    "OIT_ENABLED",
                    "MULTISAMPLED",
                    "PREPASS_PIPELINE",
                    "DEFERRED_PREPASS",
                    "PREMULTIPLY_ALPHA",
                    "ALPHA_TO_COVERAGE",
                    "MESHLET_MESH_MATERIAL_PASS",
                ]
                .into_iter()
                .any(has) =>
        {
            let zero = BlendComponent {
                src_factor: BlendFactor::Zero,
                dst_factor: BlendFactor::Zero,
                operation: BlendOperation::Add,
            };
            (zero, "GRID_ENCODED_DECAL", "grid_encoded_decal")
        }
        Kind::Windscreen if fragment.shader.id() == windscreen::SHADER.id() => {
            (native, "GRID_ENCODED_WINDSCREEN", "grid_encoded_windscreen")
        }
        _ => return None,
    };
    let [Some(target)] = fragment.targets.as_mut_slice() else {
        return None;
    };
    if target.format != MAIN || target.write_mask != ColorWrites::ALL {
        return None;
    }
    let encoded_blend = BlendState { color: native, alpha };
    if kind == Kind::Windscreen {
        if target.blend?.color != native {
            return None;
        }
        // D3D9 LESS on conventional depth becomes GREATER on Bevy's reverse-Z
        // attachment. Both colour and alpha use the draw's straight opacity.
        depth.depth_compare = Some(CompareFunction::Greater);
        depth.depth_write_enabled = Some(true);
        target.blend = Some(encoded_blend);
    } else if target.blend != Some(encoded_blend) {
        return None;
    }
    target.format = CODE;
    fragment.targets.push(Some(ColorTargetState {
        format: MASK,
        blend: Some(BlendState {
            color: BlendComponent {
                src_factor: BlendFactor::One,
                dst_factor: BlendFactor::One,
                operation: BlendOperation::Max,
            },
            alpha: BlendComponent::REPLACE,
        }),
        write_mask: ColorWrites::RED,
    }));
    fragment.shader_defs.push(definition.into());
    if samples == 2 {
        match kind {
            Kind::Optics => {
                descriptor.vertex.shader_defs.push("GRID_LAMP_NATIVE_COVER_RASTER".into());
                fragment.shader_defs.push("GRID_LAMP_NATIVE_COVER_RASTER".into());
                fragment.shader_defs.push("GRID_LAMP_PAIR_WRITE_MASK".into());
            }
            Kind::Decal => fragment.shader_defs.push("GRID_TRANSLATED_DECAL".into()),
            Kind::Windscreen => return None,
        }
        descriptor.multisample.count = 2;
    }
    descriptor.label = Some(label.into());
    Some(descriptor)
}

/// One run of the replay. A stock span renders its phase ranges in one pass;
/// a cover span seeds, draws and resolves its cover items. `rect` holds the
/// pixels the span can touch (see [`Bounds`]).
enum Span {
    Stock {
        ranges: Vec<Range<usize>>,
        rects: Vec<IRect>,
    },
    Cover {
        // Markings translate the viewport and never write centre depth.
        // Keep them separate from lenses even if both use two samples.
        decal: bool,
        centre: SortedRenderPhase<Transparent3d>,
        lanes: Option<SortedRenderPhase<Transparent3d>>,
        rects: Vec<IRect>,
    },
}

impl Span {
    /// Whether no batch of the span can touch a pixel of `rect`.
    fn apart(&self, rect: IRect) -> bool {
        let (Span::Stock { rects, .. } | Span::Cover { rects, .. }) = self;
        rects.iter().all(|r| apart(*r, rect))
    }

    /// Only consecutive compatible covers can overlap. A hoisted batch must
    /// also miss the destination, since it would otherwise blend before resolve.
    fn cover_target(spans: &[Self], rect: IRect, merge: bool, decal: bool, paired: bool) -> Option<usize> {
        for (index, span) in spans.iter().enumerate().rev() {
            if matches!(span, Self::Cover { lanes, decal: previous, .. }
                if lanes.is_some() == paired && *previous == decal)
                && (index + 1 == spans.len() || span.apart(rect))
            {
                return Some(index);
            }
            if !merge || !span.apart(rect) {
                break;
            }
        }
        None
    }
}

/// The first windscreen pane opens a span of its own and later panes never
/// join one before it, so everything outside the car can be drawn first.
fn pane_target(target: Option<usize>, first_pane: Option<usize>) -> Option<usize> {
    target.filter(|index| first_pane.is_some_and(|first| *index >= first))
}

/// Pixels of margin around a projected box: covers the two-sample lanes'
/// half-pixel offset and any sub-pixel jitter.
const RECT_MARGIN: i32 = 2;

/// Union that ignores empty rectangles (an empty `IRect` still has corners).
fn join(a: IRect, b: IRect) -> IRect {
    if a.is_empty() {
        b
    } else if b.is_empty() {
        a
    } else {
        a.union(b)
    }
}

fn apart(a: IRect, b: IRect) -> bool {
    a.intersect(b).is_empty()
}

/// World box of a mesh entity's local `Aabb`, grown by a small margin.
/// The part `[t0, t1]` of the clip-space segment `a`..`b` with `0 <= z <= w`,
/// or None when no part of it is.
fn slab_segment(a: Vec4, b: Vec4) -> Option<(f32, f32)> {
    let (mut t0, mut t1) = (0f32, 1f32);
    for (da, db) in [(a.z, b.z), (a.w - a.z, b.w - b.z)] {
        if da < 0. && db < 0. {
            return None;
        }
        if da < 0. {
            t0 = t0.max(da / (da - db));
        } else if db < 0. {
            t1 = t1.min(da / (da - db));
        }
    }
    (t0 <= t1).then_some((t0, t1))
}

fn world_box(transform: &GlobalTransform, aabb: &Aabb) -> (Vec3, Vec3) {
    let affine = transform.affine();
    let centre = affine.transform_point3a(aabb.center);
    let m = affine.matrix3;
    let h = aabb.half_extents;
    let half = (m.x_axis.abs() * h.x + m.y_axis.abs() * h.y + m.z_axis.abs() * h.z) * 1.02
        + Vec3A::splat(0.02);
    (Vec3::from(centre - half), Vec3::from(centre + half))
}

/// Conservative screen rectangles of phase items in the replayed view.
///
/// Every cover change used to open a new span (about six passes, three of
/// them full screen) because the phase interleaves cover and stock items by
/// distance. A cover batch whose rectangle is apart from every span drawn
/// since the last compatible cover span cannot share a pixel with them, so
/// it joins that span: blending, depth and the masked resolve give the same
/// value in every pixel. An item without a box (no `Aabb`, `NoFrustumCulling`,
/// first seen stock item) or wholly outside the depth range covers the whole view and keeps
/// the stock order. `GRID_LAMP_SPAN_MERGE=0` keeps the per-change spans.
struct Bounds<'a> {
    covers: &'a Covers,
    clip_from_world: Mat4,
    size: Vec2,
    full: IRect,
    merge: bool,
    /// Rectangles smaller than this on both axes draw through the stock path; 0 = never.
    small: i32,
}

impl Bounds<'_> {
    fn rect(&self, entity: MainEntity) -> IRect {
        let Some(&(min, max)) = self.covers.bounds.get(&entity) else {
            fallback(Fallback::NoBounds);
            return self.full;
        };
        let corner = |i: usize| {
            let world = Vec3::new(
                if i & 1 == 0 { min.x } else { max.x },
                if i & 2 == 0 { min.y } else { max.y },
                if i & 4 == 0 { min.z } else { max.z },
            );
            self.clip_from_world * world.extend(1.0)
        };
        let clip: [Vec4; 8] = std::array::from_fn(corner);
        if clip.iter().any(|c| !c.is_finite()) {
            fallback(Fallback::NonFinite);
            return self.full;
        }
        let mut lo = Vec2::splat(f32::INFINITY);
        let mut hi = Vec2::splat(f32::NEG_INFINITY);
        let mut kept = false;
        let mut include = |point: Vec4| {
            let ndc = point.truncate().truncate() / point.w;
            let pixel = Vec2::new((ndc.x * 0.5 + 0.5) * self.size.x, (0.5 - ndc.y * 0.5) * self.size.y);
            lo = lo.min(pixel);
            hi = hi.max(pixel);
            kept = true;
        };
        // A box wholly inside the depth slab needs only eight projections.
        // Clipping its twelve edges would visit each endpoint three times.
        if clip.iter().all(|p| p.w > 1e-6 && p.z >= 0. && p.z <= p.w) {
            for point in clip {
                include(point);
            }
        } else {
            // Every visible point has 0 <= z <= w (the near and far planes with
            // either depth convention), so the box is clipped to that slab and
            // bounded by the corners inside it and the points where its twelve
            // edges cross a plane. Those points have w > 0 and project finitely.
            for a in 0..8 {
                for axis in [1, 2, 4] {
                    let b = a | axis;
                    if b == a {
                        continue;
                    }
                    let Some((t0, t1)) = slab_segment(clip[a], clip[b]) else {
                        continue;
                    };
                    for t in [t0, t1] {
                        let point = clip[a].lerp(clip[b], t);
                        if point.w <= 1e-6 {
                            fallback(Fallback::CameraPlane);
                            return self.full;
                        }
                        include(point);
                    }
                }
            }
        }
        if !kept {
            fallback(Fallback::CameraPlane);
            return self.full;
        }
        if !(lo.is_finite() && hi.is_finite()) {
            fallback(Fallback::NonFinite);
            return self.full;
        }
        // A corner grazing the camera plane can saturate the integer cast.
        IRect::new(
            (lo.x.floor() as i32).saturating_sub(RECT_MARGIN),
            (lo.y.floor() as i32).saturating_sub(RECT_MARGIN),
            (hi.x.ceil() as i32).saturating_add(RECT_MARGIN),
            (hi.y.ceil() as i32).saturating_add(RECT_MARGIN),
        )
        .intersect(self.full)
    }
}

/// Span planning settings, read once.
struct Tuning {
    /// Reuse the completed centre replay. `ab` alternates frames for profiling.
    reuse_centre: bool,
    centre_ab: bool,
    /// Row 412: also reuse the crowd pass's two-sample layer (`GRID_LAMP_PAIR=0`: own replay).
    reuse_pair: bool,
    /// Finish the opaque replay independently of the rest of the main view.
    split: bool,
    /// Tighten large marking transfers after span membership has been decided.
    markings: bool,
    /// Limit seed, resolve and lens-write transfers to the cover span's projected bounds
    /// (`GRID_LAMP_SCISSOR=0` draws them over the whole target).
    scissor: bool,
    /// Limit the opaque backing replay to the union of the sampled cover spans'
    /// transfer rectangles (`GRID_LAMP_BACKING_SCISSOR=0` replays the whole target).
    backing_scissor: bool,
    /// Hoist a cover batch into an earlier span past batches that cannot touch its pixels.
    merge: bool,
    /// Draw a cover batch through the stock (linear) path when its screen rectangle is smaller
    /// than this many pixels on both axes, at an 800-pixel-high view; scaled with the view height.
    small_px: f32,
    /// Diagnostic: alternate the settings above with both off every this many frames and report
    /// the frame interval of each half (`lamp_span_ab`).
    ab_period: u64,
    /// Diagnostic (`GRID_LAMP_AB_MODE=backing`): the A/B "off" half keeps the span settings and
    /// drops the opaque sample backing instead (measurement only: the lane seed changes).
    ab_backing: bool,
    /// Diagnostic (`GRID_LAMP_BOUNDS_DEBUG=N`): from extract frame N on, name each new kind of
    /// cover entity without a box (`lamp_unboxed`).
    bounds_debug: Option<u32>,
}

fn tuning() -> &'static Tuning {
    static TUNING: std::sync::OnceLock<Tuning> = std::sync::OnceLock::new();
    TUNING.get_or_init(|| {
        let var = |name| crate::dev::var(name).ok();
        let centre = var("GRID_LAMP_CENTRE");
        let tuning = Tuning {
            reuse_centre: centre.as_deref() != Some("0"),
            centre_ab: centre.as_deref() == Some("ab"),
            reuse_pair: var("GRID_LAMP_PAIR").as_deref() != Some("0"),
            split: var("GRID_LAMP_SPLIT").as_deref() != Some("0"),
            markings: var("GRID_LAMP_MARKING_BOUNDS").as_deref() != Some("0"),
            scissor: var("GRID_LAMP_SCISSOR").as_deref() != Some("0"),
            backing_scissor: var("GRID_LAMP_BACKING_SCISSOR").as_deref() != Some("0"),
            merge: var("GRID_LAMP_SPAN_MERGE").as_deref() != Some("0"),
            small_px: var("GRID_LAMP_SMALL_PX").and_then(|v| v.parse().ok()).unwrap_or(SMALL_PX),
            ab_period: var("GRID_LAMP_SPAN_AB").and_then(|v| v.parse().ok()).unwrap_or(0),
            ab_backing: var("GRID_LAMP_AB_MODE").as_deref() == Some("backing"),
            bounds_debug: var("GRID_LAMP_BOUNDS_DEBUG").and_then(|v| v.parse().ok()),
        };
        println!(
            "lamp_span_merge version=4 on={} margin_px={RECT_MARGIN} small_px={} ab_period={} ab_backing={} scissor={} backing_scissor={} split={} markings={} reuse_centre={} centre_ab={} reuse_pair={}",
            tuning.merge, tuning.small_px, tuning.ab_period, tuning.ab_backing, tuning.scissor,
            tuning.backing_scissor, tuning.split, tuning.markings, tuning.reuse_centre, tuning.centre_ab,
            tuning.reuse_pair
        );
        tuning
    })
}

/// Default for `Tuning::small_px`.
const SMALL_PX: f32 = 64.0;

/// Per-frame span counts and frame intervals, printed as `lamp_span_stats` every 600 frames, or
/// after every on/off pair of halves with `ab_period`.
#[derive(Default)]
struct SpanStats {
    frames: u64,
    last: Option<std::time::Instant>,
    /// Per variant (0 = settings on, 1 = off): frames, interval sum (s), cover spans, stock
    /// spans, hoisted batches, small batches, paired decal spans.
    sums: [[f64; 7]; 2],
}

static SPAN_STATS: Mutex<Option<SpanStats>> = Mutex::new(None);

/// Why a rectangle fell back to the whole target, and how often the opaque
/// backing replay kept the whole target: cumulative counts, printed with
/// `lamp_span_stats` as `lamp_rect_fallbacks`.
#[derive(Clone, Copy)]
enum Fallback {
    /// A cover entity the planner asked for has no `Aabb` (or opts out of culling).
    Unboxed,
    /// An item had no bounds this frame (new entity, or unboxed).
    NoBounds,
    /// No part of a box lies between the near and far planes, or a kept point reaches
    /// the camera plane.
    CameraPlane,
    NonFinite,
    /// Frames with an opaque backing replay, and those of them drawn unclipped.
    BackingFrames,
    BackingFull,
}

static FALLBACKS: [std::sync::atomic::AtomicU64; 6] = [const { std::sync::atomic::AtomicU64::new(0) }; 6];

/// `GRID_LAMP_BOUNDS_DEBUG=N`: from extract frame N on, name each new kind
/// (name, parent, grandparent, flags) of cover entity without a box, up to 60.
fn unboxed_report(
    names: &Query<CoverDiagnostics>,
    entity: Entity,
    frame: u32,
) {
    static SEEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let Some(start) = tuning().bounds_debug else {
        return;
    };
    if frame < start {
        return;
    }
    let name_of = |e: Entity| names.get(e).ok().and_then(|(n, ..)| n).map(|n| n.as_str().to_owned());
    let key = match names.get(entity) {
        Err(_) => "missing_in_main_world".to_owned(),
        Ok((name, parent, aabb, unculled, transform)) => {
            let parent = parent.map(ChildOf::parent);
            let grand = parent.and_then(|p| names.get(p).ok()).and_then(|(_, g, ..)| g).map(ChildOf::parent);
            format!(
                "name={:?} parent={:?} grandparent={:?} aabb={aabb} no_frustum_culling={unculled} transform={transform}",
                name.map(Name::as_str),
                parent.and_then(name_of),
                grand.and_then(name_of),
            )
        }
    };
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if seen.len() < 60 && !seen.contains(&key) {
        println!("lamp_unboxed frame={frame} entity={entity} {key}");
        seen.push(key);
    }
}

fn fallback(kind: Fallback) {
    FALLBACKS[kind as usize].fetch_add(1, Ordering::Relaxed);
}

/// Render-thread time spent planning and recording the replay, per variant (nanoseconds).
static REPLAY_NS: [std::sync::atomic::AtomicU64; 2] =
    [std::sync::atomic::AtomicU64::new(0), std::sync::atomic::AtomicU64::new(0)];

struct ReplayTimer(usize, std::time::Instant);

impl Drop for ReplayTimer {
    fn drop(&mut self) {
        REPLAY_NS[self.0].fetch_add(self.1.elapsed().as_nanos() as u64, Ordering::Relaxed);
    }
}

/// The variant planned for this frame: 0 = settings on, 1 = off (only with `ab_period`).
fn span_variant() -> usize {
    let period = tuning().ab_period;
    let frames = SPAN_STATS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |s| s.frames);
    usize::from(period != 0 && (frames / period) % 2 == 1)
}

fn span_stats(variant: usize, cover: usize, stock: usize, hoisted: usize, small: usize, decals: usize) {
    let mut guard = SPAN_STATS.lock().unwrap_or_else(|e| e.into_inner());
    let stats = guard.get_or_insert_with(SpanStats::default);
    let now = std::time::Instant::now();
    let period = tuning().ab_period;
    // The first frame of each A/B half pays the switch; leave its interval out.
    let first = period != 0 && stats.frames.is_multiple_of(period);
    if let Some(last) = stats.last.replace(now)
        && !first
    {
        let sums = &mut stats.sums[variant];
        sums[0] += 1.0;
        sums[1] += (now - last).as_secs_f64();
        for (sum, add) in sums[2..].iter_mut().zip([cover, stock, hoisted, small, decals]) {
            *sum += add as f64;
        }
    }
    stats.frames += 1;
    let every = if period != 0 { 2 * period } else { 600 };
    if stats.frames.is_multiple_of(every) {
        for (variant, sums) in stats.sums.iter().enumerate().filter(|(_, s)| s[0] > 0.0) {
            let n = sums[0];
            println!(
                "lamp_span_stats variant={} frames={n} frame_ms={:.3} cover_spans={:.2} stock_spans={:.2} hoisted={:.2} small={:.2} paired_decal_spans={:.2} replay_ms={:.3}",
                ["on", "off"][variant], 1000.0 * sums[1] / n, sums[2] / n, sums[3] / n, sums[4] / n, sums[5] / n, sums[6] / n,
                REPLAY_NS[variant].load(Ordering::Relaxed) as f64 / 1e6 / n
            );
        }
        let [unboxed, no_bounds, plane, nonfinite, backing, full] =
            FALLBACKS.each_ref().map(|count| count.load(Ordering::Relaxed));
        println!(
            "lamp_rect_fallbacks unboxed={unboxed} no_bounds={no_bounds} camera_plane={plane} nonfinite={nonfinite} backing_frames={backing} backing_full={full}"
        );
        if period == 0 {
            stats.sums = Default::default();
        }
    }
}

#[derive(Default)]
struct Counts {
    optics: usize,
    windows: usize,
    decals: usize,
    windscreens: usize,
}

// Only the two-sample lens resolve needs the centre depth without colour.
// Retain the single-sample vertex path (including its original raster phase).
// The cover shader never alpha-tests the lens, even at zero opacity.
fn centre_depth_descriptor(mut desc: RenderPipelineDescriptor) -> Option<RenderPipelineDescriptor> {
    let fragment = desc.fragment.as_mut()?;
    let has = |name| fragment.shader_defs.iter()
        .any(|def| matches!(def, ShaderDefVal::Bool(key, true) if key == name));
    if fragment.shader.id() != super::SHADER.id()
        || !has("GRID_LINEAR_LAMP_COVER") || !has("GRID_ENCODED_LAMP_COVER")
        || has("GRID_CABIN_BASIC") || has("GRID_COCKPIT_PRIORITY")
        || desc.multisample.count != 1 || desc.multisample.alpha_to_coverage_enabled
        || desc.depth_stencil.as_ref()?.depth_write_enabled != Some(true)
    {
        return None;
    }
    desc.label = Some("grid_lamp_centre_depth".into());
    fragment.shader_defs.push("GRID_LENS_CENTRE_DEPTH".into());
    fragment.entry_point = Some("centre_depth".into());
    fragment.targets = vec![Some(ColorTargetState {
        format: MAIN, blend: None, write_mask: ColorWrites::empty(),
    })];
    Some(desc)
}

fn prepare_centre_depth(
    centre: &mut SortedRenderPhase<Transparent3d>,
    pipelines: &PipelineCache,
    variants: &Variants,
) -> bool {
    // Never mix pipelines for the scratch targets and the scene attachment.
    let cached = &variants.centre_depth;
    if !centre.items.values().all(|item| {
        cached.get(&item.pipeline).and_then(|id| pipelines.get_render_pipeline(*id)).is_some()
    }) {
        return false;
    }
    for item in centre.items.values_mut() {
        item.pipeline = cached[&item.pipeline];
    }
    static FIRST: std::sync::Once = std::sync::Once::new();
    FIRST.call_once(|| println!("lamp_centre_depth fused=true"));
    true
}

fn get_encoded_pipeline(
    pipelines: &PipelineCache,
    variants: &mut Variants,
    original: CachedRenderPipelineId,
    kind: Kind,
    samples: u32,
) -> Result<CachedRenderPipelineId, &'static str> {
    let key = (original, kind, samples);
    let id = if let Some(id) = variants.encoded.get(&key) {
        *id
    } else {
        let descriptor = encoded_descriptor(
            pipelines.get_render_pipeline_descriptor(original).clone(),
            kind,
            samples,
        )
        .ok_or("cover descriptor differs")?;
        let id = pipelines.queue_render_pipeline(descriptor);
        variants.encoded.insert(key, id);
        // Compile in parallel with the paired lens. Waiting until the first
        // sampled draw adds a warm-up frame and shifts Temporal's jitter.
        if cfg!(all(target_os = "macos", target_arch = "aarch64"))
            && kind == Kind::Optics && samples == 2 && metal_optical_batch()
            && crate::dev::var("GRID_METAL_LENS_DEPTH").as_deref() != Ok("0")
            && let Some(&centre) = variants.encoded.get(&(original, kind, 1))
            && let Some(depth) = centre_depth_descriptor(
                pipelines.get_render_pipeline_descriptor(centre).clone(),
            )
        {
            variants.centre_depth.insert(centre, pipelines.queue_render_pipeline(depth));
        }
        id
    };
    pipelines.get_render_pipeline(id).ok_or("encoded pipeline pending or failed")?;
    Ok(id)
}

// Only advance over whole draw commands. Followers can have a nonempty
// range of their own, and an empty or incompatible leader ends the set.
#[cfg(any(target_os = "macos", test))]
fn cover_set_end<K: PartialEq>(
    mut end: usize,
    key: K,
    mut next: impl FnMut(usize) -> Option<(K, usize)>,
) -> usize {
    while let Some((candidate, count)) = next(end) {
        if candidate != key || count == 0 {
            break;
        }
        end += count;
    }
    end
}

#[allow(clippy::too_many_arguments)]
fn plan(
    input: &MainTransparentPassInput,
    covers: &Covers,
    bounds: &Bounds,
    variant: usize,
    pipelines: &PipelineCache,
    variants: &mut Variants,
    allow_decals: bool,
    allow_samples: bool,
) -> Result<(Vec<Span>, Counts, Option<usize>), &'static str> {
    let instances = input.world.get_resource::<RenderMaterialInstances>().ok_or("instances")?;
    let prepared = input
        .world
        .get_resource::<ErasedRenderAssets<PreparedMaterial>>().ok_or("prepared assets")?;
    let allocators = input.world.get_resource::<MaterialBindGroupAllocators>().ok_or("allocators")?;
    let decal_draw = if allow_decals {
        input
            .world
            .get_resource::<DrawFunctions<Transparent3d>>()
            .and_then(|functions| functions.read().get_id::<DrawMaterial>())
    } else {
        None
    };
    let items = &input.phase.items;
    let active = |item: &Transparent3d| {
        covers
            .materials
            .get(&item.main_entity())
            .copied()
            .filter(|cover| cover.kind != Kind::Decal || allow_decals)
    };
    for (_, item) in items.iter() {
        if let Some(cover) = active(item) {
            if !instances
                .instances
                .get(&item.main_entity())
                .is_some_and(|instance| instance.asset_id == cover.asset)
            {
                return Err("extracted material identity");
            }
            if cover.kind == Kind::Decal && decal_draw != Some(item.draw_function) {
                return Err("decal draw function differs");
            }
        }
    }
    // A direct draw ends at every mesh change. Keep the indirect batch set
    // as the unit for size, ordering and lane selection. A small lens inside
    // a large assembly must not fall through to linear blending on its own.
    #[cfg(target_os = "macos")]
    let replay_key = {
        use bevy::render::{
            mesh::allocator::MeshAllocator, render_phase::PhaseItemExtraIndex, view::NoIndirectDrawing,
        };
        let meshes = input.world.get_resource::<bevy::pbr::RenderMeshInstances>();
        let allocator = input.world.get_resource::<MeshAllocator>();
        let direct = input.world.get::<NoIndirectDrawing>(input.view_entity).is_some();
        move |item: &Transparent3d| {
            if !direct || !matches!(item.extra_index, PhaseItemExtraIndex::None) {
                return None;
            }
            let mesh = meshes?.render_mesh_queue_data(item.main_entity())?;
            if !mesh.should_batch() {
                return None;
            }
            let slabs = allocator?.mesh_slabs(&mesh.mesh_asset_id())?;
            // Match Bevy 0.19's BatchSetMeta and MeshBatchSetCompareData.
            // Within one set only the mesh ID can split a direct draw.
            Some((
                item.pipeline,
                item.draw_function,
                mesh.material_bindings_index().group,
                mesh.lightmap_slab_index(),
                slabs,
            ))
        }
    };
    let mut spans = Vec::new();
    let mut start = 0;
    let mut counts = Counts::default();
    let (mut hoisted, mut small) = (0, 0);
    let mut have_cover = false;
    let mut first_pane = None;
    let mut item_rects = Vec::new();
    while start < items.len() {
        let (_, leader) = items.get_index(start).ok_or("phase index")?;
        let count = leader.batch_range.len();
        let end = start + count.max(1);
        let mut kind = active(leader).map(|cover| cover.kind);
        #[cfg(target_os = "macos")]
        let end = if kind.is_some() && count > 0 && let Some(key) = replay_key(leader) {
            cover_set_end(end, key, |index| {
                let (_, next) = items.get_index(index)?;
                if active(next).map(|cover| cover.kind) != kind {
                    return None;
                }
                Some((replay_key(next)?, next.batch_range.len()))
            })
        } else {
            end
        };
        if end > items.len() || (kind.is_some() && count == 0) {
            return Err("invalid stock batch length");
        }
        let batch = items.get_range(start..end).ok_or("phase range")?;
        // The CPU batcher can leave a one-instance range on followers.
        // The stock renderer advances by the leader's count in both cases.
        for (_, item) in batch.iter().skip(1) {
            if active(item).map(|cover| cover.kind) != kind {
                return Err("mixed batch membership");
            }
        }
        if count > 0 {
            pipelines.get_render_pipeline(leader.pipeline).ok_or("stock pipeline pending or failed")?;
        }
        // Stock rectangles only block a later cover from joining an earlier
        // one. Nothing can move ahead of the leading stock span. Still
        // project every candidate cover before testing the small-cover rule.
        item_rects.clear();
        if (kind.is_some() || have_cover) && (bounds.merge || bounds.small > 0) {
            item_rects.extend(batch.iter().map(|(_, item)| bounds.rect(item.main_entity())));
        }
        let rect = item_rects.iter().fold(IRect::EMPTY, |rect, r| join(rect, *r));
        // A cover only a few pixels across (a distant car) looks the same blended linearly;
        // the encoded replay would cost a span of full passes for it.
        if kind.is_some() && bounds.small > 0 && !item_rects.is_empty()
            && rect.width() < bounds.small && rect.height() < bounds.small
        {
            kind = None;
            small += 1;
        }
        if let Some(kind) = kind {
            have_cover = true;
            let id = get_encoded_pipeline(pipelines, variants, leader.pipeline, kind, 1)?;
            let decal = kind == Kind::Decal;
            let lens = kind == Kind::Optics
                && batch.iter().all(|(_, item)| active(item).is_some_and(|cover| !cover.window))
                && pipelines.get_render_pipeline_descriptor(leader.pipeline)
                    .vertex.shader_defs.iter().any(|def|
                        matches!(def, ShaderDefVal::Bool(name, true) if name == "GRID_LAMP_SAVED_BASIS"));
            let pair = if allow_samples && (decal || lens) {
                get_encoded_pipeline(pipelines, variants, leader.pipeline, kind, 2).ok()
            } else {
                None
            };
            let mut target = Span::cover_target(&spans, rect, bounds.merge, decal, pair.is_some());
            if kind == Kind::Windscreen {
                target = pane_target(target, first_pane);
                first_pane = first_pane.or(Some(spans.len()));
            }
            hoisted += usize::from(target.is_some_and(|index| index + 1 != spans.len()));
            let index = target.unwrap_or_else(|| {
                spans.push(Span::Cover {
                    decal,
                    centre: SortedRenderPhase::default(),
                    lanes: pair.map(|_| SortedRenderPhase::default()),
                    rects: Vec::new(),
                });
                spans.len() - 1
            });
            let Some(Span::Cover { centre, lanes, rects, .. }) = spans.get_mut(index) else {
                unreachable!()
            };
            rects.push(rect);
            for (_, item) in batch.iter() {
                let Cover { asset, window, .. } = active(item).ok_or("cover not active")?;
                counts.windows += usize::from(window);
                match kind {
                    Kind::Optics => counts.optics += 1,
                    Kind::Decal => counts.decals += 1,
                    Kind::Windscreen => counts.windscreens += 1,
                }
                let material = prepared.get(asset).ok_or("cover asset pending")?;
                let allocator = allocators.get(&asset.type_id()).ok_or("cover allocator")?;
                allocator.get(material.binding.group).and_then(|entry| entry.bind_group()).ok_or("cover bind group pending")?;
                if item.pipeline != leader.pipeline {
                    return Err("mixed cover pipelines");
                }
                let with_pipeline = |pipeline| Transparent3d {
                    sorting_info: item.sorting_info,
                    distance: item.distance,
                    pipeline,
                    entity: item.entity,
                    draw_function: item.draw_function,
                    batch_range: item.batch_range.clone(),
                    extra_index: item.extra_index.clone(),
                    indexed: item.indexed,
                };
                centre.add_retained(with_pipeline(id));
                if let (Some(phase), Some(paired)) = (lanes.as_mut(), pair) {
                    phase.add_retained(with_pipeline(paired));
                }
            }
        } else if let Some(Span::Stock { ranges, rects }) = spans.last_mut() {
            match ranges.last_mut() {
                Some(last) if last.end == start => last.end = end,
                _ => ranges.push(start..end),
            }
            rects.extend_from_slice(&item_rects);
        } else {
            spans.push(Span::Stock {
                ranges: std::iter::once(start..end).collect(),
                rects: std::mem::take(&mut item_rects),
            });
        }
        start = end;
    }
    if bounds.merge {
        let entities = items.iter().map(|(_, item)| item.main_entity()).collect();
        *covers.wanted.lock().unwrap_or_else(|e| e.into_inner()) = entities;
    }
    let cover_spans = spans.iter().filter(|span| matches!(span, Span::Cover { .. })).count();
    let paired_decals =
        spans.iter().filter(|span| matches!(span, Span::Cover { decal: true, lanes: Some(_), .. })).count();
    span_stats(variant, cover_spans, spans.len() - cover_spans, hoisted, small, paired_decals);
    (counts.optics + counts.decals + counts.windscreens != 0)
        .then_some((spans, counts, first_pane))
        .ok_or("no visible cover")
}

/// `GRID_LAMP_DIRECT_DEPTH=0` keeps the per-span scene depth copy off macOS.
#[cfg(not(target_os = "macos"))]
fn direct_depth() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = crate::dev::var("GRID_LAMP_DIRECT_DEPTH").as_deref() != Ok("0");
        println!("lamp_direct_depth version=1 allowed={on}");
        on
    })
}

/// The seeds write every span target inside their transfer area, and nothing
/// reads outside it, so the targets are loaded rather than cleared in every
/// span (Milan 1440p: about 13 spans a frame). `GRID_LAMP_SPAN_CLEARS=1`
/// clears them again, as the reference.
fn lane_clears() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = crate::dev::var("GRID_LAMP_SPAN_CLEARS").as_deref() == Ok("1");
        println!("lamp_span_clears version=1 clears={on}");
        on
    })
}

// A Load following Discard forces wgpu to initialize the whole target
// before the pass. On Apple silicon keep discarded outputs in tile memory
// and leave the reusable centre colour and mask untouched.
fn transient_lanes() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = cfg!(all(target_os = "macos", target_arch = "aarch64"))
            && crate::dev::var("GRID_METAL_LAMP_TRANSIENT").as_deref() != Ok("0");
        println!("lamp_transient_lanes version=1 on={on}");
        on
    })
}

fn attachment(view: &TextureView, clear: bool) -> RenderPassColorAttachment<'_> {
    RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: Operations {
            load: if clear {
                LoadOp::Clear(LinearRgba::BLACK.into())
            } else {
                LoadOp::Load
            },
            store: StoreOp::Store,
        },
    }
}

// Only seed and resolve sample the entire attachment. Both must use
// exactly the same conservative union. Geometry, masks, clears and the
// centre depth writes keep their original coverage and order.
fn transfer_rect(rects: &[IRect], full: IRect) -> Option<IRect> {
    let area = rects.iter().copied().fold(IRect::EMPTY, join).intersect(full);
    (!area.is_empty() && area != full).then_some(area)
}

// The opaque backing is read only by the seeds of sampled cover spans, each
// inside its own transfer rectangle. Their union bounds every texel read;
// one full-target span (no rectangle) makes the whole backing live.
fn backing_rect(spans: &[Span], full: IRect) -> Option<IRect> {
    let mut area = IRect::EMPTY;
    for span in spans {
        if let Span::Cover { rects, lanes: Some(_), .. } = span {
            area = join(area, transfer_rect(rects, full)?);
        }
    }
    (!area.is_empty()).then_some(area)
}

fn metal_optical_batch() -> bool {
    #[cfg(target_os = "macos")]
    {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ENABLED.get_or_init(|| crate::dev::var("GRID_METAL_OPTICAL_BATCH").as_deref() != Ok("0"))
    }
    #[cfg(not(target_os = "macos"))]
    false
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum TransferArea {
    Full,
    One(IRect),
    Pair(IRect, IRect),
}

// Count the two-sample scratch footprint once per sampled cover span.
// These are geometric pixel counts before MSAA, never measured traffic.
#[derive(Default)]
struct LaneAreas {
    groups: u64,
    full: u64,
    pairs: u64,
    target_px: i64,
    bounds_px: i64,
    transfer_px: i64,
}

impl LaneAreas {
    fn record(&mut self, area: TransferArea, target: IRect) {
        let pixels = |r: IRect| i64::from(r.width()) * i64::from(r.height());
        let (bounds, transfer) = match area {
            TransferArea::Full => {
                self.full += 1;
                (target, pixels(target))
            }
            TransferArea::One(r) => (r, pixels(r)),
            TransferArea::Pair(a, b) => {
                self.pairs += 1;
                (join(a, b), pixels(a) + pixels(b))
            }
        };
        self.groups += 1;
        self.target_px += pixels(target);
        self.bounds_px += pixels(bounds);
        self.transfer_px += transfer;
    }
}

// A single union can include a wide gap between two cars. Use two
// non-overlapping scissors only if they save at least a 128x128 block.
// The seed and resolve must cover exactly the same pixels.
fn transfer_area(rects: &[IRect], full: IRect, split: bool) -> TransferArea {
    let Some(area) = transfer_rect(rects, full) else { return TransferArea::Full };
    if !split || rects.len() < 2 {
        return TransferArea::One(area);
    }
    let mut left = IRect::EMPTY;
    let mut right = IRect::EMPTY;
    for r in rects {
        let r = r.intersect(full);
        if !r.is_empty() {
            let group = if r.center().x < area.center().x { &mut left } else { &mut right };
            *group = join(*group, r);
        }
    }
    let pixels = |r: IRect| i64::from(r.width()) * i64::from(r.height());
    if !left.is_empty() && !right.is_empty() && left.max.x <= right.min.x
        && pixels(left) + pixels(right) + 16_384 < pixels(area)
    {
        TransferArea::Pair(left, right)
    } else {
        TransferArea::One(area)
    }
}

fn draw_transfer(pass: &mut bevy::render::render_phase::TrackedRenderPass, rect: TransferArea) {
    let mut draw = |r: IRect| {
        pass.set_scissor_rect(r.min.x as u32, r.min.y as u32, r.width() as u32, r.height() as u32);
        pass.draw(0..3, 0..1);
    };
    match rect {
        TransferArea::Full => pass.draw(0..3, 0..1),
        TransferArea::One(r) => draw(r),
        TransferArea::Pair(left, right) => {
            draw(left);
            draw(right);
        }
    }
}

// A fused seed shares the pass with ordered draws. Only the transfer
// uses the projected rectangle. Restore the full target for the geometry.
fn draw_seed(
    pass: &mut bevy::render::render_phase::TrackedRenderPass,
    rect: TransferArea,
    extent: Extent3d,
) {
    draw_transfer(pass, rect);
    if rect != TransferArea::Full {
        pass.set_scissor_rect(0, 0, extent.width, extent.height);
    }
}

fn transfer(
    ctx: &mut RenderContext,
    label: &'static str,
    pipeline: &RenderPipeline,
    bind_group: &BindGroup,
    target: RenderPassColorAttachment<'_>,
    rect: TransferArea,
) {
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(target)],
        ..default()
    });
    pass.set_render_pipeline(pipeline);
    pass.set_bind_group(0, bind_group, &[]);
    draw_transfer(&mut pass, rect);
}

fn scratch_texture(
    device: &RenderDevice,
    extent: Extent3d,
    label: &'static str,
    format: TextureFormat,
    samples: u32,
    usage: TextureUsages,
) -> Texture {
    device.create_texture(&TextureDescriptor {
        label: Some(label),
        size: extent,
        mip_level_count: 1,
        sample_count: samples,
        dimension: TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn sample_scratch(device: &RenderDevice, extent: Extent3d) -> SampleScratch {
    let depth_copy = scratch_texture(
        device, extent, "lamp centre depth snapshot", DEPTH, 1,
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
    );
    let view = |label, format| scratch_texture(device, extent, label, format, 2, USAGE)
        .create_view(&TextureViewDescriptor::default());
    let tile = |label, format, samples| {
        scratch_texture(
            device, extent, label, format, samples,
            TextureUsages::RENDER_ATTACHMENT | TextureUsages::TRANSIENT,
        ).create_view(&TextureViewDescriptor::default())
    };
    SampleScratch {
        depth_source: depth_copy.create_view(&TextureViewDescriptor::default()),
        depth_copy,
        depth_lanes: if transient_lanes() {
            tile("lamp depth lanes", DEPTH, 2)
        } else {
            view("lamp depth lanes", DEPTH)
        },
        centre_discard: transient_lanes().then(|| [
            tile("lamp centre discard colour", CODE, 1),
            tile("lamp centre discard mask", MASK, 1),
        ]),
        code: view("lamp RGB10A2 lanes", CODE),
        mask: view("lamp touched lanes", MASK),
    }
}

fn replay(input: MainTransparentPassInput, ctx: &mut RenderContext) -> bool {
    fn report_once(reason: &'static str) {
        static REASONS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
        if let Ok(mut seen) = REASONS.lock()
            && !seen.contains(&reason)
        {
            seen.push(reason);
            println!("lamp_replay_trace fallback={reason}");
        }
    }

    let typed = || -> Option<_> {
        let transfer = input.world.get_resource::<Transfer>().or_else(|| {
            report_once("transfer missing");
            None
        })?;
        let covers = input.world.get_resource::<Covers>()?;
        let view = input.extracted_view.retained_view_entity;
        let main = input.target.main_texture();
        let extent = main.size();
        if covers.viewer != Some(view.main_entity.id())
            || view.subview_index != 0
            || input.camera.viewport.is_some()
            || transfer.failed.load(Ordering::Relaxed)
            || !matches!(
                input.camera.compositing_space,
                None | Some(CompositingSpace::Linear)
            )
            || input.target.sampled_main_texture().is_some()
            || main.sample_count() != 1
            || main.format() != MAIN
            || !main.usage().contains(USAGE)
            || main.dimension() != TextureDimension::D2
            || input.camera.physical_target_size != Some(UVec2::new(extent.width, extent.height))
            || input.depth.texture.sample_count() != 1
            || input.depth.texture.size() != extent
            || input.depth.texture.format() != TextureFormat::Depth32Float
            || !input
                .depth
                .texture
                .usage()
                .contains(TextureUsages::RENDER_ATTACHMENT)
            || extent.depth_or_array_layers != 1
            || extent.width == 0
            || extent.height == 0
        {
            if extent.width > 512 {
                report_once("view attachment requirements");
                static DETAILS: std::sync::Once = std::sync::Once::new();
                DETAILS.call_once(|| println!(
                    "lamp_replay_trace view main={:?} current={:?} subview={} viewport={:?} extent={extent:?} target={:?} format={:?} usage={:?} compositing={:?} samples={} msaa_texture={} depth={:?}/{:?}/{}",
                    covers.viewer, view.main_entity, view.subview_index, input.camera.viewport,
                    input.camera.physical_target_size, main.format(), main.usage(),
                    input.camera.compositing_space, main.sample_count(), input.target.sampled_main_texture().is_some(),
                    input.depth.texture.size(), input.depth.texture.format(), input.depth.texture.sample_count(),
                ));
            }
            return None;
        }
        Some((
            transfer,
            input.world.get_resource::<PipelineCache>()?,
            covers,
            extent,
        ))
    };
    let Some((gpu, pipelines, covers, extent)) = typed() else {
        return false;
    };
    let Some(seed) = pipelines.get_render_pipeline(gpu.seed) else {
        report_once("seed pending or failed");
        return false;
    };
    let Some(merge) = pipelines.get_render_pipeline(gpu.merge) else {
        report_once("merge pending or failed");
        return false;
    };
    let Ok(mut state) = gpu.state.lock() else {
        return false;
    };
    let sample_passes = gpu.samples.as_ref().and_then(|sample| {
        if !input.depth.texture.usage().contains(TextureUsages::COPY_SRC) {
            return None;
        }
        Some((sample, pipelines.get_render_pipeline(sample.seed)?, pipelines.get_render_pipeline(sample.merge)?))
    });
    let allow_decals = covers.decals
        && input
            .world
            .get::<MainPassZeroAlphaMaterial>(input.view_entity)
            .is_some()
        && input.world.get::<DeferredPrepass>(input.view_entity).is_none()
        && input.world.get::<TemporalJitter>(input.view_entity).is_none();
    if covers.decals && !allow_decals {
        report_once("decals require non-jittered forward native main");
    }
    let view = input.extracted_view;
    let bounds = Bounds {
        covers,
        clip_from_world: view
            .clip_from_world
            .unwrap_or_else(|| view.clip_from_view * view.world_from_view.to_matrix().inverse()),
        size: Vec2::new(extent.width as f32, extent.height as f32),
        full: IRect::new(0, 0, extent.width as i32, extent.height as i32),
        merge: false,
        small: 0,
    };
    let variant = span_variant();
    let _timer = ReplayTimer(variant, std::time::Instant::now());
    let bounds = if variant == 0 || tuning().ab_backing {
        let tuning = tuning();
        Bounds {
            merge: tuning.merge,
            small: (tuning.small_px * extent.height as f32 / 800.0).round() as i32,
            ..bounds
        }
    } else {
        bounds
    };
    let planned = plan(&input, covers, &bounds, variant, pipelines, &mut state.variants, allow_decals, sample_passes.is_some())
        .or_else(|reason| {
            // Until the decal arm is ready, keep the existing optics replay
            // where the same sorted phase is safe with stock decals.
            if allow_decals && (covers.optics || covers.windscreens) {
                report_once(reason);
                plan(&input, covers, &bounds, variant, pipelines, &mut state.variants, false, sample_passes.is_some())
            } else {
                Err(reason)
            }
        });
    let (mut spans, counts, first_pane) = match planned {
        Ok(spans) => spans,
        Err(reason) => {
            report_once(reason);
            return false;
        }
    };
    let has_lanes = spans.iter().any(|span| matches!(span, Span::Cover { lanes: Some(_), .. }));
    if state
        .scratch
        .as_ref()
        .is_none_or(|scratch| scratch.extent != extent || (has_lanes && scratch.samples.is_none()))
    {
        let device = ctx.render_device();
        let texture = |label, format| scratch_texture(device, extent, label, format, 1, USAGE)
            .create_view(&TextureViewDescriptor::default());
        state.scratch = Some(Scratch {
            extent,
            code: texture("lamp RGB10A2", CODE),
            mask: texture("lamp touch mask", MASK),
            samples: has_lanes.then(|| sample_scratch(device, extent)),
        });
    }
    let Cache { scratch, backing: backing_state, variants } = &mut *state;
    let scratch = scratch.as_ref().expect("complete scratch allocation");
    let seed_group = ctx.render_device().create_bind_group(
        "lamp seed",
        &pipelines.get_bind_group_layout(&gpu.seed_layout),
        &BindGroupEntries::sequential((input.target.main_texture_view(),)),
    );
    let merge_group = ctx.render_device().create_bind_group(
        "lamp merge",
        &pipelines.get_bind_group_layout(&gpu.merge_layout),
        &BindGroupEntries::sequential((&scratch.code, &scratch.mask)),
    );
    #[cfg(target_os = "macos")]
    let direct = {
        // The lane pass uses its own depth attachment. On scaled Metal
        // views the scene depth is read-only here, with no opaque backing.
        metal_optical_batch()
            && crate::spatial::uses_scene_sample(input.world, input.view_entity)
            && input.depth.texture.usage().contains(TextureUsages::TEXTURE_BINDING)
    };
    // Elsewhere the lane seeds read the scene depth directly whenever it can be
    // sampled: the lane pass has its own depth attachment, so the scene depth
    // holds exactly what the per-span snapshot copy would (issue 102, desktop
    // matrix F1877: about 13 full-screen depth copies a frame on Milan).
    // `GRID_LAMP_DIRECT_DEPTH=0` keeps the copy.
    #[cfg(not(target_os = "macos"))]
    let direct = direct_depth()
        && input.depth.texture.usage().contains(TextureUsages::TEXTURE_BINDING)
        && input.depth.texture.sample_count() == 1
        && input.depth.texture.format() == DEPTH;
    if direct {
        static FIRST: std::sync::Once = std::sync::Once::new();
        FIRST.call_once(|| println!("lamp_direct_depth active=true"));
    }
    let sample_bindings = if has_lanes {
        let (sample, seed, merge) = sample_passes.expect("prepared lane pipelines");
        let target = scratch.samples.as_ref().expect("prepared lane targets");
        let depth_source = if direct { input.depth.view() } else { &target.depth_source };
        let seed_group = ctx.render_device().create_bind_group(
            "lamp sample seed",
            &pipelines.get_bind_group_layout(&sample.seed_layout),
            &BindGroupEntries::sequential((input.target.main_texture_view(), depth_source)),
        );
        let merge_group = ctx.render_device().create_bind_group(
            "lamp sample resolve",
            &pipelines.get_bind_group_layout(&sample.merge_layout),
            &BindGroupEntries::sequential((&target.code, &target.mask)),
        );
        Some((target, seed, merge, seed_group, merge_group))
    } else {
        None
    };

    // Reuse the bounds already validated for span merging (without them a
    // span has no rectangles and keeps full transfers). Every cover span,
    // decal spans included, is clipped to the union of its items' projected
    // bounds plus RECT_MARGIN: its geometry (with any viewport offset) must
    // stay inside that union, so transfers outside it change nothing.
    let clip = tuning().scissor && bounds.merge;
    if clip && tuning().markings {
        covers.markings.tighten(&mut spans, &bounds);
    }
    let backing_rect = if clip && tuning().backing_scissor { backing_rect(&spans, bounds.full) } else { None };
    let mut backing = sample_passes.zip(sample_bindings.as_ref())
        .filter(|_| variant == 0 || !tuning().ab_backing)
        .and_then(|((sample, _, _), (targets, ..))| {
            if input.world.get::<DeferredPrepass>(input.view_entity).is_some()
                || input.world.get::<TemporalJitter>(input.view_entity).is_some()
            {
                return None;
            }
            // Retain the optical cover and decal passes. For scaled MetalFX
            // views reuse scene colour instead of replaying opaque geometry.
            #[cfg(target_os = "macos")]
            if crate::spatial::uses_scene_sample(input.world, input.view_entity) {
                return None;
            }
            let depth = if direct { input.depth.view() } else { &targets.depth_source };
            opaque_backing::prepare(backing_state, &input, sample.backing.as_ref()?, pipelines,
                                    ctx.render_device(), extent, depth, &spans, backing_rect)
        });
    // GPU spans for `GRID_GPU_PASSES=1` (`gpu_passes`); no recorder otherwise.
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    // Keep the remaining replay in GPU order but finish separately from
    // the view. The 1x layer can already be ready from the earlier pass.
    let overlap = crate::frame_split::overlap_view_encoding();
    let split = backing.is_some() && tuning().split && ctx.split_view_encoder_with_overlap(overlap);
    let shared = backing.as_ref().is_some_and(|p| p.shared);
    let name = if tuning().centre_ab && shared { "lamp_backing_shared" } else { "lamp_backing_opaque" };
    let timed = diagnostics.time_span(ctx.command_encoder(), name);
    if let Some(prepared) = &backing
        && let Err(error) = prepared.draw_opaque(&input, ctx)
    {
        warn!("lamp opaque backing replay failed: {error:?}");
        backing = None;
    }
    timed.end(ctx.command_encoder());
    if shared && backing.is_some() {
        static FIRST: std::sync::Once = std::sync::Once::new();
        FIRST.call_once(|| println!("lamp_backing_centre shared=true samples=1"));
    }
    if backing.as_ref().is_some_and(|p| p.shared_pair) {
        static FIRST: std::sync::Once = std::sync::Once::new();
        FIRST.call_once(|| println!("lamp_backing_pair shared=true samples=2"));
    }
    if split && ctx.split_view_encoder_with_overlap(overlap) {
        static FIRST: std::sync::Once = std::sync::Once::new();
        FIRST.call_once(|| println!("lamp_backing_split active=true"));
    }
    if backing.is_some() {
        fallback(Fallback::BackingFrames);
        if backing_rect.is_none() {
            fallback(Fallback::BackingFull);
        }
    }
    if backing.is_some() && backing_rect.is_some() {
        static FIRST: std::sync::Once = std::sync::Once::new();
        FIRST.call_once(|| println!("lamp_backing_scissor active=true"));
    }

    // The full set of views uses the single union. Only split and fuse on
    // scaled Metal views without an independent opaque replay.
    #[cfg(target_os = "macos")]
    let batch_scaled = clip && backing.is_none() && metal_optical_batch()
        && crate::spatial::uses_scene_sample(input.world, input.view_entity);
    #[cfg(not(target_os = "macos"))]
    let batch_scaled = false;
    // Commit point for the main attachments; the backing only writes scratch.
    let mut paired_decals = 0;
    static TRACE_AREAS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let mut areas = TRACE_AREAS
        .get_or_init(|| crate::dev::var("GRID_LAMP_AREAS").as_deref() == Ok("1"))
        .then(LaneAreas::default);
    // The sample replay and postprocessing otherwise finish in one long
    // tail. Split only between complete spans, after any history writes.
    let split_replay = split && overlap && spans.len() >= 2;
    let midpoint = spans.len() / 2;
    // Keep the original span number when a cover consumes the following stock
    // span. Its GPU measurement then includes both draws in the same pass.
    let mut pending = spans.into_iter().enumerate().peekable();
    while let Some((index, span)) = pending.next() {
        if split_replay && index == midpoint {
            ctx.split_view_encoder_with_overlap(true);
        }
        if first_pane == Some(index) {
            // The panes write depth and tint what lies behind them, so the
            // tyre smoke outside has to be in the scene before the first one.
            crate::smoke_boundary::draw_before_panes(input.world, input.view_entity, ctx);
        }
        let kind = if matches!(span, Span::Stock { .. }) { "stock" } else { "cover" };
        let name: std::borrow::Cow<'static, str> =
            if diagnostics.is_some() { format!("lamp_{kind}{index:02}").into() } else { kind.into() };
        let timed = diagnostics.time_span(ctx.command_encoder(), name);
        let result = match span {
            Span::Stock { ranges, .. } => {
                let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
                    label: Some("lamp replay stock span"),
                    color_attachments: &[Some(input.target.get_color_attachment())],
                    depth_stencil_attachment: Some(input.depth.get_attachment(StoreOp::Store)),
                    ..default()
                });
                let result = ranges.iter().try_for_each(|range| {
                    input.phase.render_range(&mut pass, input.world, input.view_entity, range.clone())
                });
                drop(pass);
                if let Some(prepared) = &backing
                    && let Err(error) = prepared.draw_paint(&input, ctx, &ranges)
                {
                    warn!("lamp opaque vehicle finish replay failed: {error:?}");
                    backing = None;
                }
                result
            }
            Span::Cover { mut centre, lanes, rects, decal } => {
                let rect = if clip {
                    transfer_area(&rects, bounds.full, batch_scaled)
                } else {
                    TransferArea::Full
                };
                if rect != TransferArea::Full {
                    static FIRST: std::sync::Once = std::sync::Once::new();
                    FIRST.call_once(|| println!("lamp_scissor active=true"));
                }
                // Recheck at the span boundary: a previous paint replay may
                // have invalidated the independent opaque depth samples.
                let sampled = lanes.as_ref().zip(sample_bindings.as_ref())
                    .filter(|_| !decal || backing.is_some());
                if let Some((phase, (targets, seed, _, bindings, _))) = sampled {
                    if let Some(stats) = &mut areas {
                        stats.record(rect, bounds.full);
                    }
                    if !direct {
                        let mut source = input.depth.texture.as_image_copy();
                        source.aspect = TextureAspect::DepthOnly;
                        let mut destination = targets.depth_copy.as_image_copy();
                        destination.aspect = TextureAspect::DepthOnly;
                        ctx.command_encoder().copy_texture_to_texture(source, destination, extent);
                    }
                    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
                        label: Some("lamp ordered cover lanes"),
                        color_attachments: &[
                            Some(attachment(&targets.code, lane_clears())),
                            Some(attachment(&targets.mask, lane_clears())),
                        ],
                        depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                            view: &targets.depth_lanes,
                            depth_ops: Some(Operations {
                                load: if lane_clears() || transient_lanes() { LoadOp::Clear(0.0) } else { LoadOp::Load },
                                store: StoreOp::Discard,
                            }),
                            stencil_ops: None,
                        }),
                        ..default()
                    });
                    if let Some(prepared) = &backing {
                        pass.set_render_pipeline(prepared.seed);
                        pass.set_bind_group(0, &prepared.seed_group, &[]);
                        if !gpu.backing_reported.swap(true, Ordering::Relaxed) {
                            println!("lamp_opaque_backing samples=2 independent_depth=true centre_verified_in_shader=true");
                        }
                    } else {
                        pass.set_render_pipeline(seed);
                        pass.set_bind_group(0, bindings, &[]);
                    }
                    draw_seed(&mut pass, rect, extent);
                    // Seed the entire backing at its native coordinates.
                    // Only the marking geometry uses the translated viewport.
                    if decal {
                        paired_decals += phase.items.len();
                        pass.set_viewport(0.5, 0.5, extent.width as f32, extent.height as f32, 0.0, 1.0);
                    }
                    if let Err(error) = phase.render(&mut pass, input.world, input.view_entity) {
                        gpu.failed.store(true, Ordering::Relaxed);
                        error!("lamp sample lane replay failed: {error:?}");
                        return true;
                    }
                }
                let fused = if sampled.is_some() {
                    gpu.samples.as_ref().and_then(|sample| sample.fused)
                } else {
                    gpu.fused
                };
                let combined = fused.filter(|_| batch_scaled)
                    .and_then(|id| pipelines.get_render_pipeline(id));
                let depth_first = combined.is_some() && sampled.is_some() && !decal
                    && prepare_centre_depth(&mut centre, pipelines, variants);
                let result = if depth_first || (decal && sampled.is_some()) {
                    // Replay lens depth in the resolve below. Sampled decals
                    // write no depth and must not be blended a second time.
                    Ok(())
                } else {
                    // With sample lanes the resolve reads their colour and mask.
                    // The centre pass contributes only depth in that case.
                    let discard = sampled.and_then(|(_, (targets, ..))| targets.centre_discard.as_ref());
                    let (mut code, mut mask) = match discard {
                        Some([code, mask]) => (attachment(code, true), attachment(mask, true)),
                        None => (attachment(&scratch.code, lane_clears()), attachment(&scratch.mask, lane_clears())),
                    };
                    if sampled.is_some() {
                        code.ops.store = StoreOp::Discard;
                        mask.ops.store = StoreOp::Discard;
                    }
                    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
                        label: Some("lamp encoded cover span"),
                        color_attachments: &[Some(code), Some(mask)],
                        depth_stencil_attachment: Some(input.depth.get_attachment(StoreOp::Store)),
                        ..default()
                    });
                    if sampled.is_none() {
                        pass.set_render_pipeline(seed);
                        pass.set_bind_group(0, &seed_group, &[]);
                        draw_seed(&mut pass, rect, extent);
                    }
                    // Keep the existing centre depth for subsequent stock spans.
                    centre.render(&mut pass, input.world, input.view_entity)
                };
                if result.is_ok() {
                    let (label, pipeline, bindings) =
                        if let Some((_, (_, _, pipeline, _, bindings))) = sampled {
                            if !decal && !gpu.samples_reported.swap(true, Ordering::Relaxed) {
                                println!("lamp_cover_samples main_view=true samples=2 packed_resolve=true");
                            }
                            ("lamp resolve cover lanes", *pipeline, bindings)
                        } else {
                            ("lamp merge decoded", merge, &merge_group)
                        };
                    // Resolve only writes colour. With no backing replay between the
                    // two draws, keep the target open for the adjacent stock range.
                    let adjacent = match pending.peek() {
                        Some((_, Span::Stock { ranges, .. })) => Some(ranges),
                        _ => None,
                    };
                    if let Some(combined) = combined
                        && (depth_first || adjacent.is_some())
                    {
                        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
                            label: Some("lamp resolve and adjacent transparent draws"),
                            color_attachments: &[Some(input.target.get_color_attachment())],
                            depth_stencil_attachment: Some(input.depth.get_attachment(StoreOp::Store)),
                            ..default()
                        });
                        if depth_first
                            && let Err(error) = centre.render(&mut pass, input.world, input.view_entity)
                        {
                            drop(pass);
                            timed.end(ctx.command_encoder());
                            gpu.failed.store(true, Ordering::Relaxed);
                            error!("lamp centre depth replay failed: {error:?}");
                            return true;
                        }
                        pass.set_render_pipeline(combined);
                        pass.set_bind_group(0, bindings, &[]);
                        draw_seed(&mut pass, rect, extent);
                        for range in adjacent.into_iter().flatten() {
                            if let Err(error) = input.phase.render_range(
                                &mut pass, input.world, input.view_entity, range.clone(),
                            ) {
                                drop(pass);
                                timed.end(ctx.command_encoder());
                                gpu.failed.store(true, Ordering::Relaxed);
                                error!("combined lamp resolve and stock replay failed: {error:?}");
                                return true;
                            }
                        }
                        drop(pass);
                        if adjacent.is_some() { pending.next(); }
                    } else {
                        transfer(ctx, label, pipeline, bindings, input.target.get_color_attachment(), rect);
                    }
                    if let Some(prepared) = &backing
                        && sampled.is_some()
                    {
                        // This history covers all earlier sampled writes, including
                        // decals which happen to match the centre colour.
                        prepared.record_lens_writes(ctx, bindings, rect);
                    }
                }
                result
            }
        };
        timed.end(ctx.command_encoder());
        if let Err(error) = result {
            gpu.failed.store(true, Ordering::Relaxed);
            error!(
                "encoded lamp owner failed after recording began; frame invalid, subsequent frames linear: {error:?}"
            );
            return true;
        }
    }
    if split_replay {
        ctx.split_view_encoder_with_overlap(true);
    }
    if let Some(a) = areas {
        println!(
            "lamp_lane_areas variant={variant} groups={} full={} pairs={} target_px={} bounds_px={} transfer_px={}",
            a.groups, a.full, a.pairs, a.target_px, a.bounds_px, a.transfer_px
        );
    }
    if counts.optics != 0 && !gpu.reported.swap(true, Ordering::Relaxed) {
        println!("lamp_encoded_replay main_view=true samples=1 exact_rgb10a2=true");
    }
    if counts.windows != 0 && !gpu.windows_reported.swap(true, Ordering::Relaxed) {
        println!(
            "vehicle_window_replay main_view=true samples=1 encoded_depth_writes=true panes={}",
            counts.windows
        );
    }
    if counts.decals != 0
        && crate::dev::var("GRID_DIAGNOSTIC_TYPE2_STAGE_A").as_deref() == Ok("1")
        && let Some(frame) = input.world.get_resource::<bevy::diagnostic::FrameCount>()
    {
        println!("decal_encoded_frame frame={} depth_writes=false draws={} paired_items={paired_decals}", frame.0, counts.decals);
    }
    if counts.decals != 0 && !gpu.decals_reported.swap(true, Ordering::Relaxed) {
        println!(
            "decal_encoded_replay main_view=true rgb10a2=true depth_writes=false draws={} paired_items={paired_decals}",
            counts.decals
        );
    }
    if counts.windscreens != 0 && !gpu.windscreens_reported.swap(true, Ordering::Relaxed) {
        println!(
            "cockpit_windscreen main_view=true rgb10a2=true depth=greater depth_writes=true panes={}",
            counts.windscreens
        );
    }
    true
}

#[cfg(test)]
mod scissor_tests {
    use super::*;

    #[test]
    fn direct_draws_keep_small_lens_sections_with_their_neighbours() {
        // Two separate draws, the second with two instances. Treating
        // either draw alone as a small cover would change its blending.
        let draws = [(1, 1), (1, 2), (9, 1), (2, 1), (1, 1)];
        let end = cover_set_end(1, 1, |i| draws.get(i).copied());
        assert_eq!(end, 3);
        let boxes = [IRect::new(0, 0, 30, 25), IRect::new(40, 0, 68, 23), IRect::new(68, 0, 80, 24)];
        assert!(boxes.iter().all(|r| r.width() < 64));
        assert_eq!(boxes[..end].iter().copied().fold(IRect::EMPTY, join).width(), 80);
        assert_eq!(cover_set_end(1, 1, |_| Some((1, 0))), 1);
        assert_eq!(cover_set_end(1, 1, |_| None), 1);
    }

    #[test]
    fn sampled_lane_areas_distinguish_scratch_bounds_from_disjoint_scissors() {
        let target = IRect::new(0, 0, 100, 50);
        let a = IRect::new(10, 5, 20, 15);
        let b = IRect::new(60, 10, 80, 20);
        let mut stats = LaneAreas::default();
        stats.record(TransferArea::Full, target);
        stats.record(TransferArea::One(a), target);
        stats.record(TransferArea::Pair(a, b), target);
        assert_eq!((stats.groups, stats.full, stats.pairs), (3, 1, 1));
        assert_eq!(stats.target_px, 3 * 5000);
        assert_eq!(stats.bounds_px, 5000 + 100 + 70 * 15);
        assert_eq!(stats.transfer_px, 5000 + 100 + 100 + 200);
    }

    #[test]
    fn separated_transfers_keep_their_bounds_and_skip_the_gap() {
        let full = IRect::new(0, 0, 1512, 945);
        let a = IRect::new(-8, 201, 60, 350);
        let b = IRect::new(850, 300, 1031, 960);
        let rects = [b, IRect::EMPTY, a];
        assert_eq!(transfer_area(&rects, full, true),
                   TransferArea::Pair(a.intersect(full), b.intersect(full)));
        assert_eq!(transfer_area(&rects, full, false), TransferArea::One(join(a, b).intersect(full)));
        assert_eq!(transfer_area(&[a, full], full, true), TransferArea::Full);
        assert_eq!(transfer_area(&[], full, true), TransferArea::Full);
    }

    #[test]
    fn overlapping_or_nearby_transfers_stay_single() {
        let full = IRect::new(0, 0, 1512, 945);
        let a = IRect::new(30, 30, 500, 300);
        for b in [IRect::new(100, 100, 900, 600), IRect::new(520, 30, 720, 300)] {
            assert_eq!(transfer_area(&[a, b], full, true), TransferArea::One(join(a, b)));
        }
    }

    #[test]
    fn union_includes_separated_batches_and_clamps_to_odd_targets() {
        let full = IRect::new(0, 0, 1512, 945);
        let a = IRect::new(-8, 201, 60, 350);
        let b = IRect::new(850, 300, 1031, 960);
        assert_eq!(transfer_rect(&[a, IRect::EMPTY, b], full), Some(IRect::new(0, 201, 1031, 945)));
    }

    #[test]
    fn only_intervening_stock_can_block_a_cover_merge() {
        let left = IRect::new(0, 0, 12, 12);
        let right = IRect::new(48, 0, 60, 12);
        let stock = |rects| Span::Stock { ranges: Vec::new(), rects };
        for leading in [vec![right], Vec::new()] {
            let mut spans = vec![stock(leading)];
            let target = |s: &[Span]| Span::cover_target(s, right, true, false, false);
            assert_eq!(target(&spans), None);
            spans.push(Span::Cover { decal: false, centre: default(), lanes: None, rects: vec![left] });
            spans.push(stock(vec![left]));
            assert_eq!(target(&spans), Some(1));
            spans.push(stock(vec![right]));
            assert_eq!(target(&spans), None);
        }
    }

    #[test]
    fn first_frame_cover_bounds_follow_visibility_and_do_not_survive_a_hide() {
        use bevy::{ecs::system::RunSystemOnce, render::MainWorld};

        let mut main = MainWorld::default();
        main.init_resource::<Assets<Mesh>>();
        let transform = GlobalTransform::from_translation(Vec3::NEG_Z * 8.);
        let aabb = Aabb::from_min_max(-Vec3::ONE, Vec3::ONE);
        let spawn = |world: &mut World| {
            world.spawn((
                MeshMaterial3d::<DecalMaterial>::default(),
                Mesh3d::default(),
                transform,
                aabb,
                ViewVisibility::VISIBLE,
            )).id()
        };
        let car = spawn(&mut main);
        let unbounded = spawn(&mut main);
        main.entity_mut(unbounded).insert(NoFrustumCulling);
        let mut render = World::new();
        render.insert_resource(main);
        render.insert_resource(Covers { decals: true, ..default() });
        render.run_system_once(extract).unwrap();
        let bounds = &render.resource::<Covers>().bounds;
        assert_eq!(bounds.get(&MainEntity::from(car)), Some(&world_box(&transform, &aabb)));
        assert!(!bounds.contains_key(&MainEntity::from(unbounded)));

        render.resource_mut::<MainWorld>().entity_mut(car).insert(ViewVisibility::HIDDEN);
        render.run_system_once(extract).unwrap();
        assert!(render.resource::<Covers>().bounds.is_empty());
    }

    #[test]
    fn missing_box_or_box_behind_camera_covers_the_view_and_crossing_boxes_clip() {
        let entity = MainEntity::from(Entity::PLACEHOLDER);
        let mut covers = Covers::default();
        let full = IRect::new(0, 0, 1512, 945);
        let project = |covers: &Covers| Bounds {
            covers,
            clip_from_world: Mat4::perspective_rh(1.0, 1.6, 0.1, 100.0),
            size: Vec2::new(1512., 945.),
            full,
            merge: true,
            small: 0,
        }.rect(entity);
        assert_eq!(project(&covers), full);
        // Around the camera: clipped to the near plane, still the whole view.
        covers.bounds.insert(entity, (Vec3::splat(-1.), Vec3::ONE));
        assert_eq!(project(&covers), full);
        // Wholly behind the camera: no clipped point, the whole view.
        covers.bounds.insert(entity, (Vec3::new(-1., -1., 4.), Vec3::new(1., 1., 5.)));
        assert_eq!(project(&covers), full);
        // Reaching from right of the view to behind the camera: only the
        // right side, both with standard and with reverse infinite depth.
        covers.bounds.insert(entity, (Vec3::new(1., -0.5, -6.), Vec3::new(3., 0.5, 2.)));
        let side = project(&covers);
        assert!(side.min.x > 756 && side.max.x == full.max.x, "{side:?}");
        let reverse = Bounds {
            covers: &covers,
            clip_from_world: Mat4::perspective_infinite_reverse_rh(1.0, 1.6, 0.1),
            size: Vec2::new(1512., 945.),
            full,
            merge: true,
            small: 0,
        }
        .rect(entity);
        assert_eq!(reverse, side);
        covers.bounds.insert(entity, (Vec3::new(-1., -1., -5.), Vec3::new(1., 1., -4.)));
        let visible = project(&covers);
        assert!(visible.contains(IVec2::new(756, 472)));
        // All eight corners are in the depth slab. The nearest face fixes
        // both extrema, with outward rounding and the two-pixel margin.
        let dy = 0.5 * 945.0 / (4.0 * 0.5_f32.tan());
        assert_eq!(visible, IRect::new(
            (756.0 - dy).floor() as i32 - RECT_MARGIN,
            (472.5 - dy).floor() as i32 - RECT_MARGIN,
            (756.0 + dy).ceil() as i32 + RECT_MARGIN,
            (472.5 + dy).ceil() as i32 + RECT_MARGIN,
        ));
        assert_eq!(transfer_rect(&[visible], full), Some(visible));
    }

    #[test]
    fn unknown_or_empty_coverage_never_sets_a_zero_scissor() {
        let full = IRect::new(0, 0, 1512, 945);
        let a = IRect::new(20, 10, 80, 31);
        for rects in [&[][..], &[IRect::EMPTY], &[a, full], &[IRect::new(5, 946, 30, 980)]] {
            assert_eq!(transfer_rect(rects, full), None);
        }
        assert_eq!(transfer_rect(&[a], full), Some(a));
    }
}

#[cfg(test)]
mod seed_tests {
    use super::*;

    #[test]
    fn seed_clears_coverage_in_its_area_and_leaves_scene_depth() {
        let targets = seed_targets();
        let code = targets[0].as_ref().unwrap();
        let mask = targets[1].as_ref().unwrap();
        assert_eq!((code.format, code.write_mask), (CODE, ColorWrites::ALL));
        assert_eq!((mask.format, mask.write_mask), (MASK, ColorWrites::RED));
        assert_eq!(seed_depth(false).depth_write_enabled, Some(false));
        assert_eq!(seed_depth(true).depth_write_enabled, Some(true));
        assert_eq!(seed_depth(true).depth_compare, Some(CompareFunction::Always));
    }
}

#[test]
fn decal_spans_keep_their_own_viewport_and_depth_policy_when_hoisted() {
    let left = IRect::new(0, 0, 32, 32);
    let middle = IRect::new(48, 0, 64, 32);
    let right = IRect::new(96, 0, 128, 32);
    let cover = |decal, rect| Span::Cover {
        decal,
        centre: default(),
        lanes: Some(default()),
        rects: vec![rect],
    };
    let spans = [cover(true, left), cover(false, middle)];
    // Both spans have two lanes. Only the marking span translates the viewport.
    assert_eq!(Span::cover_target(&spans, right, true, true, true), Some(0));
    assert_eq!(Span::cover_target(&spans, right, true, false, true), Some(1));
    assert_eq!(Span::cover_target(&spans, right, true, true, false), None);
    assert_eq!(Span::cover_target(&spans, right, false, true, true), None);
    // Neither crossing a lens nor blending into an earlier unresolved decal is safe.
    assert_eq!(Span::cover_target(&spans, middle, true, true, true), None);
    assert_eq!(Span::cover_target(&spans, left, true, true, true), None);
    assert_eq!(Span::cover_target(&spans[..1], left, false, true, true), Some(0));
}

#[test]
fn windscreen_panes_never_join_a_span_before_the_first_pane() {
    // An opponent's window in span 0 is a compatible cover, but the smoke is
    // drawn between it and the first pane.
    assert_eq!(pane_target(Some(0), None), None);
    assert_eq!(pane_target(Some(0), Some(1)), None);
    assert_eq!(pane_target(Some(1), Some(1)), Some(1));
    assert_eq!(pane_target(Some(3), Some(1)), Some(3));
    assert_eq!(pane_target(None, Some(1)), None);
}

#[test]
fn backing_scissor_covers_every_sampled_span_and_falls_back_to_full() {
    let full = IRect::new(0, 0, 1512, 945);
    let a = IRect::new(20, 10, 80, 31);
    let b = IRect::new(400, 300, 460, 340);
    let span = |lanes: bool, rects: Vec<IRect>| Span::Cover {
        decal: false,
        centre: default(),
        lanes: lanes.then(default),
        rects,
    };
    let stock = || Span::Stock { ranges: Vec::new(), rects: vec![full] };
    // Union of the sampled spans; stock spans and unsampled covers never read the backing.
    assert_eq!(backing_rect(&[span(true, vec![a]), stock(), span(false, vec![full]), span(true, vec![b])], full),
               Some(a.union(b)));
    // One sampled span without a rectangle transfers over the whole target.
    assert_eq!(backing_rect(&[span(true, vec![a]), span(true, Vec::new())], full), None);
    assert_eq!(backing_rect(&[span(true, vec![a]), span(true, vec![full])], full), None);
    assert_eq!(backing_rect(&[stock()], full), None);
}

#[test]
fn lens_centre_depth_preserves_raster_and_never_tints_scene_colour() {
    let native = BlendState::ALPHA_BLENDING.color;
    let stock = RenderPipelineDescriptor {
        depth_stencil: Some(DepthStencilState {
            format: DEPTH,
            depth_compare: Some(CompareFunction::GreaterEqual),
            depth_write_enabled: Some(true),
            stencil: default(),
            bias: default(),
        }),
        fragment: Some(FragmentState {
            shader: super::SHADER,
            shader_defs: vec!["GRID_LINEAR_LAMP_COVER".into(), "VISIBILITY_RANGE_DITHER".into()],
            targets: vec![Some(ColorTargetState {
                format: MAIN,
                blend: Some(BlendState { color: native, alpha: native }),
                write_mask: ColorWrites::ALL,
            })],
            ..default()
        }),
        ..default()
    };
    assert!(centre_depth_descriptor(stock.clone()).is_none());
    let lanes = encoded_descriptor(stock.clone(), Kind::Optics, 2).unwrap();
    assert!(centre_depth_descriptor(lanes).is_none());
    let centre = encoded_descriptor(stock, Kind::Optics, 1).unwrap();
    let depth = centre_depth_descriptor(centre.clone()).unwrap();
    assert_eq!(depth.depth_stencil, centre.depth_stencil);
    assert_eq!(depth.vertex.shader_defs, centre.vertex.shader_defs);
    assert_eq!(depth.multisample.count, 1);
    let fragment = depth.fragment.unwrap();
    assert_eq!(fragment.entry_point.as_deref(), Some("centre_depth"));
    assert!(fragment.shader_defs.contains(&"VISIBILITY_RANGE_DITHER".into()));
    assert!(fragment.shader_defs.contains(&"GRID_LENS_CENTRE_DEPTH".into()));
    assert_eq!(fragment.targets.len(), 1);
    let target = fragment.targets[0].as_ref().unwrap();
    assert_eq!(target.format, MAIN);
    assert!(target.write_mask.is_empty());
    assert_eq!(target.blend, None);

    let mut cabin = centre.clone();
    cabin.fragment.as_mut().unwrap().shader_defs.push("GRID_CABIN_BASIC".into());
    assert!(centre_depth_descriptor(cabin).is_none());
    let mut read_only = centre;
    read_only.depth_stencil.as_mut().unwrap().depth_write_enabled = Some(false);
    assert!(centre_depth_descriptor(read_only).is_none());
}

#[test]
fn decal_pair_keeps_straight_opacity_and_read_only_depth() {
    let blend = BlendState {
        color: BlendState::ALPHA_BLENDING.color,
        alpha: BlendComponent {
            src_factor: BlendFactor::Zero,
            dst_factor: BlendFactor::Zero,
            operation: BlendOperation::Add,
        },
    };
    let stock = RenderPipelineDescriptor {
        depth_stencil: Some(DepthStencilState {
            format: DEPTH,
            depth_compare: Some(CompareFunction::GreaterEqual),
            depth_write_enabled: Some(false),
            stencil: default(),
            bias: default(),
        }),
        fragment: Some(FragmentState {
            shader: DECAL_SHADER,
            shader_defs: vec!["GRID_DECAL_SOURCE_BASIS".into()],
            targets: vec![Some(ColorTargetState {
                format: MAIN,
                blend: Some(blend),
                write_mask: ColorWrites::ALL,
            })],
            ..default()
        }),
        ..default()
    };
    for samples in [1, 2] {
        let desc = encoded_descriptor(stock.clone(), Kind::Decal, samples).unwrap();
        let frag = desc.fragment.unwrap();
        assert_eq!(desc.multisample.count, samples);
        assert_eq!(desc.depth_stencil.unwrap().depth_write_enabled, Some(false));
        let colour = frag.targets[0].as_ref().unwrap();
        assert_eq!((colour.format, colour.blend), (CODE, Some(blend)));
        assert_eq!(frag.targets[1].as_ref().unwrap().format, MASK);
        assert_eq!(frag.shader_defs.contains(&"GRID_TRANSLATED_DECAL".into()), samples == 2);
        assert!(!desc.vertex.shader_defs.contains(&"GRID_LAMP_NATIVE_COVER_RASTER".into()));

        // A depth-writing decal would require a centre replay. Neither
        // the paired path nor its single-sample fallback can own that draw.
        let mut writer = stock.clone();
        writer.depth_stencil.as_mut().unwrap().depth_write_enabled = Some(true);
        assert!(encoded_descriptor(writer, Kind::Decal, samples).is_none());
        for flag in ["OIT_ENABLED", "DEFERRED_PREPASS", "MULTISAMPLED", "ALPHA_TO_COVERAGE"] {
            let mut other = stock.clone();
            other.fragment.as_mut().unwrap().shader_defs.push(flag.into());
            assert!(encoded_descriptor(other, Kind::Decal, samples).is_none());
        }
    }
}
