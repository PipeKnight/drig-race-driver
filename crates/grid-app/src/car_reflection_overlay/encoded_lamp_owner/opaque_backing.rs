//! Reproduce the opaque input to the lens pass without changing the primary view.
use super::{
    DEPTH, MAIN, MASK, SHADER, USAGE, MainTransparentPassInput, Range, Span,
    attachment, scratch_texture, transfer,
};
use bevy::{
    core_pipeline::core_3d::{AlphaMask3d, Opaque3d, Transparent3d},
    pbr::DrawMaterial,
    platform::collections::{HashMap, HashSet},
    prelude::*,
    render::{
        render_phase::{BinnedRenderPhase, DrawError, DrawFunctions, SortedRenderPhase, ViewBinnedRenderPhases},
        render_resource::*,
        renderer::{RenderAdapter, RenderContext, RenderDevice},
    },
    shader::ShaderDefVal,
};

pub(super) struct Pipelines {
    seed_layout: BindGroupLayoutDescriptor,
    seed: CachedRenderPipelineId,
    record_writes: CachedRenderPipelineId,
    extent_limit: u32,
}

fn binding(binding: u32, multisampled: bool, depth: bool) -> BindGroupLayoutEntry {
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

impl Pipelines {
    pub(super) fn new(
        cache: &PipelineCache,
        adapter: &RenderAdapter,
        device: &RenderDevice,
        merge_layout: &BindGroupLayoutDescriptor,
    ) -> Option<Self> {
        let caps = adapter.get_texture_format_features(MAIN);
        if !caps.allowed_usages.contains(USAGE)
            || !caps.flags.contains(TextureFormatFeatureFlags::MULTISAMPLE_X2)
        {
            return None;
        }
        let seed_layout = BindGroupLayoutDescriptor::new("lamp seed from opaque samples", &[
            binding(0, false, false), binding(1, false, true), binding(2, false, false),
            binding(3, false, true), binding(4, true, false), binding(5, true, true),
            binding(6, false, false),
        ]);
        let vertex = VertexState { shader: SHADER, entry_point: Some("fullscreen".into()), ..default() };
        let seed = cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("lamp seed from opaque samples".into()),
            layout: vec![seed_layout.clone()],
            vertex: vertex.clone(),
            fragment: Some(FragmentState {
                shader: SHADER,
                entry_point: Some("seed_opaque_backing".into()),
                shader_defs: vec!["GRID_LAMP_SEED_SAMPLES".into(), "GRID_LAMP_OPAQUE_BACKING".into()],
                targets: super::seed_targets(),
            }),
            multisample: MultisampleState { count: 2, ..default() },
            depth_stencil: Some(super::seed_depth(true)),
            ..default()
        });
        let writes = BlendComponent {
            src_factor: BlendFactor::One, dst_factor: BlendFactor::One, operation: BlendOperation::Max,
        };
        let record_writes = cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("lamp record prior paired writes".into()),
            layout: vec![merge_layout.clone()],
            vertex,
            fragment: Some(FragmentState {
                shader: SHADER,
                entry_point: Some("record_lens_writes".into()),
                shader_defs: vec!["GRID_LAMP_RESOLVE_SAMPLES".into()],
                targets: vec![Some(ColorTargetState {
                    format: MASK,
                    blend: Some(BlendState { color: writes, alpha: BlendComponent::REPLACE }),
                    write_mask: ColorWrites::RED,
                })],
            }),
            ..default()
        });
        Some(Self { seed_layout, seed, record_writes, extent_limit: device.limits().max_texture_dimension_2d })
    }
}

#[derive(Clone)]
struct Layer {
    colour: TextureView,
    depth: TextureView,
}

impl Layer {
    fn new(device: &RenderDevice, size: Extent3d, samples: u32, label: &'static str) -> Self {
        let view = |format| scratch_texture(device, size, label, format, samples, USAGE)
            .create_view(&TextureViewDescriptor::default());
        Self { colour: view(MAIN), depth: view(DEPTH) }
    }

    fn depth_attachment(&self, clear: bool) -> RenderPassDepthStencilAttachment<'_> {
        RenderPassDepthStencilAttachment {
            view: &self.depth,
            depth_ops: Some(Operations { load: if clear { LoadOp::Clear(0.0) } else { LoadOp::Load }, store: StoreOp::Store }),
            stencil_ops: None,
        }
    }
}

struct Targets {
    private_reference: Option<Layer>,
    /// Allocated only while the crowd pass does not hand its two-sample layer on (row 412).
    private_pair: Option<Layer>,
    writes: TextureView,
    extent: Extent3d,
}

impl Targets {
    fn new(device: &RenderDevice, extent: Extent3d) -> Self {
        Self {
            private_reference: None,
            private_pair: None,
            writes: scratch_texture(device, extent, "lamp lens writes before current span", MASK, 1, USAGE)
                .create_view(&TextureViewDescriptor::default()),
            extent,
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    variants: HashMap<CachedRenderPipelineId, CachedRenderPipelineId>,
    targets: Option<Targets>,
}

pub(super) struct Prepared<'a> {
    opaque: &'a BinnedRenderPhase<Opaque3d>,
    cutout: &'a BinnedRenderPhase<AlphaMask3d>,
    pipelines: HashMap<RenderPipelineId, &'a RenderPipeline>,
    targets: &'a Targets,
    reference: Layer,
    pub(super) shared: bool,
    pair: Layer,
    /// The two-sample layer is the crowd pass's (row 412): its initial opaque draw is skipped.
    pub(super) shared_pair: bool,
    paint_ranges: Vec<Range<usize>>,
    /// Scissor for the replay: the union of the sampled cover spans' transfer
    /// rectangles. The seed reads the backing only inside its span's rectangle,
    /// so texels outside every rectangle are never read (`None`: whole target).
    rect: Option<IRect>,
    pub(super) seed: &'a RenderPipeline,
    pub(super) seed_group: BindGroup,
    record_writes: &'a RenderPipeline,
}

/// Whether a transparent pipeline draws the vehicle finish, which belongs to the opaque samples.
fn is_finish(cache: &PipelineCache, pipeline: CachedRenderPipelineId) -> bool {
    cache.get_render_pipeline_descriptor(pipeline).fragment.as_ref().is_some_and(|fragment| {
        fragment.shader.id() == super::super::super::SHADER.id()
            && fragment.shader_defs.iter().any(|d| {
                matches!(d, ShaderDefVal::Bool(name, true) if name == "GRID_PAINT_INTEGER_PHASE")
            })
    })
}

/// Whether the stock spans draw a vehicle finish; without one [`prepare`] makes no backing.
pub(super) fn has_finish(
    world: &World,
    phase: &SortedRenderPhase<Transparent3d>,
    cache: &PipelineCache,
    spans: &[Span],
) -> bool {
    let Some(paint_draw) = world
        .get_resource::<DrawFunctions<Transparent3d>>()
        .and_then(|functions| functions.read().get_id::<DrawMaterial>())
    else {
        return false;
    };
    spans.iter().filter_map(|span| match span {
        Span::Stock { ranges, .. } => Some(ranges),
        Span::Cover { .. } => None,
    }).flatten().any(|range| {
        let mut i = range.start;
        while i < range.end {
            let Some((_, item)) = phase.items.get_index(i) else { return false };
            let count = item.batch_range.len();
            if count > 0 && item.draw_function == paint_draw && is_finish(cache, item.pipeline) {
                return true;
            }
            i += count.max(1);
        }
        false
    })
}

#[expect(clippy::too_many_arguments)] // Keeps the backing state, pass inputs and renderer stores explicit.
pub(super) fn prepare<'a>(
    state: &'a mut State,
    input: &MainTransparentPassInput<'a>,
    passes: &Pipelines,
    cache: &'a PipelineCache,
    device: &RenderDevice,
    extent: Extent3d,
    // The scene depth itself, or the per-span snapshot copy (`direct`).
    depth: &TextureView,
    spans: &[Span],
    rect: Option<IRect>,
) -> Option<Prepared<'a>> {
    if extent.width >= passes.extent_limit || extent.height >= passes.extent_limit {
        return None;
    }
    let seed = cache.get_render_pipeline(passes.seed)?;
    let record_writes = cache.get_render_pipeline(passes.record_writes)?;
    let view = &input.extracted_view.retained_view_entity;
    let opaque = input.world.get_resource::<ViewBinnedRenderPhases<Opaque3d>>()?.get(view)?;
    let cutout = input.world.get_resource::<ViewBinnedRenderPhases<AlphaMask3d>>()?.get(view)?;
    let opaque_draw = input.world.get_resource::<DrawFunctions<Opaque3d>>()?.read().get_id::<DrawMaterial>()?;
    let cutout_draw = input.world.get_resource::<DrawFunctions<AlphaMask3d>>()?.read().get_id::<DrawMaterial>()?;
    let paint_draw = input.world.get_resource::<DrawFunctions<Transparent3d>>()?.read().get_id::<DrawMaterial>()?;
    let mut ids: HashSet<CachedRenderPipelineId> = HashSet::default();
    // Both phases keep their stock order, batches and depth tests. Reject
    // arbitrary custom commands, which may bind another pipeline mid-draw.
    macro_rules! collect_bins {
        ($phase:expr, $draw:expr) => {
            if !$phase.non_mesh_items.is_empty() {
                return None;
            }
            for key in $phase.multidrawable_meshes.keys()
                .chain($phase.batchable_meshes.keys().map(|(key, _)| key))
                .chain($phase.unbatchable_meshes.keys().map(|(key, _)| key))
            {
                if key.draw_function != $draw {
                    return None;
                }
                ids.insert(key.pipeline);
            }
        };
    }
    collect_bins!(opaque, opaque_draw);
    collect_bins!(cutout, cutout_draw);

    let mut paint_ranges = Vec::new();
    let mut reuse = super::tuning().reuse_centre;
    if super::tuning().centre_ab {
        reuse &= input.world.get_resource::<bevy::diagnostic::FrameCount>().is_some_and(|f| f.0 % 2 == 0);
    }
    for range in spans.iter().flat_map(|span| match span {
        Span::Stock { ranges, .. } => ranges.as_slice(),
        Span::Cover { .. } => &[],
    }) {
        let mut i = range.start;
        while i < range.end {
            let (_, item) = input.phase.items.get_index(i)?;
            let count = item.batch_range.len();
            if count > 0 && item.draw_function == paint_draw && is_finish(cache, item.pipeline)
            {
                let fragment = cache.get_render_pipeline_descriptor(item.pipeline).fragment.as_ref()?;
                reuse &= fragment.targets.first()?.as_ref()
                    .is_some_and(|target| crate::crowd_pairs::independent_rgb(target.blend, false));
                ids.insert(item.pipeline);
                paint_ranges.push(i..i + count);
            }
            i += count.max(1);
        }
    }
    if paint_ranges.is_empty() {
        return None;
    }

    let mut ready = true;
    let mut pipelines = HashMap::default();
    for original in ids {
        let stock = cache.get_render_pipeline(original)?;
        let id = match state.variants.get(&original) {
            Some(id) => *id,
            None => {
                let mut descriptor = cache.get_render_pipeline_descriptor(original).clone();
                if descriptor.multisample.count != 1 || descriptor.multisample.alpha_to_coverage_enabled
                    || descriptor.depth_stencil.as_ref().is_none_or(|depth| depth.format != DEPTH)
                {
                    return None;
                }
                let fragment = descriptor.fragment.as_mut()?;
                let [Some(target)] = fragment.targets.as_slice() else { return None };
                if target.format != MAIN {
                    return None;
                }
                // The 2× viewport supplies the native interpolation phase.
                // Keep 1× bindings (SSAO, Day and environment) as authored.
                fragment.shader_defs.retain(|d| !matches!(d, ShaderDefVal::Bool(name, true)
                    if name == "GRID_PAINT_INTEGER_PHASE" || name == "GRID_POD_INTEGER_UV"));
                descriptor.multisample.count = 2;
                let id = cache.queue_render_pipeline(descriptor);
                state.variants.insert(original, id);
                id
            }
        };
        if let Some(variant) = cache.get_render_pipeline(id) {
            pipelines.insert(stock.id(), variant);
        } else {
            ready = false;
        }
    }
    if !ready {
        return None;
    }
    if state.targets.as_ref().is_none_or(|targets| targets.extent != extent) {
        state.targets = Some(Targets::new(device, extent));
    }
    let targets = state.targets.as_mut()?;
    // The earlier single-sample replay uses the same opaque and cutout
    // batches and unshifted viewport. Its alpha is private: seed_opaque_backing
    // compares RGB and depth only. Never share the translated 2x coverage.
    // The crowd replay scissors its layers to the spectators; take them only
    // when they hold every pixel this replay reads.
    let need = rect.map(|r| bevy::math::URect::from_corners(r.min.max(IVec2::ZERO).as_uvec2(), r.max.max(IVec2::ZERO).as_uvec2()));
    let centre = if reuse { crate::crowd_pairs::take_centre(input, need) } else { None };
    let shared = centre.is_some();
    let reference = match centre {
        Some((colour, depth)) => Layer { colour, depth },
        None => targets.private_reference.get_or_insert_with(|| {
            Layer::new(device, extent, 1, "lamp opaque reference")
        }).clone(),
    };
    // Row 412: the crowd pass also drew every opaque and cutout batch into a
    // two-sample layer of the same size, format and half-pixel offset. Its
    // spectator cards use their own two-lane coverage (the lanes the resolve
    // gave the main image) instead of the centre's alpha test; everything else
    // is the same draw. Reuse it under the same blend conditions as the centre.
    // Each seed reads it inside its own span's rectangle only.
    let full = IRect::new(0, 0, extent.width as i32, extent.height as i32);
    let parts = super::sampled_rects(spans, full, need.is_some());
    let pair = if reuse && super::tuning().reuse_pair { crate::crowd_pairs::take_pair(input, parts) } else { None };
    let shared_pair = pair.is_some();
    let pair = match pair {
        Some((colour, depth)) => Layer { colour, depth },
        // A positive half-pixel viewport translation maps the two native
        // lanes into their texel. Keep the viewport width and height exact.
        None => targets.private_pair.get_or_insert_with(|| {
            Layer::new(device, Extent3d { width: extent.width + 1, height: extent.height + 1, ..extent },
                       2, "lamp opaque sample backing")
        }).clone(),
    };
    let seed_group = device.create_bind_group(
        "lamp opaque backing seed",
        &cache.get_bind_group_layout(&passes.seed_layout),
        &BindGroupEntries::sequential((
            input.target.main_texture_view(), depth, &reference.colour,
            &reference.depth, &pair.colour, &pair.depth, &targets.writes,
        )),
    );
    Some(Prepared { opaque, cutout, pipelines, targets, reference, shared, pair, shared_pair, paint_ranges, rect, seed, seed_group, record_writes })
}

impl Prepared<'_> {
    pub(super) fn draw_opaque(
        &self,
        input: &MainTransparentPassInput,
        ctx: &mut RenderContext,
    ) -> Result<(), DrawError> {
        // Clear invalidation before the first sampled span.
        ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("lamp reset optical write mask"),
            color_attachments: &[Some(attachment(&self.targets.writes, true))],
            ..default()
        });
        self.draw(input, ctx, true, None)
    }

    pub(super) fn has_paint(&self, stock: &[Range<usize>]) -> bool {
        self.paint_ranges.iter().any(|range| stock.iter().any(|s| s.contains(&range.start)))
    }

    /// Draw the finish of a stock span into both layers.
    pub(super) fn draw_paint(
        &self,
        input: &MainTransparentPassInput,
        ctx: &mut RenderContext,
        stock: &[Range<usize>],
    ) -> Result<(), DrawError> {
        self.draw(input, ctx, false, Some(stock))
    }

    fn draw(
        &self,
        input: &MainTransparentPassInput,
        ctx: &mut RenderContext,
        clear: bool,
        stock: Option<&[Range<usize>]>,
    ) -> Result<(), DrawError> {
        for (samples, layer) in [(1, &self.reference), (2, &self.pair)] {
            // Only the initial opaque pass is redundant. Paint is still
            // applied to both layers at each stock boundary.
            if clear && (if samples == 1 { self.shared } else { self.shared_pair }) {
                continue;
            }
            let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
                label: Some(match (samples, clear) {
                    (1, true) => "lamp opaque reference",
                    (2, true) => "lamp opaque samples",
                    (1, false) => "lamp opaque reference vehicle finish",
                    _ => "lamp opaque samples vehicle finish",
                }),
                color_attachments: &[Some(attachment(&layer.colour, clear))],
                depth_stencil_attachment: Some(layer.depth_attachment(clear)),
                ..default()
            });
            let Extent3d { width, height, .. } = self.targets.extent;
            if samples == 2 {
                pass.set_pipeline_variants(self.pipelines.clone());
                pass.set_viewport(0.5, 0.5, width as f32, height as f32, 0.0, 1.0);
            }
            // Clears above still cover the whole layer. The two-sample layer is
            // one texel larger; its native lanes for pixel p live in texel p.
            match self.rect {
                Some(r) => pass.set_scissor_rect(r.min.x as u32, r.min.y as u32, r.width() as u32, r.height() as u32),
                None if samples == 2 => pass.set_scissor_rect(0, 0, width, height),
                None => {}
            }
            if let Some(stock) = stock {
                for range in self.paint_ranges.iter().filter(|range| stock.iter().any(|s| s.contains(&range.start))) {
                    input.phase.render_range(&mut pass, input.world, input.view_entity, range.clone())?;
                }
            } else {
                self.opaque.render(&mut pass, input.world, input.view_entity)?;
                self.cutout.render(&mut pass, input.world, input.view_entity)?;
            }
        }
        Ok(())
    }

    pub(super) fn record_lens_writes(&self, ctx: &mut RenderContext, bindings: &BindGroup, rect: super::TransferArea) {
        transfer(ctx, "lamp record paired lens writes", self.record_writes, bindings,
                 attachment(&self.targets.writes, false), rect);
    }
}
