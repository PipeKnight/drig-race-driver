//! Ends the game cleanly when the GPU device is lost (backlog row 168).
//!
//! In the L03 night gate (F1146) a driver fault lost the device of two
//! grid-app processes at once. Bevy logged "Caught DeviceLost", but the frame
//! already running went on: the swap-chain texture failed and a render-world
//! system mapped a readback buffer that wgpu had invalidated with the device,
//! so `Buffer::get_mapped_range` panicked in the compute task pool and the
//! process ended with a panic report. Bevy's own reaction to the loss, an
//! `AppExit::error()` from its `RenderErrorHandler`, only runs at the next
//! extract, after that frame.
//!
//! The original recovers from a lost D3D9 device instead: when `Present`
//! returns `D3DERR_DEVICELOST` or `D3DERR_DRIVERINTERNALERROR` it logs
//! "[D3D] Device lost", releases its default-pool resources and sets a flag
//! (0x00A9DE2E); each later frame (0x00A9DC70) asks `TestCooperativeLevel`
//! and skips rendering until it returns `D3DERR_DEVICENOTRESET`, then resets
//! the device and rebuilds those resources (0x00A9DB60, "[D3D] Device
//! reset"). The port cannot do that yet. Bevy 0.19's `RenderErrorPolicy::
//! Recover` runs `RenderStartup` again on a new device and re-extracts the
//! render assets. Some Bevy caches and the port's lazy render caches still
//! keep buffers of the lost device, though, and `RENDER_WORLD`-only meshes and
//! images have no CPU data left to upload (docs/ROBUSTNESS_RESEARCH.md
//! section 11, "What a reset would need"). Until those are covered, the port
//! ends the process with a clear message and [`DEVICE_LOST`]:
//!
//! - the device-lost callback, set on every device after Bevy's
//!   ([`install`]), prints the reason once and marks the loss;
//! - a `First` system ends the process on the next frame;
//! - a panic after the loss (a wgpu call on an invalidated object, on any
//!   thread) ends the process the same way instead of printing a crash
//!   ([`install_panic_hook`]);
//! - a watchdog ends it if neither happens within [`WATCHDOG`], for a main
//!   thread stuck in a wait on the lost device;
//! - Bevy's error handler gives way to this exit for errors that follow the
//!   loss, and keeps its own behaviour for every other render error.
//!
//! `GRID_SIMULATE_DEVICE_LOST=FRAMES` (developer builds) destroys the device
//! after that many frames: wgpu then invalidates every resource, the closest a
//! test can get to a driver fault. The simulation records the loss itself
//! first: wgpu-core calls the callback of a real loss (`Device::lose`) at
//! once, before any call fails, but delays the one of `destroy` to the next
//! device maintain, after the first failing calls of the same frame.

use bevy::prelude::*;
use bevy::render::error_handler::{ErrorType, RenderError, RenderErrorHandler, RenderErrorPolicy};
use bevy::render::renderer::RenderDevice;
use bevy::render::{Render, RenderApp, RenderStartup};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once};
use std::time::Duration;

/// Exit code of a process that lost its GPU device. Distinct from the hosted
/// screens' codes (20-26) and from a Rust panic (101).
pub const DEVICE_LOST: i32 = 30;

/// How long the process may take to end by itself after a loss.
const WATCHDOG: Duration = Duration::from_secs(10);

/// What is known about a device loss.
pub struct Loss {
    lost: AtomicBool,
    message: Mutex<Option<String>>,
}

impl Loss {
    pub const fn new() -> Self {
        Self { lost: AtomicBool::new(false), message: Mutex::new(None) }
    }

    /// True once a device of this process was lost.
    pub fn is_lost(&self) -> bool {
        self.lost.load(Ordering::Acquire)
    }

    /// Marks the loss; true for the first one, which the caller reports.
    pub fn record(&self, reason: wgpu::DeviceLostReason, message: &str) -> bool {
        let mut slot = self.message.lock().unwrap_or_else(|e| e.into_inner());
        if self.lost.swap(true, Ordering::AcqRel) {
            return false;
        }
        *slot = Some(format!("{reason:?}: {message}"));
        true
    }

    /// The first loss's reason and driver message.
    pub fn message(&self) -> Option<String> {
        self.message.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Default for Loss {
    fn default() -> Self {
        Self::new()
    }
}

/// The loss of this process's devices (the game keeps one per kind,
/// `front_end_host`; any of them lost ends the process).
pub static LOSS: Loss = Loss::new();

/// True once a GPU device of this process was lost: a system that maps a
/// buffer or waits on the device skips that work.
pub fn is_lost() -> bool {
    LOSS.is_lost()
}

/// The line the process prints when it ends after a loss.
pub fn exit_line(loss: &Loss, cause: &str) -> String {
    format!(
        "grid-app: the GPU device was lost ({}); {cause}; ending with exit code {DEVICE_LOST}",
        loss.message().unwrap_or_else(|| "no reason given".into())
    )
}

/// Sets the device-lost callback of `device`, replacing Bevy's (wgpu keeps
/// one callback per device; Bevy's only queues the loss for the next
/// extract). The callback runs on whichever thread wgpu noticed the loss,
/// with a wgpu lock held, so it only records and prints.
pub fn install(device: &wgpu::Device, loss: &'static Loss, on_first: fn()) {
    device.set_device_lost_callback(move |reason, message| {
        if loss.record(reason, &message) {
            eprintln!("gpu_device_lost reason={reason:?} message={message:?} exit_code={DEVICE_LOST}");
            on_first();
        }
    });
}

/// Ends the process after a loss with the queued output written.
fn end(cause: &str) -> ! {
    eprintln!("{}", exit_line(&LOSS, cause));
    crate::log_out::exit(DEVICE_LOST)
}

/// Starts the thread that ends the process if it is still running
/// [`WATCHDOG`] after the loss.
fn start_watchdog() {
    let spawned = std::thread::Builder::new().name("gpu_loss_watchdog".into()).spawn(|| {
        std::thread::sleep(WATCHDOG);
        end("the process did not end by itself");
    });
    if spawned.is_err() {
        end("no watchdog thread");
    }
}

/// Ends the process instead of printing a crash when a panic follows a loss.
/// A panic in a wgpu call can come a moment before the callback that reports
/// the loss: those wait briefly for it. Every other panic keeps the
/// previous hook.
pub fn install_panic_hook() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let from_wgpu = info.location().is_some_and(|l| l.file().contains("wgpu"));
            if !LOSS.is_lost() && from_wgpu {
                std::thread::sleep(Duration::from_millis(200));
            }
            if LOSS.is_lost() {
                let thread = std::thread::current();
                let place = info.location().map(|l| format!(" at {}:{}", l.file(), l.line())).unwrap_or_default();
                end(&format!("a panic followed in thread {:?}{place}", thread.name().unwrap_or("?")));
            }
            previous(info);
        }));
    });
}

/// Bevy's default reaction (quit with code 1) for render errors before any
/// loss; after one, or for the loss itself, this module's exit.
fn handle_render_error(error: &RenderError, main_world: &mut World, _render: &mut World) -> RenderErrorPolicy {
    if LOSS.is_lost() || error.ty == ErrorType::DeviceLost {
        end(&format!("render error {:?} followed", error.ty));
    }
    error!("Quitting the application due to {:?} RenderError", error.ty);
    main_world.write_message(AppExit::error());
    RenderErrorPolicy::StopRendering
}

/// Adds the loss handling to an app with a renderer.
pub struct GpuLossPlugin;

impl Plugin for GpuLossPlugin {
    fn build(&self, app: &mut App) {
        install_panic_hook();
        app.insert_resource(RenderErrorHandler(handle_render_error))
            .add_systems(First, end_after_loss);
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.add_systems(RenderStartup, install_on_device);
            if let Some(frames) = simulate_after() {
                render.insert_resource(SimulateLoss { frames });
                render.add_systems(Render, simulate_loss);
            }
        }
    }
}

/// RenderStartup, which runs after Bevy set its own callback on each new
/// device (and again after a device recovery).
fn install_on_device(device: Res<RenderDevice>) {
    install(device.wgpu_device(), &LOSS, start_watchdog);
}

/// First: the process ends on the first frame after a loss.
fn end_after_loss() {
    if LOSS.is_lost() {
        end("the game cannot render without it");
    }
}

/// `GRID_SIMULATE_DEVICE_LOST`: frames to render before the device is
/// destroyed.
fn simulate_after() -> Option<u32> {
    crate::dev::var("GRID_SIMULATE_DEVICE_LOST").ok()?.trim().parse().ok()
}

#[derive(Resource)]
struct SimulateLoss {
    frames: u32,
}

/// Destroys the device once the frame count runs out.
fn simulate_loss(mut simulate: ResMut<SimulateLoss>, device: Res<RenderDevice>) {
    if simulate.frames == 0 {
        return;
    }
    simulate.frames -= 1;
    if simulate.frames == 0 {
        eprintln!("gpu_device_lost_simulated destroying the device");
        // The order of a real loss: the callback before any failing call.
        if LOSS.record(wgpu::DeviceLostReason::Unknown, "simulated (GRID_SIMULATE_DEVICE_LOST)") {
            eprintln!("gpu_device_lost reason=Unknown message=\"simulated\" exit_code={DEVICE_LOST}");
            start_watchdog();
        }
        device.wgpu_device().destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_loss_is_reported() {
        let loss = Loss::new();
        assert!(!loss.is_lost());
        assert!(loss.record(wgpu::DeviceLostReason::Unknown, "driver fault"));
        assert!(!loss.record(wgpu::DeviceLostReason::Destroyed, "later"));
        assert!(loss.is_lost());
        assert_eq!(loss.message().as_deref(), Some("Unknown: driver fault"));
        let line = exit_line(&loss, "test");
        assert!(line.contains("driver fault") && line.ends_with(&format!("exit code {DEVICE_LOST}")), "{line}");
    }

    static TEST_LOSS: Loss = Loss::new();
    static TEST_FIRST: AtomicBool = AtomicBool::new(false);

    /// A real device destroyed through wgpu: the callback set by [`install`]
    /// reports the loss, and a buffer of the lost device can no longer be
    /// mapped, which is why mapping code checks [`is_lost`] first.
    #[test]
    fn a_destroyed_device_reports_the_loss() {
        crate::gpu_test_process::in_own_process(|| {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
            let Ok(adapter) = pollster_block(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) else {
                eprintln!("no adapter: skipped");
                return;
            };
            let (device, _queue) =
                pollster_block(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("device");
            install(&device, &TEST_LOSS, || TEST_FIRST.store(true, Ordering::Release));
            device.destroy();
            device.poll(wgpu::PollType::wait_indefinitely()).ok();
            assert!(TEST_LOSS.is_lost(), "the callback did not run");
            assert!(TEST_FIRST.load(Ordering::Acquire));
            assert!(TEST_LOSS.message().is_some_and(|m| m.starts_with("Destroyed")));
        });
    }

    fn pollster_block<F: std::future::Future>(future: F) -> F::Output {
        bevy::tasks::block_on(future)
    }
}
