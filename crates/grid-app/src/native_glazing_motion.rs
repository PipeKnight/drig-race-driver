//! Provide motion from the nearest transmitting pane to DLAA and DLSS.
use super::DEPTH_SHADER;
use bevy::{
    anti_alias::dlss::Dlss,
    asset::uuid_handle,
    camera::MainPassResolutionOverride,
    core_pipeline::{
        Core3dSystems, FullscreenShader,
        prepass::{AlphaMask3dPrepass, PreviousViewUniformOffset, ViewPrepassTextures},
        schedule::Core3d,
    },
    diagnostic::FrameCount,
    ecs::{
        query::ROQueryItem,
        system::{SystemParamItem, lifetimeless::SRes},
    },
    pbr::{
        DrawMesh, DrawPrepass, PrepassPipeline, SetMaterialBindGroup, SetMeshBindGroup,
        SetPrepassViewBindGroup, SetPrepassViewEmptyBindGroup,
    },
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        render_phase::{
            BinnedRenderPhase, CachedRenderPipelinePhaseItem, DrawFunctionId, DrawFunctions,
            RenderCommand, RenderCommandResult, RenderCommandState, SetItemPipeline,
            TrackedRenderPass, ViewBinnedRenderPhases,
        },
        render_resource::{
            binding_types::{texture_2d, texture_depth_2d},
            *,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        texture::{CachedTexture, ColorAttachment},
        view::{ExtractedView, RetainedViewEntity},
    },
    shader::ShaderDefVal,
};
use std::{collections::HashMap, sync::Mutex, thread::ThreadId};

const REPLAY_SHADER: Handle<Shader> = uuid_handle!("8c102c09-c1cd-4983-af4c-9e93736f22ec");
const SEED_SHADER: Handle<Shader> = uuid_handle!("39db848f-112f-40f7-afa7-3f0757dfbf73");
const DEPTH: TextureFormat = TextureFormat::Depth32Float;
const MOTION: TextureFormat = TextureFormat::Rg16Float;

pub(super) fn install(app: &mut App) -> Result<(), bevy::asset::InvalidGenerationError> {
    let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
    let replay = include_str!("native_glazing_motion.wgsl");
    for (handle, source, name) in [
        (REPLAY_SHADER, replay, "grid_native_glazing_motion.wgsl"),
        (
            SEED_SHADER,
            include_str!("native_glazing_motion_seed.wgsl"),
            "grid_native_glazing_motion_seed.wgsl",
        ),
    ] {
        shaders.insert(handle.id(), Shader::from_wgsl(source, name))?;
    }
    app.sub_app_mut(RenderApp)
        .add_systems(RenderStartup, (initialize, wrap_mask_draw))
        .add_systems(
            Core3d,
            (encode, expose)
                .chain()
                .after(Core3dSystems::MainPass)
                .before(Core3dSystems::EarlyPostProcess),
        )
        .add_systems(
            Core3d,
            restore
                .after(Core3dSystems::EarlyPostProcess)
                .before(Core3dSystems::PostProcess),
        );
    Ok(())
}

#[derive(Resource)]
struct Seed {
    layout: BindGroupLayoutDescriptor,
    pipeline: CachedRenderPipelineId,
    nearest_layout: BindGroupLayoutDescriptor,
}

fn targets() -> Vec<Option<ColorTargetState>> {
    vec![
        None,
        Some(ColorTargetState {
            format: MOTION,
            blend: None,
            write_mask: ColorWrites::ALL,
        }),
        None,
        None,
    ]
}

fn initialize(
    mut commands: Commands,
    cache: Res<PipelineCache>,
    fullscreen: Res<FullscreenShader>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "native glazing reconstruction seed",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_depth_2d(),
                texture_2d(TextureSampleType::Float { filterable: false }),
            ),
        ),
    );
    let pipeline = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("native glazing reconstruction seed".into()),
        layout: vec![layout.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: SEED_SHADER,
            targets: targets(),
            ..default()
        }),
        depth_stencil: Some(DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(true),
            depth_compare: Some(CompareFunction::Always),
            stencil: StencilState::default(),
            bias: DepthBiasState::default(),
        }),
        ..default()
    });
    let nearest_layout = BindGroupLayoutDescriptor::new(
        "native glazing nearest pane",
        &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (texture_depth_2d(),)),
    );
    commands.insert_resource(Seed {
        layout,
        pipeline,
        nearest_layout,
    });
    commands.init_resource::<PreparedQueue>();
    commands.init_resource::<Transfer>();
}

type PipelineMap = HashMap<CachedRenderPipelineId, CachedRenderPipelineId>;

struct CurrentDraw {
    owner: ThreadId,
    entity: Entity,
    frame: u32,
    pipelines: PipelineMap,
    selected: u32,
    private_view_binding: bool,
}

impl CurrentDraw {
    fn matches(&self, entity: Entity, frame: u32) -> bool {
        self.entity == entity && self.frame == frame && self.owner == std::thread::current().id()
    }
}

#[derive(Resource)]
struct MaskDraw {
    original: DrawFunctionId,
    current: Mutex<Option<CurrentDraw>>,
}

struct DrawScope<'a>(&'a MaskDraw);

impl Drop for DrawScope<'_> {
    fn drop(&mut self) {
        let mut current = self
            .0
            .current
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        *current = None;
    }
}

type ReplayDraw = (
    SelectPipeline,
    SetPrepassViewBindGroup<0>,
    SetReplayViewBinding,
    SetMeshBindGroup<2>,
    SetMaterialBindGroup<3>,
    DrawMesh,
);

fn wrap_mask_draw(world: &mut World) {
    let renderer = RenderCommandState::<AlphaMask3dPrepass, ReplayDraw>::new(world);
    let functions = world.resource::<DrawFunctions<AlphaMask3dPrepass>>();
    let original = {
        let mut functions = functions.write();
        let id = functions
            .get_id::<DrawPrepass>()
            .expect("mask DrawPrepass missing");
        functions.draw_functions[id.0 as usize] = Box::new(renderer);
        id
    };
    world.insert_resource(MaskDraw {
        original,
        current: Mutex::new(None),
    });
}

struct SelectPipeline;

impl RenderCommand<AlphaMask3dPrepass> for SelectPipeline {
    type Param = (SRes<PipelineCache>, SRes<MaskDraw>, SRes<FrameCount>);
    type ViewQuery = Entity;
    type ItemQuery = ();

    fn render<'w>(
        item: &AlphaMask3dPrepass,
        entity: ROQueryItem<'w, '_, Self::ViewQuery>,
        _: Option<()>,
        (cache, draw, frame): SystemParamItem<'w, '_, Self::Param>,
        pass: &mut TrackedRenderPass<'w>,
    ) -> RenderCommandResult {
        let selected = match draw.current.lock() {
            Ok(mut current) => current
                .as_mut()
                .filter(|scope| scope.matches(entity, frame.0))
                .map(|scope| {
                    let pipeline = scope.pipelines.get(&item.cached_pipeline()).copied();
                    if pipeline.is_some() {
                        scope.selected = scope.selected.saturating_add(1);
                    }
                    pipeline
                }),
            Err(_) => return RenderCommandResult::Failure("native glazing replay scope poisoned"),
        };
        let Some(selected) = selected else {
            return <SetItemPipeline as RenderCommand<AlphaMask3dPrepass>>::render(
                item,
                (),
                None,
                cache,
                pass,
            );
        };
        let Some(pipeline) = selected.and_then(|id| cache.into_inner().get_render_pipeline(id))
        else {
            return RenderCommandResult::Skip;
        };
        pass.set_render_pipeline(pipeline);
        RenderCommandResult::Success
    }
}

type EmptyViewBinding = SetPrepassViewEmptyBindGroup<1>;

struct SetReplayViewBinding;

impl RenderCommand<AlphaMask3dPrepass> for SetReplayViewBinding {
    type Param = (
        <EmptyViewBinding as RenderCommand<AlphaMask3dPrepass>>::Param,
        SRes<MaskDraw>,
        SRes<FrameCount>,
    );
    type ViewQuery = Entity;
    type ItemQuery = ();

    fn render<'w>(
        item: &AlphaMask3dPrepass,
        entity: ROQueryItem<'w, '_, Self::ViewQuery>,
        _: Option<()>,
        (empty, draw, frame): SystemParamItem<'w, '_, Self::Param>,
        pass: &mut TrackedRenderPass<'w>,
    ) -> RenderCommandResult {
        match draw.current.lock() {
            Ok(current)
                if current.as_ref().is_some_and(|scope| {
                    scope.matches(entity, frame.0) && scope.private_view_binding
                }) =>
            {
                RenderCommandResult::Success
            }
            Ok(_) => EmptyViewBinding::render(item, (), None, empty, pass),
            Err(_) => RenderCommandResult::Failure("native glazing replay scope poisoned"),
        }
    }
}

fn def_name(def: &ShaderDefVal) -> &str {
    match def {
        ShaderDefVal::Bool(name, _) | ShaderDefVal::Int(name, _) | ShaderDefVal::UInt(name, _) => {
            name
        }
    }
}

#[derive(Clone, Copy)]
enum ReplayKind<'a> {
    Motion(&'a BindGroupLayoutDescriptor),
    NearestDepth,
}

fn replay_descriptor(
    original: &RenderPipelineDescriptor,
    stock_vertex: &Handle<Shader>,
    kind: ReplayKind<'_>,
) -> Option<RenderPipelineDescriptor> {
    let src = original.fragment.as_ref()?;
    let depth = original.depth_stencil.as_ref()?;
    let motion = src.targets.get(1)?.as_ref()?;
    let contains = |defs: &[ShaderDefVal], key| {
        defs.iter()
            .any(|def| matches!(def, ShaderDefVal::Bool(name, true) if name == key))
    };
    if src.shader != DEPTH_SHADER
        || original.vertex.shader != *stock_vertex
        || original.layout.len() != 4
        || original.multisample.count != 1
        || original.multisample.alpha_to_coverage_enabled
        || original.primitive.topology != PrimitiveTopology::TriangleList
        || original.primitive.polygon_mode != PolygonMode::Fill
        || original.primitive.conservative
        || depth.format != DEPTH
        || depth.depth_compare != Some(CompareFunction::GreaterEqual)
        || depth.depth_write_enabled != Some(true)
        || depth.stencil.write_mask != 0
        || motion.format != MOTION
        || motion.blend.is_some()
        || ![&original.vertex.shader_defs, &src.shader_defs]
            .into_iter()
            .all(|defs| contains(defs, "MOTION_VECTOR_PREPASS") && contains(defs, "VERTEX_UVS"))
        || original
            .vertex
            .shader_defs
            .iter()
            .chain(&src.shader_defs)
            .any(|def| {
                matches!(
                    def_name(def),
                    "BINDLESS"
                        | "DEFERRED_PREPASS"
                        | "MESHLET_MESH_MATERIAL_PASS"
                        | "VISIBILITY_RANGE_DITHER"
                        | "UNCLIPPED_DEPTH_ORTHO_EMULATION"
                )
            })
    {
        return None;
    }
    let mut replay = original.clone();
    replay.label = Some("native glazing reconstruction replay".into());
    let fragment = replay.fragment.as_mut()?;
    fragment.shader = REPLAY_SHADER;
    match kind {
        ReplayKind::Motion(layout) => {
            fragment.targets = targets();
            replay.layout[1] = layout.clone();
            fragment.shader_defs.push("GRID_GLASS_NEAREST_GATE".into());
        }
        ReplayKind::NearestDepth => {
            replay.label = Some("native glazing nearest depth".into());
            fragment.targets.clear();
            fragment.entry_point = Some("nearest_layer".into());
            fragment.shader_defs.push("GRID_GLASS_NEAREST_DEPTH".into());
        }
    }
    replay.depth_stencil.as_mut()?.depth_compare = Some(CompareFunction::Greater);
    Some(replay)
}

fn select_pipelines(
    phase: &BinnedRenderPhase<AlphaMask3dPrepass>,
    draw: &MaskDraw,
    cache: &PipelineCache,
    stock: &PrepassPipeline,
    derived: &mut PipelineMap,
    kind: ReplayKind<'_>,
) -> Option<PipelineMap> {
    if !phase.non_mesh_items.is_empty() {
        return None;
    }
    let mut ready = true;
    let mut selected = HashMap::new();
    for key in phase
        .multidrawable_meshes
        .keys()
        .chain(phase.batchable_meshes.keys().map(|(key, _)| key))
        .chain(phase.unbatchable_meshes.keys().map(|(key, _)| key))
    {
        if key.draw_function != draw.original {
            return None;
        }
        let id = key.pipeline;
        if selected.contains_key(&id) {
            continue;
        }
        if cache.get_render_pipeline(id).is_none() {
            ready = false;
            continue;
        }
        let original = cache.get_render_pipeline_descriptor(id);
        if original
            .fragment
            .as_ref()
            .is_none_or(|fragment| fragment.shader != DEPTH_SHADER)
        {
            continue;
        }
        let replay = if let Some(replay) = derived.get(&id) {
            *replay
        } else {
            let descriptor = replay_descriptor(original, &stock.default_prepass_shader, kind)?;
            let replay = cache.queue_render_pipeline(descriptor);
            derived.insert(id, replay);
            replay
        };
        ready &= cache.get_render_pipeline(replay).is_some();
        selected.insert(id, replay);
    }
    (ready && !selected.is_empty()).then_some(selected)
}

#[derive(Default)]
struct PipelineMaps {
    replay: PipelineMap,
    nearest: PipelineMap,
}

fn make_nearest_depth(device: &RenderDevice, size: Extent3d) -> CachedTexture {
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("native glazing nearest depth"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: DEPTH,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let default_view = texture.create_view(&TextureViewDescriptor::default());
    CachedTexture {
        texture,
        default_view,
    }
}

fn nearest_depth_pass<'a>(
    context: &'a mut RenderContext,
    depth: &'a TextureView,
) -> TrackedRenderPass<'a> {
    context.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("native glazing nearest depth"),
        depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
            view: depth,
            depth_ops: Some(Operations {
                load: LoadOp::Clear(0.0),
                store: StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        ..default()
    })
}

#[derive(Clone)]
struct Pair([ColorAttachment; 2]);

impl Pair {
    fn stock(textures: &ViewPrepassTextures) -> Option<Self> {
        let depth = textures.depth.as_ref()?;
        let motion = textures.motion_vectors.as_ref()?;
        let exact = |attachment: &ColorAttachment, format| {
            let texture = &attachment.texture.texture;
            attachment.resolve_target.is_none()
                && texture.format() == format
                && texture.size() == textures.size
                && texture.sample_count() == 1
                && texture.usage().contains(TextureUsages::TEXTURE_BINDING)
        };
        (exact(depth, DEPTH) && exact(motion, MOTION))
            .then(|| Self([depth.clone(), motion.clone()]))
    }

    fn allocate(device: &RenderDevice, size: Extent3d) -> Self {
        Self([DEPTH, MOTION].map(|format| {
            let texture = device.create_texture(&TextureDescriptor {
                label: Some("native glazing reconstruction attachment"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let default_view = texture.create_view(&TextureViewDescriptor::default());
            ColorAttachment::new(
                CachedTexture {
                    texture,
                    default_view,
                },
                None,
                None,
                None,
            )
        }))
    }

    fn ids(&self) -> [TextureId; 2] {
        self.0
            .each_ref()
            .map(|attachment| attachment.texture.texture.id())
    }

    fn pass<'a>(&'a self, context: &'a mut RenderContext, seed: bool) -> TrackedRenderPass<'a> {
        let [depth, motion] = &self.0;
        context.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("native glazing reconstruction"),
            color_attachments: &[
                None,
                Some(RenderPassColorAttachment {
                    view: &motion.texture.default_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: if seed {
                            LoadOp::Clear(LinearRgba::BLACK.into())
                        } else {
                            LoadOp::Load
                        },
                        store: StoreOp::Store,
                    },
                }),
                None,
                None,
            ],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &depth.texture.default_view,
                depth_ops: Some(Operations {
                    load: if seed {
                        LoadOp::Clear(0.0)
                    } else {
                        LoadOp::Load
                    },
                    store: StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..default()
        })
    }
}

struct Prepared {
    frame: u32,
    view: RetainedViewEntity,
    source: [TextureId; 2],
    motion: ColorAttachment,
}

#[derive(Resource, Default)]
struct PreparedQueue(Mutex<Option<Prepared>>);

#[derive(Resource, Default)]
struct Transfer(Option<(Entity, ColorAttachment)>);

type Native = With<Dlss>;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn encode(
    world: &World,
    view: ViewQuery<
        (
            &ExtractedView,
            &Dlss,
            &MainPassResolutionOverride,
            &ViewPrepassTextures,
            &PreviousViewUniformOffset,
        ),
        Native,
    >,
    seed: Res<Seed>,
    draw: Res<MaskDraw>,
    frame: Res<FrameCount>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    stock: Res<PrepassPipeline>,
    phases: Res<ViewBinnedRenderPhases<AlphaMask3dPrepass>>,
    mut derived: Local<PipelineMaps>,
    mut storage: Local<Option<Pair>>,
    mut nearest_storage: Local<Option<CachedTexture>>,
    mut context: RenderContext,
    staged: Res<PreparedQueue>,
) {
    let Ok(mut queued) = staged.0.lock() else {
        return;
    };
    *queued = None;
    let entity = view.entity();
    let (view, dlss, resolution, textures, _) = view.into_inner();
    let size = textures.size;
    if !crate::native_glazing::valid_glazing_rect(
        dlss.perf_quality_mode,
        resolution.0,
        view.viewport,
        size,
    ) {
        return;
    }
    // Match Bevy's prepass viewport for the copy, nearest pane and motion.
    // Motion vectors are already in normalized coordinates. Scaling them
    // again or drawing at output resolution displaces lettering from its depth.
    let raster = resolution.0.as_vec2();
    let (Some(input), Some(phase), Some(seed_pipeline)) = (
        Pair::stock(textures),
        phases.get(&view.retained_view_entity),
        cache.get_render_pipeline(seed.pipeline),
    ) else {
        return;
    };
    let Some(motion_pipelines) = select_pipelines(
        phase,
        &draw,
        &cache,
        &stock,
        &mut derived.replay,
        ReplayKind::Motion(&seed.nearest_layout),
    ) else {
        return;
    };
    let Some(depth_pipelines) = select_pipelines(
        phase,
        &draw,
        &cache,
        &stock,
        &mut derived.nearest,
        ReplayKind::NearestDepth,
    ) else {
        return;
    };
    if nearest_storage
        .as_ref()
        .is_none_or(|depth| depth.texture.size() != size)
    {
        *nearest_storage = Some(make_nearest_depth(&device, size));
    }
    let Some(nearest_depth) = nearest_storage.as_ref().map(|depth| &depth.default_view) else {
        return;
    };
    let nearest_group = device.create_bind_group(
        "native glazing nearest pane inputs",
        &cache.get_bind_group_layout(&seed.nearest_layout),
        &BindGroupEntries::sequential((nearest_depth,)),
    );
    if storage
        .as_ref()
        .is_none_or(|pair| pair.0[0].texture.texture.size() != size)
    {
        *storage = Some(Pair::allocate(&device, size));
    }
    let Some(mut output) = storage.clone() else {
        return;
    };
    output.0[1].previous_frame_texture = input.0[1].previous_frame_texture.clone();
    let seed_group = device.create_bind_group(
        "native glazing stock inputs",
        &cache.get_bind_group_layout(&seed.layout),
        &BindGroupEntries::sequential((
            &input.0[0].texture.default_view,
            &input.0[1].texture.default_view,
        )),
    );
    {
        let mut pass = output.pass(&mut context, true);
        pass.set_viewport(0., 0., raster.x, raster.y, 0., 1.);
        pass.set_render_pipeline(seed_pipeline);
        pass.set_bind_group(0, &seed_group, &[]);
        pass.draw(0..3, 0..1);
    }
    let Ok(mut active) = draw.current.lock() else {
        return;
    };
    if active.is_some() {
        return;
    }
    *active = Some(CurrentDraw {
        owner: std::thread::current().id(),
        entity,
        frame: frame.0,
        pipelines: depth_pipelines,
        selected: 0,
        private_view_binding: false,
    });
    drop(active);
    let _scope = DrawScope(&draw);
    let result = {
        let mut pass = nearest_depth_pass(&mut context, nearest_depth);
        pass.set_viewport(0., 0., raster.x, raster.y, 0., 1.);
        phase.render(&mut pass, world, entity)
    };
    if result.is_err() {
        return;
    }
    {
        let Ok(mut active) = draw.current.lock() else {
            return;
        };
        let Some(scope) = active.as_mut().filter(|scope| scope.selected > 0) else {
            return;
        };
        scope.pipelines = motion_pipelines;
        scope.selected = 0;
        scope.private_view_binding = true;
    }
    let result = {
        let mut pass = output.pass(&mut context, false);
        pass.set_viewport(0., 0., raster.x, raster.y, 0., 1.);
        pass.set_bind_group(1, &nearest_group, &[]);
        phase.render(&mut pass, world, entity)
    };
    let selected = draw
        .current
        .lock()
        .ok()
        .and_then(|current| current.as_ref().map(|scope| scope.selected))
        .unwrap_or_default();
    if result.is_ok() && selected > 0 {
        bevy::log::trace!(
            frame = frame.0,
            selected,
            "encoded native glazing reconstruction replay"
        );
        *queued = Some(Prepared {
            frame: frame.0,
            view: view.retained_view_entity,
            source: input.ids(),
            motion: output.0[1].clone(),
        });
    }
}

fn expose(
    view: ViewQuery<(&ExtractedView, &mut ViewPrepassTextures), Native>,
    frame: Res<FrameCount>,
    staged: Res<PreparedQueue>,
    mut transfer: ResMut<Transfer>,
) {
    let entity = view.entity();
    let (view, mut textures) = view.into_inner();
    let Some(prepared) = staged.0.lock().ok().and_then(|mut queued| queued.take()) else {
        return;
    };
    let Some(stock) = Pair::stock(&textures) else {
        return;
    };
    if transfer.0.is_none()
        && prepared.frame == frame.0
        && prepared.view == view.retained_view_entity
        && prepared.source == stock.ids()
        && let Some(original) = textures.motion_vectors.replace(prepared.motion)
    {
        transfer.0 = Some((entity, original));
        bevy::log::trace!(frame = frame.0, "native glazing motion exposed");
        if crate::dev::var("GRID_PIPELINE_TRACE").as_deref() == Ok("1") {
            println!("native_glazing motion_exposed=true frame={}", frame.0);
        }
    }
}

fn restore(view: ViewQuery<&mut ViewPrepassTextures, Native>, mut transfer: ResMut<Transfer>) {
    if transfer
        .0
        .as_ref()
        .is_some_and(|(entity, _)| *entity == view.entity())
    {
        let (_, motion) = transfer.0.take().unwrap();
        view.into_inner().motion_vectors = Some(motion);
    }
}
