//! After a lost GPU device: a report for the player and a safer next start
//! (backlog row 198, GitHub issue 103).
//!
//! When `gpu_loss` ends the process after a loss it writes
//! [`REPORT_FILE`] into the data folder ([`write_report`]): the time, the
//! revision, the backend that was lost, the exit line, the driver's report
//! (`gpu_dred`: the adapter, on DX12 the removed reason and DRED) and the
//! run log's path. A player who started the game without a terminal also gets
//! a message box that names the file ([`tell_player`], Windows); every other
//! start prints the same text to its log.
//!
//! The next start of the same revision reads the report once per process
//! ([`recovery`]) and picks a safer path through the normal settings:
//! - when the game chose the backend itself (no `WGPU_BACKEND`), it leaves
//!   every backend that was lost out of the render backends, if another
//!   primary backend (Vulkan, Metal, DX12) of this PC has a GPU adapter
//!   (`texture_upload::render_creation`);
//! - otherwise (the player chose the backend, or no other backend has an
//!   adapter) it starts with [`SAFE_SETTINGS`] layered over the settings
//!   files, as a command-line override is (`settings::read`).
//!
//! The choice stays until the player deletes the report or runs another
//! revision (an update can fix the cause), and every start that uses it says
//! so in a `gpu_recovery` log line. One path for every GPU and backend.
//! Developer builds write the report but apply it only with
//! `GRID_GPU_RECOVERY=on`, so a loss in a gate or soak cannot move later runs
//! of the same checkout to another backend.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The report's name in the data folder.
pub const REPORT_FILE: &str = "gpu-device-lost.txt";

/// Settings layered over the files when no other backend is left: no sun
/// shadows and the original's Low graphics preset.
pub const SAFE_SETTINGS: &str = "[video]\nshadows = off\n[graphics]\ndetail = low\n";

/// What a previous report says.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Previous {
    pub revision: String,
    /// The lost backends, in wgpu's names (`Vulkan`, `Dx12`, ...).
    pub lost: Vec<String>,
}

/// Reads `revision=` and `lost_backends=` of a report.
pub fn parse(text: &str) -> Previous {
    let mut previous = Previous::default();
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("revision=") {
            previous.revision = value.trim().to_owned();
        } else if let Some(value) = line.strip_prefix("lost_backends=") {
            previous.lost = value.split(',').map(str::trim).filter(|b| !b.is_empty()).map(str::to_owned).collect();
        }
    }
    previous
}

/// The backend of a `gpu_loss_adapter backend=... ` line.
pub fn lost_backend(details: &[String]) -> Option<String> {
    details.iter().find_map(|line| {
        line.strip_prefix("gpu_loss_adapter ")?
            .split(' ')
            .find_map(|field| field.strip_prefix("backend="))
            .map(str::to_owned)
    })
}

/// The primary backends in the order of the answer's preference.
const PRIMARY: [(&str, wgpu::Backends); 3] = [
    ("Vulkan", wgpu::Backends::VULKAN),
    ("Metal", wgpu::Backends::METAL),
    ("Dx12", wgpu::Backends::DX12),
];

/// What this start does about a previous loss.
#[derive(Debug, PartialEq, Eq)]
pub enum Recovery {
    /// No report of this revision: the normal choice.
    Normal,
    /// Render only on `backends` (`use_` names them), leaving `lost` out.
    Avoid { lost: Vec<String>, use_: Vec<String>, backends: wgpu::Backends },
    /// Start with [`SAFE_SETTINGS`].
    SafeSettings { lost: Vec<String>, why: &'static str },
}

/// The decision for a report, this revision, whether the player chose the
/// backend (`WGPU_BACKEND`) and which primary backends have a GPU adapter.
pub fn decide(
    previous: Option<&Previous>,
    revision: &str,
    player_backend: bool,
    has_adapter: impl Fn(wgpu::Backends) -> bool,
) -> Recovery {
    let Some(previous) = previous.filter(|p| p.revision == revision && !p.lost.is_empty()) else {
        return Recovery::Normal;
    };
    let lost = previous.lost.clone();
    if player_backend {
        return Recovery::SafeSettings { lost, why: "the player chose the backend (WGPU_BACKEND)" };
    }
    let mut use_ = Vec::new();
    let mut backends = wgpu::Backends::empty();
    for (name, bit) in PRIMARY {
        if !lost.iter().any(|l| l == name) && has_adapter(bit) {
            use_.push(name.to_owned());
            backends |= bit;
        }
    }
    if backends.is_empty() {
        Recovery::SafeSettings { lost, why: "no other backend has a GPU adapter" }
    } else {
        Recovery::Avoid { lost, use_, backends }
    }
}

/// The log line of a decision.
pub fn line(recovery: &Recovery, report: &Path) -> Option<String> {
    let report = report.display();
    match recovery {
        Recovery::Normal => None,
        Recovery::Avoid { lost, use_, .. } => Some(format!(
            "gpu_recovery avoid={} use={} report={report} (delete it to return to the normal choice)",
            lost.join(","),
            use_.join(",")
        )),
        Recovery::SafeSettings { lost, why } => Some(format!(
            "gpu_recovery safe_settings shadows=off detail=low lost={} why=\"{why}\" report={report} (delete it to return to the normal settings)",
            lost.join(",")
        )),
    }
}

/// True when the backend has an adapter that is not a software renderer.
fn has_gpu_adapter(backends: wgpu::Backends) -> bool {
    let _turn = crate::start_watch::turn("graphics adapters");
    if !wgpu::Backends::all().contains(backends) || backends.is_empty() {
        return false;
    }
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = backends;
    let instance = wgpu::Instance::new(desc);
    bevy::tasks::block_on(instance.enumerate_adapters(backends))
        .iter()
        .any(|a| a.get_info().device_type != wgpu::DeviceType::Cpu)
}

/// This process's decision, made at its first call (settings or renderer)
/// from the report in `data_dir`.
pub fn recovery(data_dir: &Path) -> &'static Recovery {
    static DECISION: OnceLock<Recovery> = OnceLock::new();
    DECISION.get_or_init(|| {
        let path = data_dir.join(REPORT_FILE);
        let previous = std::fs::read_to_string(&path).ok().map(|text| parse(&text));
        let player_backend = std::env::var_os("WGPU_BACKEND").is_some();
        // Developer builds (gates, soaks, captures in `local/`) keep their
        // backend unless the smoke run asks for the player's behaviour.
        if crate::dev::ENABLED
            && previous.is_some()
            && crate::dev::var("GRID_GPU_RECOVERY").ok().as_deref() != Some("on")
        {
            println!("gpu_recovery skipped: developer build ({} exists; GRID_GPU_RECOVERY=on applies it)", path.display());
            return Recovery::Normal;
        }
        let decision = decide(previous.as_ref(), crate::BUILD_REVISION, player_backend, has_gpu_adapter);
        if let Some(line) = line(&decision, &path) {
            println!("{line}");
        } else if let Some(previous) = previous {
            println!(
                "gpu_recovery none: report {} is of revision {} (this is {})",
                path.display(),
                previous.revision,
                crate::BUILD_REVISION
            );
        }
        decision
    })
}

/// The report's text.
pub fn report_text(
    stamp: &str,
    revision: &str,
    lost: &[String],
    exit_line: &str,
    run_log: Option<&Path>,
    details: &[String],
) -> String {
    let log = run_log.map_or_else(|| "the terminal or file this run printed to".to_owned(), |p| p.display().to_string());
    let mut text = format!(
        "# DRIG lost its GPU device (backlog row 198). Attach this file and the run log to a report.\n\
         # The next start of this revision avoids the lost backend or uses safer settings;\n\
         # delete this file to return to the normal choice.\n\
         time_utc={stamp}\nrevision={revision}\nlost_backends={}\nrun_log={log}\nexit={exit_line}\n",
        lost.join(",")
    );
    for line in details {
        text.push_str(line);
        text.push('\n');
    }
    text
}

/// The backends of this loss and of earlier ones of the same revision.
fn lost_so_far(previous: Option<Previous>, revision: &str, backend: Option<String>) -> Vec<String> {
    let mut lost = previous.filter(|p| p.revision == revision).map(|p| p.lost).unwrap_or_default();
    if let Some(backend) = backend
        && !lost.contains(&backend)
    {
        lost.push(backend);
    }
    lost
}

/// Writes the report of `loss` into the data folder; its path, or None when
/// it could not be written (the log line says why).
pub fn write_report(loss: &crate::gpu_loss::Loss, exit_line: &str) -> Option<PathBuf> {
    let path = crate::settings::data_dir().join(REPORT_FILE);
    let details = loss.details();
    let previous = std::fs::read_to_string(&path).ok().map(|text| parse(&text));
    let lost = lost_so_far(previous, crate::BUILD_REVISION, lost_backend(&details));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let text = report_text(
        &crate::player::utc_stamp(now),
        crate::BUILD_REVISION,
        &lost,
        exit_line,
        crate::player::run_log_path(),
        &details,
    );
    match std::fs::write(&path, text) {
        Ok(()) => {
            eprintln!("gpu_loss_report path={}", path.display());
            Some(path)
        }
        Err(e) => {
            eprintln!("gpu_loss_report unwritten path={} error={e}", path.display());
            None
        }
    }
}

/// The text the player reads after a loss.
pub fn message(reason: &str, report: Option<&Path>, run_log: Option<&Path>) -> String {
    let mut text = format!(
        "DRIG stopped because the graphics driver lost the GPU device:\n{reason}\n\n\
         The next start uses a safer path: the other graphics backend if this PC has one, \
         otherwise reduced graphics (no shadows, low detail).\n"
    );
    if let Some(report) = report {
        text.push_str(&format!(
            "\nA report was saved to\n{}\nDelete it to return to the normal choice.\n",
            report.display()
        ));
    }
    if let Some(log) = run_log {
        text.push_str(&format!("\nRun log:\n{}\n", log.display()));
    }
    text.push_str("\nPlease attach both files when you report this problem.");
    text
}

/// Tells the player about the loss: a message box for a start without a
/// terminal (Windows), a log line otherwise.
pub fn tell_player(report: Option<&Path>, loss: &crate::gpu_loss::Loss) {
    let reason = loss.message().unwrap_or_else(|| "no reason given".into());
    let text = message(&reason, report, crate::player::run_log_path());
    if crate::player::started_without_terminal() && os::message_box("DRIG: GPU device lost", &text) {
        return;
    }
    for line in text.lines().filter(|l| !l.is_empty()) {
        eprintln!("gpu_loss_message {line}");
    }
}

#[cfg(not(target_os = "android"))]
pub(crate) use os::message_box;

#[cfg(windows)]
mod os {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(owner: *mut core::ffi::c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }

    /// A modal box with an OK button; false when it could not be shown.
    pub fn message_box(caption: &str, text: &str) -> bool {
        const MB_OK_ICONERROR_TOPMOST: u32 = 0x0000_0010 | 0x0004_0000;
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let (caption, text) = (wide(caption), wide(text));
        // SAFETY: two NUL-terminated UTF-16 strings that outlive the call; no owner window.
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), MB_OK_ICONERROR_TOPMOST) != 0 }
    }
}

#[cfg(not(windows))]
mod os {
    /// No dialog outside Windows: the log carries the message.
    pub fn message_box(_caption: &str, _text: &str) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn previous(revision: &str, lost: &[&str]) -> Previous {
        Previous { revision: revision.into(), lost: lost.iter().map(|s| (*s).to_owned()).collect() }
    }

    #[test]
    fn the_report_reads_back() {
        let details = vec![
            "gpu_loss_adapter backend=Dx12 name=\"GPU\" type=DiscreteGpu".to_owned(),
            "gpu_removed_reason hresult=0x887A0006 name=DXGI_ERROR_DEVICE_HUNG".to_owned(),
        ];
        assert_eq!(lost_backend(&details).as_deref(), Some("Dx12"));
        let lost = lost_so_far(Some(previous("abc", &["Vulkan"])), "abc", lost_backend(&details));
        assert_eq!(lost, ["Vulkan", "Dx12"]);
        let text = report_text("20261213T120000Z", "abc", &lost, "grid-app: lost", None, &details);
        assert_eq!(parse(&text), previous("abc", &["Vulkan", "Dx12"]));
        assert!(text.contains("gpu_removed_reason hresult=0x887A0006"), "{text}");
        // A report of another revision does not carry over.
        assert_eq!(lost_so_far(Some(previous("old", &["Vulkan"])), "abc", Some("Dx12".into())), ["Dx12"]);
        assert_eq!(lost_so_far(None, "abc", None), Vec::<String>::new());
    }

    #[test]
    fn the_next_start_avoids_the_lost_backend() {
        let windows = |b: wgpu::Backends| b == wgpu::Backends::VULKAN || b == wgpu::Backends::DX12;
        let vulkan_lost = previous("abc", &["Vulkan"]);
        assert_eq!(
            decide(Some(&vulkan_lost), "abc", false, windows),
            Recovery::Avoid { lost: vec!["Vulkan".into()], use_: vec!["Dx12".into()], backends: wgpu::Backends::DX12 }
        );
        let dx12_lost = previous("abc", &["Dx12"]);
        assert_eq!(
            decide(Some(&dx12_lost), "abc", false, windows),
            Recovery::Avoid { lost: vec!["Dx12".into()], use_: vec!["Vulkan".into()], backends: wgpu::Backends::VULKAN }
        );
    }

    #[test]
    fn safe_settings_when_no_backend_is_left_or_the_player_chose_one() {
        let windows = |b: wgpu::Backends| b == wgpu::Backends::VULKAN || b == wgpu::Backends::DX12;
        let both = previous("abc", &["Vulkan", "Dx12"]);
        assert!(matches!(decide(Some(&both), "abc", false, windows), Recovery::SafeSettings { .. }));
        // Linux or Android: Vulkan is the only primary backend.
        let vulkan_only = |b: wgpu::Backends| b == wgpu::Backends::VULKAN;
        assert!(matches!(
            decide(Some(&previous("abc", &["Vulkan"])), "abc", false, vulkan_only),
            Recovery::SafeSettings { why: "no other backend has a GPU adapter", .. }
        ));
        assert!(matches!(
            decide(Some(&previous("abc", &["Dx12"])), "abc", true, windows),
            Recovery::SafeSettings { why: "the player chose the backend (WGPU_BACKEND)", .. }
        ));
    }

    #[test]
    fn no_report_or_another_revision_keeps_the_normal_choice() {
        let any = |_: wgpu::Backends| true;
        assert_eq!(decide(None, "abc", false, any), Recovery::Normal);
        assert_eq!(decide(Some(&previous("old", &["Vulkan"])), "abc", false, any), Recovery::Normal);
        assert_eq!(decide(Some(&previous("abc", &[])), "abc", false, any), Recovery::Normal);
        assert_eq!(line(&Recovery::Normal, Path::new("r.txt")), None);
    }

    #[test]
    fn the_message_names_the_files() {
        let text = message("Unknown: hung", Some(Path::new("D/gpu-device-lost.txt")), Some(Path::new("D/playtest/drig.log")));
        assert!(text.contains("Unknown: hung") && text.contains("D/gpu-device-lost.txt") && text.contains("drig.log"), "{text}");
        let avoid = Recovery::Avoid { lost: vec!["Vulkan".into()], use_: vec!["Dx12".into()], backends: wgpu::Backends::DX12 };
        assert_eq!(
            line(&avoid, Path::new("r.txt")).as_deref(),
            Some("gpu_recovery avoid=Vulkan use=Dx12 report=r.txt (delete it to return to the normal choice)")
        );
    }

    #[test]
    fn the_safe_settings_parse() {
        let mut settings = crate::settings::Settings::new();
        settings.apply(SAFE_SETTINGS, Path::new(".")).expect("safe settings");
    }
}
