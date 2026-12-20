//! A hosted screen can open its pipeline cache while another screen builds
//! shaders on the same device. Each thread must own its validation scopes.

use bevy::tasks::block_on;
use std::sync::mpsc::channel;
use std::time::Duration;

#[test]
fn overlapping_device_scopes_can_close_in_start_order() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let Ok(adapter) = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
    else {
        eprintln!("no adapter: skipped");
        return;
    };
    let (device, _queue) =
        block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("device");
    let deadline = Duration::from_secs(10);
    std::thread::scope(|threads| {
        let (opened, wait_open) = channel();
        let (closed, wait_close) = channel();
        let first = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shared = &device;
        threads.spawn(move || {
            let second = shared.push_error_scope(wgpu::ErrorFilter::Validation);
            opened.send(()).unwrap();
            wait_close
                .recv_timeout(deadline)
                .expect("first scope closed");
            assert!(block_on(second.pop()).is_none());
        });
        wait_open
            .recv_timeout(deadline)
            .expect("second scope opened");
        // A single global stack would now expect the second scope on top.
        assert!(block_on(first.pop()).is_none());
        closed.send(()).unwrap();
    });
}
