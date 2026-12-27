//! Private readbacks for opaque ornament ownership or the three Type2 scene boundaries.
use bevy::{
    camera::CameraMainTextureUsages,
    core_pipeline::{
        core_3d::main_opaque_pass_3d,
        schedule::{Core3d, Core3dSystems},
    },
    diagnostic::FrameCount,
    ecs::system::SystemParam,
    pbr::main_transmissive_pass_3d,
    prelude::*,
    render::{
        RenderApp,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        gpu_readback::{Readback, ReadbackComplete},
        render_asset::RenderAssets,
        render_resource::*,
        renderer::{RenderContext, ViewQuery},
        storage::{GpuShaderBuffer, ShaderBuffer},
        view::{ExtractedView, RetainedViewEntity, ViewTarget},
    },
};
use std::{
    path::PathBuf,
    sync::{Arc, atomic::{AtomicU8, Ordering}},
};

#[derive(Component, Clone, ExtractComponent)]
struct View;

#[derive(Resource, Clone, ExtractResource)]
pub(crate) struct Witness {
    size: Extent3d,
    row: u32,
    output: PathBuf,
    buffers: Vec<Handle<ShaderBuffer>>,
    stage_a: bool,
    submitted: Arc<AtomicU8>,
    finished: Arc<AtomicU8>,
    queued: bool,
    arm_frame: Option<u32>,
}

impl Witness {
    pub(crate) fn extent(&self) -> [u32; 2] {
        [self.size.width, self.size.height]
    }

    pub(crate) fn ready(&self) -> bool {
        self.finished.load(Ordering::Acquire) == self.all_stages()
    }

    pub(crate) fn failed(&self) -> bool {
        self.finished.load(Ordering::Acquire) & self.error_bit() != 0
    }

    fn error_bit(&self) -> u8 {
        1 << self.buffers.len()
    }

    fn all_stages(&self) -> u8 {
        self.error_bit() - 1
    }

    fn fail(&self) {
        self.finished.fetch_or(self.error_bit(), Ordering::Release);
    }
}

pub(crate) fn install(app: &mut App, width: u32, height: u32, stage_a: bool) {
    let Some(capture) = app.world().get_resource::<crate::Capture>() else {
        return;
    };
    if width <= 512 || height <= 512 || u64::from(width) * u64::from(height) > 2_500_000 {
        return;
    }
    let output = capture.path.clone();
    let size = Extent3d { width, height, depth_or_array_layers: 1 };
    let row = (width * 8).next_multiple_of(256);
    let stages = if stage_a { 3 } else { 2 };
    let buffers = (0..stages).map(|_| {
        let mut buffer = ShaderBuffer::from(vec![0u32; (row * height / 4) as usize]);
        buffer.buffer_description.usage |= BufferUsages::COPY_SRC;
        app.world_mut().resource_mut::<Assets<ShaderBuffer>>().add(buffer)
    }).collect();
    app.insert_resource(Witness {
        size, row, output, buffers, stage_a, submitted: Arc::default(), finished: Arc::default(),
        queued: false, arm_frame: None,
    })
    .add_plugins((ExtractResourcePlugin::<Witness>::default(), ExtractComponentPlugin::<View>::default()))
    .add_systems(PostStartup, mark_view)
    .add_systems(Update, read);
    if !stage_a {
        app.sub_app_mut(RenderApp).add_systems(Core3d, (
            snapshot::<0>.after(main_opaque_pass_3d).before(main_transmissive_pass_3d).in_set(Core3dSystems::MainPass),
            snapshot::<1>.after(Core3dSystems::MainPass).before(Core3dSystems::EarlyPostProcess),
        ));
    }
}

fn mark_view(
    mut commands: Commands,
    cameras: Query<(Entity, Option<&CameraMainTextureUsages>), With<crate::ViewerCamera>>,
) {
    if let Ok((entity, usages)) = cameras.single() {
        let mut usages = usages.cloned().unwrap_or_default();
        usages.0 |= TextureUsages::COPY_SRC;
        commands.entity(entity).insert((usages, View));
    }
}

fn snapshot<const STAGE: usize>(
    view: ViewQuery<(&ViewTarget, &View)>,
    state: Res<Witness>,
    frame: Res<FrameCount>,
    assets: Res<RenderAssets<GpuShaderBuffer>>,
    mut context: RenderContext,
) {
    if state.arm_frame.is_none_or(|armed| frame.0 < armed) {
        return;
    }
    let (target, _) = view.into_inner();
    copy::<STAGE>(&state, frame.0, &assets, target, &mut context, None);
}

/// Whether the stage A readbacks are armed: they copy the target between the
/// opaque pass and the sky, so the sky keeps its own pass then.
pub(crate) fn stage_a_armed(world: &World) -> bool {
    world.get_resource::<Witness>().is_some_and(|state| state.stage_a && !state.failed())
}

#[derive(SystemParam)]
pub(crate) struct StageA<'w, 's> {
    witness: Option<Res<'w, Witness>>,
    frame: Res<'w, FrameCount>,
    assets: Res<'w, RenderAssets<GpuShaderBuffer>>,
    main: Query<'w, 's, (), With<View>>,
}

impl StageA<'_, '_> {
    pub(crate) fn copy<const STAGE: usize>(
        &self,
        entity: Entity,
        view: &ExtractedView,
        target: &ViewTarget,
        context: &mut RenderContext,
    ) {
        let Some(state) = self.witness.as_deref().filter(|state| state.stage_a && !state.failed()) else {
            return;
        };
        let view = view.retained_view_entity;
        if view.subview_index != 0 || !self.main.contains(entity) {
            return;
        }
        let Some(armed) = state.arm_frame else {
            return;
        };
        if self.frame.0 > armed && state.submitted.load(Ordering::Acquire) != state.all_stages() {
            eprintln!("type2_stage_a missing tap on armed frame={armed}");
            state.fail();
        }
        if self.frame.0 == armed {
            copy::<STAGE>(state, armed, &self.assets, target, context, Some(view));
        }
    }
}

fn copy<const STAGE: usize>(
    state: &Witness,
    frame: u32,
    assets: &RenderAssets<GpuShaderBuffer>,
    target: &ViewTarget,
    context: &mut RenderContext,
    view: Option<RetainedViewEntity>,
) {
    let texture = target.main_texture();
    let flag = 1 << STAGE;
    if state.submitted.load(Ordering::Acquire) & flag != 0 {
        if view.is_some() {
            eprintln!("type2_stage_a duplicate tap stage={STAGE} frame={frame}");
            state.fail();
        }
        return;
    }
    if texture.size() != state.size || texture.format() != TextureFormat::Rgba16Float
        || target.sampled_main_texture().is_some() || !texture.usage().contains(TextureUsages::COPY_SRC)
    {
        if view.is_some() {
            eprintln!("type2_stage_a unsupported attachment stage={STAGE} frame={frame}");
        } else {
            eprintln!("ornament_phase_witness unsupported main attachment");
        }
        state.fail();
        return;
    }
    let Some(buffer) = assets.get(&state.buffers[STAGE]) else {
        return;
    };
    context.command_encoder().copy_texture_to_buffer(
        texture.as_image_copy(),
        TexelCopyBufferInfo {
            buffer: &buffer.buffer,
            layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(state.row), rows_per_image: Some(state.size.height) },
        },
        state.size,
    );
    if let Some(view) = view {
        let role = ["post-opaque", "post-early-sky", "type2-prepare-read"][STAGE];
        println!(
            "type2_stage_a copy stage={STAGE} role={role} frame={frame} row={} extent={}x{} format={:?} samples={} view={view:?} texture={:?}",
            state.row, state.size.width, state.size.height, texture.format(), texture.sample_count(), texture.id(),
        );
    } else {
        println!("ornament_phase_witness copy stage={STAGE} frame={frame} row={} extent={}x{}",
            state.row, state.size.width, state.size.height);
    }
    state.submitted.fetch_or(flag, Ordering::Release);
}

fn read(
    mut commands: Commands,
    mut state: ResMut<Witness>,
    frame: Res<FrameCount>,
    capture: Res<crate::Capture>,
    warmup: Option<Res<crate::pipeline_warmup::Warmup>>,
) {
    if state.arm_frame.is_none() && capture.frames >= 180 && warmup.is_none_or(|warm| warm.ready()) {
        let armed = frame.0.saturating_add(1);
        if state.stage_a {
            println!("type2_stage_a armed frame={armed}");
        }
        state.arm_frame = Some(armed);
    }
    if state.queued || state.submitted.load(Ordering::Acquire) != state.all_stages() {
        return;
    }
    state.queued = true;
    for (stage, buffer) in state.buffers.iter().enumerate() {
        let prefix = if state.stage_a { "stage-a" } else { "stage" };
        let output = state.output.with_extension(format!("{prefix}{stage}.rgba16f"));
        let finished = Arc::clone(&state.finished);
        let error_bit = state.error_bit();
        let bytes = (state.row * state.size.height) as usize;
        commands.spawn(Readback::buffer(buffer.clone())).observe(
            move |event: On<ReadbackComplete>, mut commands: Commands| {
                commands.entity(event.entity).despawn();
                if event.data.len() != bytes {
                    eprintln!("ornament_phase_witness bad readback stage={stage} bytes={}", event.data.len());
                    finished.fetch_or(error_bit, Ordering::Release);
                } else if let Err(error) = std::fs::write(&output, &event.data) {
                    eprintln!("ornament_phase_witness write error: {error}");
                    finished.fetch_or(error_bit, Ordering::Release);
                } else {
                    finished.fetch_or(1 << stage, Ordering::Release);
                }
            },
        );
    }
}
