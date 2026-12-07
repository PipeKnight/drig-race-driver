//! Passive copies of the three actual Type2 adaptation stores.

use super::{EffectUniform, Images};
use bevy::{
    ecs::system::SystemParam,
    prelude::*,
    render::{
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        gpu_readback::{Readback, ReadbackComplete},
        render_asset::RenderAssets,
        render_resource::*,
        renderer::RenderContext,
        storage::{GpuShaderBuffer, ShaderBuffer},
    },
};
use std::{
    fs::OpenOptions,
    io::Write,
    path::PathBuf,
    sync::{Arc, atomic::{AtomicU32, Ordering}},
};

const BYTES_PER_ROW: u64 = 24;
const PATH: &str = "GRID_DIAGNOSTIC_TYPE2_HISTORY_PATH";
const LIMIT: &str = "GRID_DIAGNOSTIC_TYPE2_HISTORY_ROWS";

pub(crate) fn requested() -> bool {
    crate::dev::var_os(PATH).is_some()
}

#[derive(Component, Clone, Copy, ExtractComponent)]
pub(super) struct GradeRoute {
    pub inside: bool,
    pub head_camera: bool,
    pub pause_share: f32,
}

#[derive(Resource, Clone, ExtractResource)]
pub(super) struct History {
    output: PathBuf,
    rows: u32,
    buffer: Handle<ShaderBuffer>,
    copied: Arc<AtomicU32>,
    queued: bool,
}

pub(super) fn install(app: &mut App) {
    let Some(output) = crate::dev::var_os(PATH) else { return };
    let rows = crate::dev::var(LIMIT).ok()
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|&rows| (2..=2048).contains(&rows))
        .expect("Type2 readback rows must be in 2..=2048");
    let word_count = (u64::from(rows) * BYTES_PER_ROW / 4) as usize;
    let mut buffer = ShaderBuffer::from(vec![0u32; word_count]);
    buffer.buffer_description.usage |= BufferUsages::COPY_SRC;
    let buffer = app.world_mut().resource_mut::<Assets<ShaderBuffer>>().add(buffer);
    app.insert_resource(History {
        output: output.into(),
        rows,
        buffer,
        copied: Arc::default(),
        queued: false,
    })
    .add_plugins((
        ExtractResourcePlugin::<History>::default(),
        ExtractComponentPlugin::<GradeRoute>::default(),
    ))
    .add_systems(Update, read);
}

#[derive(SystemParam)]
pub(super) struct Record<'w, 's> {
    history: Option<Res<'w, History>>,
    buffers: Res<'w, RenderAssets<GpuShaderBuffer>>,
    routes: Query<'w, 's, &'static GradeRoute>,
}

impl Record<'_, '_> {
    pub(super) fn record(
        &self,
        view: Entity,
        frame: u32,
        images: &Images,
        effect: &EffectUniform,
        live_motion: bool,
        context: &mut RenderContext,
    ) {
        let Some(history) = &self.history else { return };
        let index = history.copied.load(Ordering::Acquire);
        if index == history.rows {
            return;
        }
        let (Some(buffer), Ok(route)) = (self.buffers.get(&history.buffer), self.routes.get(view)) else {
            return;
        };
        let current = images.current;
        let row = u64::from(index) * BYTES_PER_ROW;
        let size = Extent3d { width: 1, height: 1, depth_or_array_layers: 1 };
        for (texture, offset) in [
            (&images.meter_1.texture, 0),
            (&images.luminance[1 - current].texture, 8),
            (&images.luminance[current].texture, 16),
        ] {
            context.command_encoder().copy_texture_to_buffer(
                texture.as_image_copy(),
                TexelCopyBufferInfo {
                    buffer: &buffer.buffer,
                    layout: TexelCopyBufferLayout { offset: row + offset, ..default() },
                },
                size,
            );
        }
        println!(
            "type2_history row={index} frame={frame} fresh={} current={current} inside={} head={} pause={} no_blur={} live_motion={live_motion} exposure={:?} view_gain={}",
            !images.initialized, route.inside, route.head_camera, route.pause_share,
            effect.tone_threshold.w > 0., effect.exposure.to_array(), effect.rotation.w,
        );
        history.copied.store(index + 1, Ordering::Release);
    }
}

fn read(mut commands: Commands, mut history: ResMut<History>) {
    if history.queued || history.copied.load(Ordering::Acquire) != history.rows {
        return;
    }
    history.queued = true;
    let path = history.output.clone();
    let expected = u64::from(history.rows) * BYTES_PER_ROW;
    commands.spawn(Readback::buffer(history.buffer.clone())).observe(
        move |event: On<ReadbackComplete>, mut commands: Commands| {
            commands.entity(event.entity).despawn();
            if event.data.len() as u64 != expected {
                eprintln!("FAIL Type2 history length: {} != {expected}", event.data.len());
                return;
            }
            match OpenOptions::new().write(true).create_new(true).open(&path)
                .and_then(|mut file| file.write_all(&event.data))
            {
                Ok(()) => println!("PASS Type2 history {expected} bytes: {}", path.display()),
                Err(error) => eprintln!("FAIL Type2 history output {}: {error}", path.display()),
            }
        },
    );
}
