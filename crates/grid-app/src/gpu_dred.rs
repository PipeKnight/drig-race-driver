//! What the driver says about a lost GPU device (backlog row 198).
//!
//! GitHub issue 103: on a Radeon RX 9070 under DX12, `Present` failed with
//! `DXGI_ERROR_DEVICE_REMOVED` (0x887A0005) and the log held nothing else.
//! That code only says the device is gone. Windows keeps the cause, and D3D12
//! can keep what the GPU was doing:
//!
//! - `ID3D12Device::GetDeviceRemovedReason` gives the reason as an HRESULT
//!   (`DXGI_ERROR_DEVICE_HUNG` for a TDR, `..._DRIVER_INTERNAL_ERROR`, a page
//!   fault, ...);
//! - DRED (Device Removed Extended Data) records auto-breadcrumbs, the
//!   operations of each command list in flight and how far the GPU got through
//!   them, and on a GPU page fault its virtual address with the allocations
//!   that lived at or near it. wgpu names the command lists after their
//!   encoders, so a breadcrumb names the pass that hung.
//!
//! DRED only records for devices created after it is switched on, so
//! [`enable`] runs before the renderer creates its device
//! (`texture_upload::render_creation`), in every build. It is process-wide and
//! touches only D3D12: Vulkan and the other backends do not see it.
//!
//! On Vulkan (Windows and Linux) the driver's `VK_EXT_device_fault` report is
//! read: its description, the addresses that faulted and the vendor's codes
//! (backlog row 341; wgpu-hal is patched for it, third_party/README.md).
//!
//! [`Probe`] keeps the adapter and, on DX12, the raw device for the
//! device-lost callback (`gpu_loss::install`); its [`Probe::report`] is plain
//! D3D12 and never calls wgpu, whose lock is held there.

// The report helpers below are plain functions over plain data, so the tests run
// on every platform; only the Windows reader (`mod imp`) calls them in a build.
#![cfg_attr(not(windows), allow(dead_code))]

/// Switches DRED on before any D3D12 device exists; later calls return the
/// first result. Not Windows: nothing to do.
pub fn enable() -> &'static str {
    static RESULT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    RESULT.get_or_init(|| {
        let result = imp::enable();
        println!("gpu_dred {result}");
        result
    })
}

/// What a device-lost report needs from the device, taken while it works.
pub struct Probe {
    info: wgpu::AdapterInfo,
    #[cfg(windows)]
    d3d12: Option<windows::Win32::Graphics::Direct3D12::ID3D12Device>,
    #[cfg(any(windows, target_os = "linux"))]
    vulkan: Option<wgpu::hal::vulkan::FaultReader>,
}

impl Probe {
    pub fn new(device: &wgpu::Device) -> Self {
        let info = device.adapter_info();
        Self {
            #[cfg(windows)]
            d3d12: imp::raw_device(device, &info),
            #[cfg(any(windows, target_os = "linux"))]
            // SAFETY: only reads the device's function table.
            vulkan: unsafe { device.as_hal::<wgpu::hal::api::Vulkan>() }.and_then(|d| d.fault_reader()),
            info,
        }
    }

    /// True when the D3D12 reason and DRED data can be read (tests).
    #[cfg(test)]
    pub fn has_d3d12(&self) -> bool {
        #[cfg(windows)]
        return self.d3d12.is_some();
        #[cfg(not(windows))]
        false
    }

    /// True when the Vulkan driver's fault report can be read.
    pub fn has_vulkan_fault(&self) -> bool {
        #[cfg(any(windows, target_os = "linux"))]
        return self.vulkan.is_some();
        #[cfg(not(any(windows, target_os = "linux")))]
        false
    }

    /// The lines of a device-lost report: the adapter, then on DX12 the
    /// removed reason and the DRED data, on Vulkan the driver's fault report.
    /// `lost` is false for a device this process destroyed itself.
    pub fn report(&self, lost: bool) -> Vec<String> {
        let info = &self.info;
        let mut lines = vec![format!(
            "gpu_loss_adapter backend={:?} name={:?} type={:?} driver={:?} driver_info={:?} vendor=0x{:04X} device=0x{:04X}",
            info.backend, info.name, info.device_type, info.driver, info.driver_info, info.vendor, info.device
        )];
        #[cfg(windows)]
        if let Some(device) = &self.d3d12 {
            imp::report(device, &mut lines);
            return lines;
        }
        #[cfg(any(windows, target_os = "linux"))]
        if let Some(vulkan) = &self.vulkan
            && lost
        {
            // SAFETY: the callback runs while wgpu still holds the lost device.
            let fault = unsafe { vulkan.read() };
            lines.extend(fault.into_iter().map(|l| format!("gpu_loss_details vulkan {l}")));
            return lines;
        }
        if info.backend == wgpu::Backend::Vulkan {
            let why = if lost { "the driver has no VK_EXT_device_fault" } else { "the device was destroyed, not lost" };
            lines.push(format!("gpu_loss_details none: {why}"));
        }
        lines
    }
}

/// How many incomplete command lists and how many operations around the
/// first unfinished one a report shows.
const MAX_LISTS: usize = 8;
const OPS_AROUND: usize = 6;
const MAX_ALLOCATIONS: usize = 12;
/// How many of the D3D12 debug layer's last messages a report shows.
const MAX_DEBUG_MESSAGES: u64 = 16;

/// One command list's auto-breadcrumbs.
#[derive(Clone, Debug, Default)]
pub struct Crumbs {
    pub queue: String,
    pub list: String,
    /// Operations the GPU finished.
    pub completed: u32,
    pub ops: Vec<i32>,
    /// Context strings (wgpu's debug markers) by operation index.
    pub contexts: Vec<(u32, String)>,
}

/// The breadcrumb lines: a summary, then each list the GPU did not finish,
/// with the operations around the first one it did not complete.
pub fn breadcrumb_lines(nodes: &[Crumbs]) -> Vec<String> {
    let unfinished: Vec<&Crumbs> = nodes.iter().filter(|n| (n.completed as usize) < n.ops.len()).collect();
    let mut lines =
        vec![format!("gpu_dred breadcrumbs lists={} unfinished={}", nodes.len(), unfinished.len())];
    for node in unfinished.iter().take(MAX_LISTS) {
        let next = node.completed as usize;
        lines.push(format!(
            "gpu_dred list queue={:?} list={:?} completed={}/{}",
            node.queue,
            node.list,
            node.completed,
            node.ops.len()
        ));
        let from = next.saturating_sub(OPS_AROUND);
        let to = (next + OPS_AROUND + 1).min(node.ops.len());
        for (i, &op) in node.ops.iter().enumerate().take(to).skip(from) {
            let mark = if i == next { " <- first not completed" } else { "" };
            let context = node
                .contexts
                .iter()
                .filter(|(at, _)| *at as usize <= i)
                .max_by_key(|(at, _)| *at)
                .map(|(_, text)| format!(" marker={text:?}"))
                .unwrap_or_default();
            lines.push(format!("gpu_dred op {i} {}{context}{mark}", op_name(op)));
        }
    }
    if unfinished.len() > MAX_LISTS {
        lines.push(format!("gpu_dred lists_not_shown={}", unfinished.len() - MAX_LISTS));
    }
    lines
}

/// One allocation of a page-fault report.
#[derive(Clone, Debug)]
pub struct Allocation {
    pub name: String,
    pub kind: i32,
}

/// The page-fault lines: the address, then the allocations that lived at it
/// and those freed shortly before.
pub fn page_fault_lines(va: u64, existing: &[Allocation], freed: &[Allocation]) -> Vec<String> {
    let mut lines = vec![format!(
        "gpu_dred page_fault va=0x{va:016X} existing={} recently_freed={}",
        existing.len(),
        freed.len()
    )];
    for (label, list) in [("existing", existing), ("freed", freed)] {
        for a in list.iter().take(MAX_ALLOCATIONS) {
            lines.push(format!("gpu_dred allocation {label} {} {:?}", allocation_name(a.kind), a.name));
        }
    }
    lines
}

/// The name of a `D3D12_AUTO_BREADCRUMB_OP`.
pub fn op_name(op: i32) -> String {
    const NAMES: [&str; 49] = [
        "SetMarker", "BeginEvent", "EndEvent", "DrawInstanced", "DrawIndexedInstanced", "ExecuteIndirect",
        "Dispatch", "CopyBufferRegion", "CopyTextureRegion", "CopyResource", "CopyTiles", "ResolveSubresource",
        "ClearRenderTargetView", "ClearUnorderedAccessView", "ClearDepthStencilView", "ResourceBarrier",
        "ExecuteBundle", "Present", "ResolveQueryData", "BeginSubmission", "EndSubmission", "DecodeFrame",
        "ProcessFrames", "AtomicCopyBufferUint", "AtomicCopyBufferUint64", "ResolveSubresourceRegion",
        "WriteBufferImmediate", "DecodeFrame1", "SetProtectedResourceSession", "DecodeFrame2", "ProcessFrames1",
        "BuildRaytracingAccelerationStructure", "EmitRaytracingAccelerationStructurePostbuildInfo",
        "CopyRaytracingAccelerationStructure", "DispatchRays", "InitializeMetaCommand", "ExecuteMetaCommand",
        "EstimateMotion", "ResolveMotionVectorHeap", "SetPipelineState1", "InitializeExtensionCommand",
        "ExecuteExtensionCommand", "DispatchMesh", "EncodeFrame", "ResolveEncoderOutputMetadata", "Barrier",
        "BeginCommandList", "DispatchGraph", "SetProgram",
    ];
    usize::try_from(op).ok().and_then(|i| NAMES.get(i)).map_or_else(|| format!("op{op}"), |n| (*n).into())
}

/// The name of a `D3D12_DRED_ALLOCATION_TYPE`.
pub fn allocation_name(kind: i32) -> String {
    let name = match kind {
        19 => "CommandQueue",
        20 => "CommandAllocator",
        21 => "PipelineState",
        22 => "CommandList",
        23 => "Fence",
        24 => "DescriptorHeap",
        25 => "Heap",
        27 => "QueryHeap",
        28 => "CommandSignature",
        29 => "PipelineLibrary",
        34 => "Resource",
        35 => "Pass",
        42 => "StateObject",
        _ => return format!("type{kind}"),
    };
    name.into()
}

/// The name of a device-removed HRESULT.
pub fn removed_reason_name(hresult: i32) -> &'static str {
    match hresult as u32 {
        0 => "S_OK (not removed by the driver)",
        0x887A_0001 => "DXGI_ERROR_INVALID_CALL",
        0x887A_0005 => "DXGI_ERROR_DEVICE_REMOVED",
        0x887A_0006 => "DXGI_ERROR_DEVICE_HUNG",
        0x887A_0007 => "DXGI_ERROR_DEVICE_RESET",
        0x887A_0020 => "DXGI_ERROR_DRIVER_INTERNAL_ERROR",
        0x8007_000E => "E_OUTOFMEMORY",
        _ => "unknown",
    }
}

/// The name of a `D3D12_DRED_DEVICE_STATE`.
pub fn device_state_name(state: i32) -> &'static str {
    match state {
        0 => "unknown",
        3 => "hung",
        6 => "fault",
        7 => "page_fault",
        _ => "other",
    }
}

#[cfg(windows)]
mod imp {
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::core::{Interface, PCWSTR};

    pub fn enable() -> String {
        // SAFETY: plain COM calls; the out-parameters are Options.
        unsafe {
            let mut settings1: Option<ID3D12DeviceRemovedExtendedDataSettings1> = None;
            if D3D12GetDebugInterface(&mut settings1).is_ok()
                && let Some(s) = settings1
            {
                s.SetAutoBreadcrumbsEnablement(D3D12_DRED_ENABLEMENT_FORCED_ON);
                s.SetPageFaultEnablement(D3D12_DRED_ENABLEMENT_FORCED_ON);
                s.SetBreadcrumbContextEnablement(D3D12_DRED_ENABLEMENT_FORCED_ON);
                return "enabled breadcrumbs=on page_faults=on contexts=on".into();
            }
            let mut settings: Option<ID3D12DeviceRemovedExtendedDataSettings> = None;
            match D3D12GetDebugInterface(&mut settings) {
                Ok(()) if settings.is_some() => {
                    let s = settings.unwrap();
                    s.SetAutoBreadcrumbsEnablement(D3D12_DRED_ENABLEMENT_FORCED_ON);
                    s.SetPageFaultEnablement(D3D12_DRED_ENABLEMENT_FORCED_ON);
                    "enabled breadcrumbs=on page_faults=on contexts=off".into()
                }
                Ok(()) => "unavailable (no settings interface)".into(),
                Err(e) => format!("unavailable ({:#010X})", e.code().0),
            }
        }
    }

    pub fn raw_device(device: &wgpu::Device, info: &wgpu::AdapterInfo) -> Option<ID3D12Device> {
        if info.backend != wgpu::Backend::Dx12 {
            return None;
        }
        // SAFETY: the raw device is only cloned (AddRef) and kept; the guard
        // that `as_hal` returns is dropped at once.
        let hal = unsafe { device.as_hal::<wgpu::hal::api::Dx12>() }?;
        Some(hal.raw_device().clone())
    }

    /// Removes the device as a driver fault would (`ID3D12Device5::
    /// RemoveDevice`), for the device-loss smoke. False when the device has
    /// no such interface.
    pub fn remove(device: &ID3D12Device) -> bool {
        match device.cast::<ID3D12Device5>() {
            // SAFETY: a COM call on a live device.
            Ok(d5) => unsafe {
                d5.RemoveDevice();
                true
            },
            Err(_) => false,
        }
    }

    /// With the D3D12 debug layer on (`WGPU_VALIDATION=1`), its last stored
    /// messages: they are kept on the device whether or not wgpu's
    /// `OutputDebugString` hook passes them on, so a missing
    /// `gpu_debug_layer` line also says the layer was off.
    fn debug_layer(device: &ID3D12Device, lines: &mut Vec<String>) {
        let Ok(queue) = device.cast::<ID3D12InfoQueue>() else {
            return;
        };
        // SAFETY: COM calls on a live device; each message is read into a
        // buffer of the size the first call reports, 8-byte aligned.
        unsafe {
            let stored = queue.GetNumStoredMessages();
            lines.push(format!("gpu_debug_layer on stored_messages={stored}"));
            for index in stored.saturating_sub(super::MAX_DEBUG_MESSAGES)..stored {
                let mut size = 0usize;
                if queue.GetMessage(index, None, &mut size).is_err() || size == 0 {
                    continue;
                }
                let mut buffer = vec![0u64; size.div_ceil(8)];
                let message = buffer.as_mut_ptr().cast::<D3D12_MESSAGE>();
                if queue.GetMessage(index, Some(message), &mut size).is_err() {
                    continue;
                }
                let message = &*message;
                let text = std::slice::from_raw_parts(message.pDescription, message.DescriptionByteLength);
                let text = String::from_utf8_lossy(text);
                lines.push(format!(
                    "gpu_debug_layer message severity={} id={} text={:?}",
                    message.Severity.0,
                    message.ID.0,
                    text.trim_end_matches('\0')
                ));
            }
        }
    }

    pub fn report(device: &ID3D12Device, lines: &mut Vec<String>) {
        // SAFETY: COM calls on a live device; DRED's output stays valid while
        // the device lives, and every list walk is bounded.
        unsafe {
            let reason = device.GetDeviceRemovedReason().map_or_else(|e| e.code().0, |()| 0);
            lines.push(format!(
                "gpu_removed_reason hresult=0x{:08X} name={}",
                reason as u32,
                super::removed_reason_name(reason)
            ));
            debug_layer(device, lines);
            if let Ok(dred2) = device.cast::<ID3D12DeviceRemovedExtendedData2>() {
                let state = dred2.GetDeviceState().0;
                lines.push(format!("gpu_dred device_state={}", super::device_state_name(state)));
            }
            let Ok(dred) = device.cast::<ID3D12DeviceRemovedExtendedData1>() else {
                lines.push("gpu_dred unavailable (no ID3D12DeviceRemovedExtendedData1)".into());
                return;
            };
            match dred.GetAutoBreadcrumbsOutput1() {
                Ok(out) => lines.extend(super::breadcrumb_lines(&crumbs(out.pHeadAutoBreadcrumbNode))),
                Err(e) => lines.push(format!("gpu_dred breadcrumbs unavailable ({:#010X})", e.code().0)),
            }
            match dred.GetPageFaultAllocationOutput1() {
                Ok(out) if out.PageFaultVA != 0 => lines.extend(super::page_fault_lines(
                    out.PageFaultVA,
                    &allocations(out.pHeadExistingAllocationNode),
                    &allocations(out.pHeadRecentFreedAllocationNode),
                )),
                Ok(_) => lines.push("gpu_dred page_fault none".into()),
                Err(e) => lines.push(format!("gpu_dred page_fault unavailable ({:#010X})", e.code().0)),
            }
        }
    }

    /// The longest list walked: DRED keeps a bounded ring, this only guards
    /// against a corrupt list.
    const MAX_NODES: usize = 4096;

    unsafe fn name(a: *const u8, w: PCWSTR) -> String {
        unsafe {
            if !w.is_null() {
                return w.to_string().unwrap_or_default();
            }
            if !a.is_null() {
                return std::ffi::CStr::from_ptr(a.cast()).to_string_lossy().into_owned();
            }
        }
        String::new()
    }

    unsafe fn crumbs(mut node: *const D3D12_AUTO_BREADCRUMB_NODE1) -> Vec<super::Crumbs> {
        let mut out = Vec::new();
        unsafe {
            while let Some(n) = node.as_ref() {
                if out.len() == MAX_NODES {
                    break;
                }
                let count = n.BreadcrumbCount as usize;
                let ops = if n.pCommandHistory.is_null() {
                    Vec::new()
                } else {
                    std::slice::from_raw_parts(n.pCommandHistory, count).iter().map(|op| op.0).collect()
                };
                let completed = n.pLastBreadcrumbValue.as_ref().copied().unwrap_or(0);
                let contexts = if n.pBreadcrumbContexts.is_null() {
                    Vec::new()
                } else {
                    std::slice::from_raw_parts(n.pBreadcrumbContexts, n.BreadcrumbContextsCount as usize)
                        .iter()
                        .map(|c| (c.BreadcrumbIndex, name(std::ptr::null(), c.pContextString)))
                        .collect()
                };
                out.push(super::Crumbs {
                    queue: name(n.pCommandQueueDebugNameA, n.pCommandQueueDebugNameW),
                    list: name(n.pCommandListDebugNameA, n.pCommandListDebugNameW),
                    completed,
                    ops,
                    contexts,
                });
                node = n.pNext;
            }
        }
        out
    }

    unsafe fn allocations(mut node: *const D3D12_DRED_ALLOCATION_NODE1) -> Vec<super::Allocation> {
        let mut out = Vec::new();
        unsafe {
            while let Some(n) = node.as_ref() {
                if out.len() == MAX_NODES {
                    break;
                }
                out.push(super::Allocation { name: name(n.ObjectNameA, n.ObjectNameW), kind: n.AllocationType.0 });
                node = n.pNext;
            }
        }
        out
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn enable() -> String {
        "unavailable (not Windows)".into()
    }
}

/// Removes the DX12 device the probe holds, through the driver's own path
/// (`GRID_SIMULATE_DEVICE_LOST=remove:FRAMES`). False on other backends.
pub fn remove_device(probe: &Probe) -> bool {
    #[cfg(windows)]
    if let Some(device) = &probe.d3d12 {
        return imp::remove(device);
    }
    let _ = probe;
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breadcrumbs_show_the_unfinished_list_around_its_first_open_op() {
        let done = Crumbs { list: "copy".into(), completed: 2, ops: vec![7, 7], ..Default::default() };
        let hung = Crumbs {
            queue: "queue".into(),
            list: "main_opaque_pass_3d".into(),
            completed: 9,
            ops: vec![46, 15, 39, 4, 4, 4, 4, 4, 4, 4, 4, 4, 15, 20],
            contexts: vec![(1, "shadow".into()), (8, "crowd".into())],
        };
        let lines = breadcrumb_lines(&[done, hung]);
        assert_eq!(lines[0], "gpu_dred breadcrumbs lists=2 unfinished=1");
        assert!(lines[1].contains("list=\"main_opaque_pass_3d\" completed=9/14"), "{}", lines[1]);
        let open: Vec<&String> = lines.iter().filter(|l| l.contains("first not completed")).collect();
        assert_eq!(open.len(), 1);
        assert_eq!(open[0], "gpu_dred op 9 DrawIndexedInstanced marker=\"crowd\" <- first not completed");
        // Six before and six after the open operation, clipped at the end.
        assert!(lines.iter().any(|l| l.starts_with("gpu_dred op 3 ")));
        assert!(!lines.iter().any(|l| l.starts_with("gpu_dred op 2 ")));
        assert!(lines.last().unwrap().starts_with("gpu_dred op 13 EndSubmission"));
    }

    #[test]
    fn page_faults_list_both_allocation_kinds() {
        let lines = page_fault_lines(
            0x1234_0000,
            &[Allocation { name: "crowd_cards".into(), kind: 34 }],
            &[Allocation { name: String::new(), kind: 25 }],
        );
        assert_eq!(lines[0], "gpu_dred page_fault va=0x0000000012340000 existing=1 recently_freed=1");
        assert_eq!(lines[1], "gpu_dred allocation existing Resource \"crowd_cards\"");
        assert_eq!(lines[2], "gpu_dred allocation freed Heap \"\"");
    }

    #[test]
    fn names_cover_unknown_values() {
        assert_eq!(op_name(17), "Present");
        assert_eq!(op_name(48), "SetProgram");
        assert_eq!(op_name(99), "op99");
        assert_eq!(op_name(-1), "op-1");
        assert_eq!(allocation_name(34), "Resource");
        assert_eq!(allocation_name(-1), "type-1");
        assert_eq!(removed_reason_name(0x887A_0006_u32 as i32), "DXGI_ERROR_DEVICE_HUNG");
        assert_eq!(device_state_name(7), "page_fault");
    }
}
