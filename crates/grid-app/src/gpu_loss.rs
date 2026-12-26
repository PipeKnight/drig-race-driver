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
//! The callback also prints what the driver says about the loss
//! (`gpu_dred.rs`, row 198): the adapter and, on DX12, the device-removed
//! reason with DRED's breadcrumbs and page-fault data.
//!
//! `GRID_SIMULATE_DEVICE_LOST=FRAMES` (developer builds) destroys the device
//! after that many frames: wgpu then invalidates every resource, the closest a
//! test can get to a driver fault on every backend. The simulation records the
//! loss itself first: wgpu-core calls the callback of a real loss
//! (`Device::lose`) at once, before any call fails, but delays the one of
//! `destroy` to the next device maintain, after the first failing calls of the
//! same frame. `GRID_SIMULATE_DEVICE_LOST=remove:FRAMES` removes a DX12 device
//! in the driver instead (`ID3D12Device5::RemoveDevice`): the next submit or
//! `Present` fails with `DXGI_ERROR_DEVICE_REMOVED` and wgpu reports the loss
//! itself, the path of GitHub issue 103. Other backends fall back to destroy.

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
    details: Mutex<Vec<String>>,
}

impl Loss {
    pub const fn new() -> Self {
        Self { lost: AtomicBool::new(false), message: Mutex::new(None), details: Mutex::new(Vec::new()) }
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

    /// The driver's report of the loss (`gpu_dred::Probe::report`).
    pub fn details(&self) -> Vec<String> {
        self.details.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set_details(&self, lines: Vec<String>) {
        *self.details.lock().unwrap_or_else(|e| e.into_inner()) = lines;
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
/// with a wgpu lock held, so it only records and prints (the probe's report
/// calls D3D12 directly, never wgpu).
pub fn install(device: &wgpu::Device, loss: &'static Loss, on_first: fn()) {
    let probe = crate::gpu_dred::Probe::new(device);
    println!("gpu_loss version=1 event=installed vulkan_fault={}", probe.has_vulkan_fault());
    device.set_device_lost_callback(move |reason, message| {
        if loss.record(reason, &message) {
            eprintln!("gpu_device_lost reason={reason:?} message={message:?} exit_code={DEVICE_LOST}");
            report(&probe, loss, reason != wgpu::DeviceLostReason::Destroyed);
            on_first();
        }
    });
}

/// Prints and keeps the driver's report of the loss.
fn report(probe: &crate::gpu_dred::Probe, loss: &Loss, lost: bool) {
    let lines = probe.report(lost);
    for line in &lines {
        eprintln!("{line}");
    }
    loss.set_details(lines);
}

/// Ends the process after a loss with the queued output written: writes the
/// report, tells the player (`gpu_recovery`) and exits with [`DEVICE_LOST`].
/// Only the first caller does this; a later one (the watchdog while the
/// player reads the message, a panic on another thread) waits for its exit.
fn end(cause: &str) -> ! {
    static ENDING: AtomicBool = AtomicBool::new(false);
    if ENDING.swap(true, Ordering::AcqRel) {
        loop {
            std::thread::park();
        }
    }
    let line = exit_line(&LOSS, cause);
    eprintln!("{line}");
    let report = crate::gpu_recovery::write_report(&LOSS, &line);
    crate::log_out::flush();
    crate::gpu_recovery::tell_player(report.as_deref(), &LOSS);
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
            if let Some((frames, remove)) = simulate_after() {
                render.insert_resource(SimulateLoss { frames, remove });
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
/// destroyed, and whether a DX12 device is removed in the driver instead.
fn simulate_after() -> Option<(u32, bool)> {
    parse_simulation(&crate::dev::var("GRID_SIMULATE_DEVICE_LOST").ok()?)
}

/// `FRAMES` or `remove:FRAMES`.
fn parse_simulation(value: &str) -> Option<(u32, bool)> {
    let value = value.trim();
    let (frames, remove) = value.strip_prefix("remove:").map_or((value, false), |rest| (rest, true));
    Some((frames.trim().parse().ok().filter(|&f| f > 0)?, remove))
}

#[derive(Resource)]
struct SimulateLoss {
    frames: u32,
    remove: bool,
}

/// Destroys or removes the device once the frame count runs out.
fn simulate_loss(mut simulate: ResMut<SimulateLoss>, device: Res<RenderDevice>) {
    if simulate.frames == 0 {
        return;
    }
    simulate.frames -= 1;
    if simulate.frames == 0 {
        if simulate.remove {
            let probe = crate::gpu_dred::Probe::new(device.wgpu_device());
            if crate::gpu_dred::remove_device(&probe) {
                // wgpu notices at the next submit or present and calls the
                // callback itself, as for a driver fault.
                eprintln!("gpu_device_lost_simulated removed the D3D12 device");
                return;
            }
            eprintln!("gpu_device_lost_simulated no D3D12 device to remove, destroying it instead");
        }
        eprintln!("gpu_device_lost_simulated destroying the device");
        // The order of a real loss: the callback before any failing call.
        if LOSS.record(wgpu::DeviceLostReason::Unknown, "simulated (GRID_SIMULATE_DEVICE_LOST)") {
            eprintln!("gpu_device_lost reason=Unknown message=\"simulated\" exit_code={DEVICE_LOST}");
            report(&crate::gpu_dred::Probe::new(device.wgpu_device()), &LOSS, false);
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

    #[test]
    fn simulation_values() {
        assert_eq!(parse_simulation("20"), Some((20, false)));
        assert_eq!(parse_simulation(" remove:300 "), Some((300, true)));
        assert_eq!(parse_simulation("0"), None);
        assert_eq!(parse_simulation("remove:"), None);
        assert_eq!(parse_simulation("x"), None);
    }

    // Only the Windows-only DX12 test below uses it: without the cfg, Linux Clippy
    // fails with dead_code (F1461).
    #[cfg(windows)]
    static DX12_LOSS: Loss = Loss::new();

    /// A Vulkan device whose driver offers a fault report gets a reader for it, and a device
    /// the process destroys itself is not asked for one. A real loss is not provoked: it
    /// would reset the GPU for every other program.
    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn a_vulkan_device_can_report_its_fault() {
        crate::gpu_test_process::in_own_process(|| {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::VULKAN,
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            });
            let Ok(adapter) = pollster_block(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) else {
                eprintln!("no Vulkan adapter: skipped");
                return;
            };
            let (device, _queue) =
                pollster_block(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("device");
            let probe = crate::gpu_dred::Probe::new(&device);
            eprintln!("vulkan_fault={} adapter={}", probe.has_vulkan_fault(), adapter.get_info().name);
            // NVIDIA's driver has the extension since 2023.
            assert!(probe.has_vulkan_fault() || adapter.get_info().vendor != 0x10DE);
            let lines = probe.report(false);
            assert!(lines[1].contains("destroyed, not lost"), "{lines:?}");
        });
    }

    /// A DX12 device removed in the driver, as on a TDR or page fault: wgpu
    /// notices at the next submit, the callback reports the loss, and the
    /// report holds the device-removed reason and the DRED lines, which
    /// [`crate::gpu_dred::enable`] switched on before the device existed.
    #[cfg(windows)]
    #[test]
    fn a_removed_dx12_device_reports_the_driver_reason() {
        crate::gpu_test_process::in_own_process(|| {
            let dred = crate::gpu_dred::enable();
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::DX12,
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            });
            let Ok(adapter) = pollster_block(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) else {
                eprintln!("no DX12 adapter: skipped");
                return;
            };
            let (device, queue) =
                pollster_block(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("device");
            install(&device, &DX12_LOSS, || {});
            let probe = crate::gpu_dred::Probe::new(&device);
            assert!(probe.has_d3d12());
            // A command buffer in flight gives DRED a breadcrumb list.
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("test_list") });
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 256,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            encoder.clear_buffer(&buffer, 0, None);
            queue.submit([encoder.finish()]);
            assert!(crate::gpu_dred::remove_device(&probe));
            // The removal is not seen at once: keep submitting work (a fence
            // signal, a buffer to create) until a call fails, for at most 5 s.
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            let mut tries = 0;
            while !DX12_LOSS.is_lost() && std::time::Instant::now() < deadline {
                tries += 1;
                let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                encoder.clear_buffer(&buffer, 0, None);
                queue.submit([encoder.finish()]);
                if DX12_LOSS.is_lost() {
                    break;
                }
                // wgpu panics when a poll finds the device lost; the callback
                // has run by then (`Device::lose` calls it first). The game's
                // callback exits before that panic, but this test's only records.
                let poll = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    // A removed device may never signal the last fence. Keep
                    // this wait inside the same budget as the submit loop.
                    let _ = device.poll(wgpu::PollType::Wait {
                        submission_index: None,
                        timeout: Some(deadline.saturating_duration_since(std::time::Instant::now())),
                    });
                }));
                if poll.is_err() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            eprintln!("removed_device_tries={tries}");
            assert!(DX12_LOSS.is_lost(), "wgpu did not report the removed device after {tries} submits");
            let details = DX12_LOSS.details();
            let text = details.join("\n");
            eprintln!("dred={dred}\n{text}");
            assert!(details[0].starts_with("gpu_loss_adapter backend=Dx12"), "{text}");
            assert!(text.contains("gpu_removed_reason hresult=0x887A0005"), "{text}");
            if dred.starts_with("enabled") {
                assert!(text.contains("gpu_dred breadcrumbs lists="), "{text}");
            }
        });
    }

    fn pollster_block<F: std::future::Future>(future: F) -> F::Output {
        bevy::tasks::block_on(future)
    }
}
