use super::WgpuWrapper;
use crate::diagnostic::internal::DiagnosticsRecorder;
use crate::render_phase::TrackedRenderPass;
use crate::render_resource::{CommandEncoder, RenderPassDescriptor};
use crate::renderer::RenderDevice;
use bevy_derive::{Deref, DerefMut};
use bevy_ecs::change_detection::Tick;
use bevy_ecs::component::ComponentId;
use bevy_ecs::prelude::*;
use bevy_ecs::query::{FilteredAccessSet, QueryData, QueryFilter, QueryState};
use bevy_ecs::system::{
    Deferred, SystemBuffer, SystemMeta, SystemParam, SystemParamValidationError,
};
use bevy_ecs::world::unsafe_world_cell::UnsafeWorldCell;
use bevy_ecs::world::DeferredWorld;
#[cfg(feature = "trace")]
use bevy_log::info_span;
use core::marker::PhantomData;
use wgpu::CommandBuffer;

// DRIG patch (F935): a pending item is a finished command buffer or, with
// `GRID_BEVY_PARALLEL_FINISH=1`, a render system's encoder whose `finish` is
// left for `take` or started at a view split. wgpu 29 records the backend commands in `finish`
// (wgpu-core `CommandEncoder::encode_commands`), so finishing every system's
// encoder in turn on the render thread costs most of the encode time; `take`
// finishes them on the compute pool instead, keeping the submit order.
enum PendingItem {
    Buffer(CommandBuffer),
    Encoder(CommandEncoder),
    // A closed view section can finish while the next one is still being
    // recorded. Keep its place in the list, not its completion order.
    Finishing(bevy_tasks::Task<CommandBuffer>),
}

impl PendingItem {
    async fn finish(self) -> CommandBuffer {
        match self {
            PendingItem::Buffer(buffer) => buffer,
            PendingItem::Encoder(encoder) => encoder.finish(),
            PendingItem::Finishing(task) => task.await,
        }
    }
}

/// DRIG patch (F935): whether render systems' encoders are finished together,
/// in parallel, when the pending buffers are taken: `GRID_BEVY_PARALLEL_FINISH`,
/// read once; `1` means on, any other value off (upstream: each system's
/// encoder is finished when its commands are applied). Without the variable
/// the value of [`set_parallel_finish_default`] applies, off unless the app
/// set it (DRIG's mobile preset turns it on, F965).
pub fn parallel_finish_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| match std::env::var("GRID_BEVY_PARALLEL_FINISH") {
        Ok(value) => value.trim() == "1",
        Err(_) => PARALLEL_FINISH_DEFAULT.load(std::sync::atomic::Ordering::Relaxed),
    })
}

static PARALLEL_FINISH_DEFAULT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// DRIG patch (F965): the parallel finish when `GRID_BEVY_PARALLEL_FINISH` is
/// not set. Call it before the render app runs; the first read keeps its value.
pub fn set_parallel_finish_default(on: bool) {
    PARALLEL_FINISH_DEFAULT.store(on, std::sync::atomic::Ordering::Relaxed);
}

#[derive(Default)]
struct PendingCommandBuffersInner {
    // DRIG patch (F935): finished buffers and deferred encoders in submit order.
    items: Vec<PendingItem>,
    encoders: Vec<CommandEncoder>,
}

/// A resource that holds command buffers and encoders that are pending submission to the render queue.
#[derive(Resource)]
pub struct PendingCommandBuffers(WgpuWrapper<PendingCommandBuffersInner>);

impl Default for PendingCommandBuffers {
    fn default() -> Self {
        Self(WgpuWrapper::new(PendingCommandBuffersInner::default()))
    }
}

impl PendingCommandBuffers {
    pub fn push(&mut self, buffers: impl IntoIterator<Item = CommandBuffer>) {
        // DRIG patch (F935)
        self.0.items.extend(buffers.into_iter().map(PendingItem::Buffer));
    }

    /// DRIG patch (F935): queues an encoder in submit order, after the buffers
    /// pushed so far; [`Self::take`] finishes it. Unlike [`Self::push_encoder`],
    /// whose encoders go after every buffer.
    pub fn push_unfinished(&mut self, encoder: CommandEncoder) {
        self.0.items.push(PendingItem::Encoder(encoder));
    }

    pub fn push_encoder(&mut self, encoder: CommandEncoder) {
        self.0.encoders.push(encoder);
    }

    pub fn take(&mut self) -> Vec<CommandBuffer> {
        // DRIG patch (F935): deferred encoders are finished here, in parallel
        // when there are several; the order is kept.
        let items = core::mem::take(&mut self.0.items);
        let mut buffers = finish_in_order(items);
        let encoders: Vec<_> = self.0.encoders.drain(..).collect();
        for encoder in encoders {
            buffers.push(encoder.finish());
        }
        buffers
    }

    pub fn is_empty(&self) -> bool {
        self.0.items.is_empty() && self.0.encoders.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.items.len() + self.0.encoders.len()
    }
}

/// DRIG patch (F935): the scope returns buffers in spawn order. Await even
/// a single in-flight finish inside the scope so the caller can help drive
/// the same pool instead of blocking a worker waiting for another worker.
fn finish_in_order(items: Vec<PendingItem>) -> Vec<CommandBuffer> {
    let parallel = items.iter().any(|item| matches!(item, PendingItem::Finishing(_)))
        || items.iter().filter(|item| matches!(item, PendingItem::Encoder(_))).count() > 1;
    if parallel && let Some(pool) = bevy_tasks::ComputeTaskPool::try_get() {
        return pool.scope(|scope| {
            for item in items {
                scope.spawn(item.finish());
            }
        });
    }
    // No pool or only inline work. Finishing tasks require the global pool.
    items.into_iter().map(|item| bevy_tasks::block_on(item.finish())).collect()
}

#[derive(Default)]
struct RenderContextStateInner {
    command_encoder: Option<CommandEncoder>,
    command_buffers: Vec<CommandBuffer>,
    render_device: Option<RenderDevice>,
    // DRIG patch (CAR_REFLECTIONS 4.7): `command_encoder` is the view's shared
    // encoder, taken from [`ViewEncoder`] for this run of the system.
    borrowed: bool,
}

/// DRIG patch (CAR_REFLECTIONS 4.7): whether the render systems of one
/// camera schedule record into one shared command encoder (see
/// [`ViewEncoder`]): `GRID_BEVY_VIEW_ENCODER`, read once; `1` means on, any
/// other value off. Without the variable the value of
/// [`set_view_encoder_default`] applies, off unless the app set it.
pub fn view_encoder_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| match std::env::var("GRID_BEVY_VIEW_ENCODER") {
        Ok(value) => value.trim() == "1",
        Err(_) => VIEW_ENCODER_DEFAULT.load(std::sync::atomic::Ordering::Relaxed),
    })
}

static VIEW_ENCODER_DEFAULT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// DRIG patch (CAR_REFLECTIONS 4.7): the shared view encoder when
/// `GRID_BEVY_VIEW_ENCODER` is not set. Call it before the render app runs.
pub fn set_view_encoder_default(on: bool) {
    VIEW_ENCODER_DEFAULT.store(on, std::sync::atomic::Ordering::Relaxed);
}

#[derive(Default)]
struct ViewEncoderInner {
    active: bool,
    open: Option<CommandEncoder>,
    items: Vec<PendingItem>,
}

/// DRIG patch (CAR_REFLECTIONS 4.7): one command encoder for all render
/// systems of a camera schedule. Upstream gives every render system its own
/// encoder, so each view costs about fourteen encoders, finishes and
/// submitted command buffers, each with wgpu's fixed per-buffer work. While
/// [`ViewEncoder::begin`] is in force, [`RenderContext`] records into the
/// view's open encoder and hands it back when the system returns;
/// [`RenderContext::add_command_buffer`] closes it in front of the added
/// buffer, so the order of commands is upstream's as long as the systems run
/// in their apply order: the camera driver begins it only for a schedule with
/// the single-threaded executor. [`ViewEncoder::end`] queues the view's
/// commands for submission.
#[derive(Resource)]
pub struct ViewEncoder(WgpuWrapper<std::sync::Mutex<ViewEncoderInner>>);

impl Default for ViewEncoder {
    fn default() -> Self {
        Self(WgpuWrapper::new(std::sync::Mutex::default()))
    }
}

impl ViewEncoder {
    fn lock(&self) -> std::sync::MutexGuard<'_, ViewEncoderInner> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Starts a camera schedule's shared encoder.
    pub fn begin(&self) {
        self.lock().active = true;
    }

    /// Whether a camera schedule's shared encoder is in force.
    pub fn is_active(&self) -> bool {
        self.lock().active
    }

    /// Queue the recorded prefix of a serial view schedule for parallel
    /// finishing. The next system borrows a fresh encoder. No early submit,
    /// extra render pass or empty command buffer is needed.
    #[cfg(target_os = "macos")]
    pub fn split_for_parallel_finish(&self) {
        if !parallel_finish_enabled() {
            return;
        }
        let mut inner = self.lock();
        if inner.active && let Some(open) = inner.open.take() {
            inner.items.push(PendingItem::Encoder(open));
        }
    }

    /// Ends the shared encoder and queues its commands in order.
    pub fn end(&self, pending: &mut PendingCommandBuffers) {
        let mut inner = self.lock();
        inner.active = false;
        let open = inner.open.take();
        let mut items = core::mem::take(&mut inner.items);
        drop(inner);
        if let Some(encoder) = open {
            items.push(PendingItem::Encoder(encoder));
        }
        for item in items {
            pending.0.items.push(match item {
                PendingItem::Encoder(encoder) if !parallel_finish_enabled() => {
                    PendingItem::Buffer(encoder.finish())
                }
                other => other,
            });
        }
    }
}

/// A resource that holds the current render context state, including command encoder and command buffers.
/// This is used internally by the [`RenderContext`] system parameter. Implements [`SystemBuffer`] to flush
/// command buffers at the end of each render system in topological system order.
pub struct RenderContextState(WgpuWrapper<RenderContextStateInner>);

impl Default for RenderContextState {
    fn default() -> Self {
        Self(WgpuWrapper::new(RenderContextStateInner::default()))
    }
}

impl RenderContextState {
    fn flush_encoder(&mut self) {
        if let Some(encoder) = self.0.command_encoder.take() {
            self.0.command_buffers.push(encoder.finish());
        }
    }

    fn command_encoder(&mut self) -> &mut CommandEncoder {
        let render_device = self
            .0
            .render_device
            .clone()
            .expect("RenderDevice must be set before accessing command_encoder");

        self.0.command_encoder.get_or_insert_with(|| {
            render_device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default())
        })
    }

    pub fn finish(&mut self) -> Vec<CommandBuffer> {
        self.flush_encoder();
        core::mem::take(&mut self.0.command_buffers)
    }
}

impl SystemBuffer for RenderContextState {
    fn queue(&mut self, _system_meta: &SystemMeta, mut world: DeferredWorld) {
        #[cfg(feature = "trace")]
        let _span =
            info_span!("RenderContextState::apply", system = %_system_meta.name()).entered();

        let inner = &mut *self.0;

        // DRIG patch (F935): with `GRID_BEVY_PARALLEL_FINISH=1` the encoder
        // goes to the pending list unfinished, after this system's buffers.
        let deferred = if parallel_finish_enabled() {
            inner.command_encoder.take()
        } else {
            None
        };

        // flush to ensure correct submission order
        if let Some(encoder) = inner.command_encoder.take() {
            inner.command_buffers.push(encoder.finish());
        }

        if !inner.command_buffers.is_empty() || deferred.is_some() {
            let mut pending = world.resource_mut::<PendingCommandBuffers>();
            pending.push(core::mem::take(&mut inner.command_buffers));
            if let Some(encoder) = deferred {
                pending.push_unfinished(encoder);
            }
        }

        inner.render_device = None;
    }
}

/// A system parameter that provides access to a command encoder and render device for issuing
/// rendering commands inside any system running beneath the root [`super::RenderGraph`] schedule in the
/// [`super::render_system`] system.
#[derive(SystemParam)]
pub struct RenderContext<'w, 's> {
    state: Deferred<'s, RenderContextState>,
    render_device: Res<'w, RenderDevice>,
    diagnostics_recorder: Option<Res<'w, DiagnosticsRecorder>>,
    // DRIG patch (CAR_REFLECTIONS 4.7)
    view_encoder: Option<Res<'w, ViewEncoder>>,
}

// DRIG patch (CAR_REFLECTIONS 4.7): a system's borrowed view encoder goes
// back to the view when the system returns.
impl Drop for RenderContext<'_, '_> {
    fn drop(&mut self) {
        if !self.state.0.borrowed {
            return;
        }
        self.state.0.borrowed = false;
        let encoder = self.state.0.command_encoder.take();
        if let Some(view) = &self.view_encoder {
            view.lock().open = encoder;
        }
    }
}

impl<'w, 's> RenderContext<'w, 's> {
    fn ensure_device(&mut self) {
        if self.state.0.render_device.is_none() {
            self.state.0.render_device = Some(self.render_device.clone());
        }
        // DRIG patch (CAR_REFLECTIONS 4.7): borrow the view's encoder.
        if !self.state.0.borrowed && self.state.0.command_encoder.is_none() {
            if let Some(view) = &self.view_encoder {
                let mut inner = view.lock();
                if inner.active {
                    self.state.0.command_encoder = inner.open.take();
                    self.state.0.borrowed = true;
                }
            }
        }
    }

    /// Returns the render device associated with this render context.
    pub fn render_device(&self) -> &RenderDevice {
        &self.render_device
    }

    /// Returns the diagnostics recorder, if available.
    pub fn diagnostic_recorder(&self) -> Option<Res<'w, DiagnosticsRecorder>> {
        self.diagnostics_recorder.as_ref().map(Res::clone)
    }

    /// Returns the current command encoder, creating one if it does not already exist.
    pub fn command_encoder(&mut self) -> &mut CommandEncoder {
        self.ensure_device();
        self.state.command_encoder()
    }

    /// DRIG: end a heavy section of the shared view between passes. Keep the
    /// encoder unfinished, in submission order, so `ViewEncoder::end` can
    /// schedule its backend encoding alongside the rest of the view. No-op
    /// outside a shared view or without parallel finish.
    pub fn split_view_encoder(&mut self) -> bool {
        self.split_view_encoder_with_overlap(false)
    }

    /// Like [`Self::split_view_encoder`], optionally starting backend encoding
    /// immediately on the compute pool. Only the closed encoder is moved;
    /// the draw order and the point of queue submission stay the same.
    pub fn split_view_encoder_with_overlap(&mut self, overlap: bool) -> bool {
        if !parallel_finish_enabled() {
            return false;
        }
        self.ensure_device();
        if self.state.0.borrowed
            && let Some(view) = &self.view_encoder
            && let Some(encoder) = self.state.0.command_encoder.take()
        {
            let item = if overlap
                && let Some(pool) = bevy_tasks::ComputeTaskPool::try_get()
                && pool.thread_num() > 1
            {
                PendingItem::Finishing(pool.spawn(async move { encoder.finish() }))
            } else {
                PendingItem::Encoder(encoder)
            };
            view.lock().items.push(item);
            return true;
        }
        false
    }

    /// Begins a tracked render pass with the given descriptor.
    pub fn begin_tracked_render_pass<'a>(
        &'a mut self,
        descriptor: RenderPassDescriptor<'_>,
    ) -> TrackedRenderPass<'a> {
        self.ensure_device();

        let command_encoder = self.state.0.command_encoder.get_or_insert_with(|| {
            self.render_device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor::default())
        });

        let render_pass = command_encoder.begin_render_pass(&descriptor);
        TrackedRenderPass::new(&self.render_device, render_pass)
    }

    /// Adds a finished command buffer to be submitted later.
    pub fn add_command_buffer(&mut self, command_buffer: CommandBuffer) {
        // DRIG patch (CAR_REFLECTIONS 4.7): with a view encoder in force the
        // open encoder closes in front of the buffer, in the view's order.
        self.ensure_device();
        if self.state.0.borrowed {
            self.state.0.borrowed = false;
            let encoder = self.state.0.command_encoder.take();
            if let Some(view) = &self.view_encoder {
                let mut inner = view.lock();
                if let Some(encoder) = encoder {
                    inner.items.push(PendingItem::Encoder(encoder));
                }
                inner.items.push(PendingItem::Buffer(command_buffer));
            }
            return;
        }
        self.state.flush_encoder();
        self.state.0.command_buffers.push(command_buffer);
    }
}

/// A system parameter that can be used to explicitly flush pending command buffers to the render queue.
/// This is typically not necessary, as command buffers are automatically flushed at the end of each
/// render system. However, in some cases it may be useful to flush command buffers earlier.
#[derive(SystemParam)]
pub struct FlushCommands<'w> {
    pending: ResMut<'w, PendingCommandBuffers>,
    queue: Res<'w, super::RenderQueue>,
}

impl<'w> FlushCommands<'w> {
    /// Flushes all pending command buffers to the render queue.
    pub fn flush(&mut self) {
        let buffers = self.pending.take();
        if !buffers.is_empty() {
            self.queue.submit(buffers);
        }
    }
}

/// The entity corresponding to the current view being rendered.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Deref, DerefMut)]
pub struct CurrentView(pub Entity);

/// A query that fetches components for the entity corresponding to the current view being rendered,
/// as defined by the [`CurrentView`] resource, equivalent to `query.get(current_view.entity())`.
pub struct ViewQuery<'w, 's, D: QueryData, F: QueryFilter = ()> {
    entity: Entity,
    item: D::Item<'w, 's>,
    _filter: PhantomData<F>,
}

impl<'w, 's, D: QueryData, F: QueryFilter> ViewQuery<'w, 's, D, F> {
    #[inline]
    pub fn entity(&self) -> Entity {
        self.entity
    }

    #[inline]
    pub fn into_inner(self) -> D::Item<'w, 's> {
        self.item
    }
}

pub struct ViewQueryState<D: QueryData, F: QueryFilter> {
    resource_id: ComponentId,
    query_state: QueryState<D, F>,
}

// SAFETY: ViewQuery accesses the CurrentView resource (read) and query components.
// Access is properly registered in init_access.
unsafe impl<'a, D: QueryData + 'static, F: QueryFilter + 'static> SystemParam
    for ViewQuery<'a, '_, D, F>
{
    type State = ViewQueryState<D, F>;
    type Item<'w, 's> = ViewQuery<'w, 's, D, F>;

    fn init_state(world: &mut World) -> Self::State {
        ViewQueryState {
            resource_id: world
                .components_registrator()
                .register_component::<CurrentView>(),
            query_state: QueryState::new(world),
        }
    }

    fn init_access(
        state: &Self::State,
        system_meta: &mut SystemMeta,
        component_access_set: &mut FilteredAccessSet,
        world: &mut World,
    ) {
        component_access_set.add_resource_read(state.resource_id);

        <Query<'_, '_, D, F> as SystemParam>::init_access(
            &state.query_state,
            system_meta,
            component_access_set,
            world,
        );
    }

    #[inline]
    unsafe fn get_param<'w, 's>(
        state: &'s mut Self::State,
        _system_meta: &SystemMeta,
        world: UnsafeWorldCell<'w>,
        _change_tick: Tick,
    ) -> Result<Self::Item<'w, 's>, SystemParamValidationError> {
        // SAFETY: We have registered resource read access in init_access
        let current_view = unsafe { world.get_resource::<CurrentView>() };

        let Some(current_view) = current_view else {
            return Err(SystemParamValidationError::skipped::<Self>(
                "CurrentView resource not present",
            ));
        };

        let entity = current_view.entity();

        // SAFETY: Query state access is properly registered in init_access.
        // The caller ensures the world matches the one used in init_state.
        let item = unsafe { state.query_state.get_unchecked(world, entity) }.map_err(|_| {
            SystemParamValidationError::skipped::<Self>("Current view entity does not match query")
        })?;

        Ok(ViewQuery {
            entity,
            item,
            _filter: PhantomData,
        })
    }
}

// SAFETY: ViewQuery with ReadOnlyQueryData only reads from the world.
unsafe impl<'w, 's, D: bevy_ecs::query::ReadOnlyQueryData + 'static, F: QueryFilter + 'static>
    bevy_ecs::system::ReadOnlySystemParam for ViewQuery<'w, 's, D, F>
{
}
