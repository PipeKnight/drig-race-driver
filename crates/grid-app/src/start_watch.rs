//! Deadlines for the waits of a starting game (backlog rows 526, 789, 887).
//!
//! Three starts on Windows (NVIDIA, Vulkan) stopped for good before the first
//! picture: one while the graphics adapters were listed, one after the first
//! `AdapterInfo` line, one after the second. Each time the loading screen and
//! the screen behind it were being built at the same time
//! (`front_end_host`), so two threads were in the driver's setup together.
//! No stack of such a start exists yet, so the driver as the cause is an
//! inference. That this overlap is unsafe is measured: on Linux [`probe`]
//! crashed in 5 of 11 processes with two threads at once (a call through a
//! null function pointer) and in none of 251 by turns.
//! Two measures, for every screen, GPU and system:
//!
//! - **One at a time.** Listing adapters and making a device (Vulkan loader,
//!   driver, its libraries) happens behind one gate ([`turn`]): the second
//!   thread waits until the first is done. [`around`] puts it around Bevy's
//!   `RenderPlugin`; the loading screen's first frames (window surface, swap
//!   chain) take a turn too, because the race's device is made beside them.
//! - **A deadline for every wait.** A thread that enters such a wait says so
//!   ([`begin`]) and a watch thread counts the seconds ([`Watch::tick`]):
//!   - [`Kind::Make`], adapters and devices: [`MAKE_LIMIT`];
//!   - [`Kind::Frame`], a screen's first frames (window surface, swap chain,
//!     first pipelines): [`FRAME_LIMIT`] seconds in a row in which the whole
//!     process computes almost nothing. Compiling shaders for minutes on a
//!     slow computer is no hang;
//!   - [`Kind::Loop`], window and event loop until the window shows: no host
//!     frame for [`LOOP_LIMIT`]. It ends the game only on Windows, where a
//!     hidden window gets its frames; another window system may hold them
//!     back, so there it is a line in the log;
//!   - [`Kind::Report`], a screen's whole build: only a line a minute.
//!
//!   The seconds are the watch's own, so a computer that sleeps in between
//!   does not count.
//!
//! At a deadline the log gets a `start_hang` line and the threads' state
//! (Windows: [`DUMP_FILE`] in the data folder, read by
//! `tools/dump_stacks.py`; Linux: a line per thread). Then the player build
//! starts the game once more; a second attempt that hangs too, and every
//! developer build (scripts want to see it), ends with a message and
//! [`START_HUNG`]. The process ends without its exit handlers: those wait for
//! the threads and library locks that hang.
//!
//! Developer switches: `GRID_SIMULATE_START_HANG=adapters|device|frame|loop`
//! (`device:1`: only in the first attempt), `GRID_START_LIMIT=SECONDS` for
//! every deadline, `GRID_START_RETRY=1` for the player build's second attempt,
//! `GRID_START_PROBE=both|turns` for [`probe`] (`tools/start_loop.py --probe`).

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::ThreadId;
use std::time::Duration;

/// Exit code of a start that hung (the lost device has 30, `gpu_loss`).
pub const START_HUNG: i32 = 31;
/// The thread dump's name in the data folder.
pub const DUMP_FILE: &str = "start-hang.dmp";
/// Set for the second attempt's process.
const ATTEMPT: &str = "GRID_START_ATTEMPT";

/// Seconds for listing the adapters or making a device; both take less than
/// two on every computer measured.
const MAKE_LIMIT: u32 = 90;
/// Idle seconds in a row for a first frame.
const FRAME_LIMIT: u32 = 45;
/// Seconds without a host frame before the window shows.
const LOOP_LIMIT: u32 = 60;
/// Processor time in one second below which the process counts as idle
/// (sound and the watch itself go on during a hang).
const IDLE_CPU: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Make,
    Frame,
    Loop,
    Report,
}

#[derive(Clone, Debug)]
struct Wait {
    id: u64,
    kind: Kind,
    what: String,
    thread: String,
    /// Seconds since it began, or since the last [`Waiting::beat`].
    seconds: u32,
    /// Idle seconds in a row.
    idle: u32,
}

/// The waits going on now.
#[derive(Default)]
struct Watch {
    waits: Vec<Wait>,
    next: u64,
    /// `GRID_START_LIMIT`.
    limit: Option<u32>,
    /// Whether [`Kind::Loop`]'s deadline ends the game.
    ends_loop: bool,
    running: bool,
}

/// What one second of the watch found.
#[derive(Debug, PartialEq)]
enum Found {
    Hung { what: String, thread: String, seconds: u32 },
    /// The same where it may be no hang; once per wait.
    Suspicious { what: String, seconds: u32 },
    StillBuilding { what: String, seconds: u32 },
}

impl Watch {
    fn begin(&mut self, kind: Kind, what: String, thread: String) -> u64 {
        self.next += 1;
        self.waits.push(Wait { id: self.next, kind, what, thread, seconds: 0, idle: 0 });
        self.next
    }

    /// One second passed in which the process used `cpu` seconds of processor
    /// time.
    fn tick(&mut self, cpu: f64) -> Vec<Found> {
        // The event loop waits for a frame it is drawing.
        let drawing = self.waits.iter().any(|w| w.kind == Kind::Frame);
        let mut found = Vec::new();
        for wait in &mut self.waits {
            if wait.kind == Kind::Loop && drawing {
                wait.seconds = 0;
                continue;
            }
            wait.seconds += 1;
            wait.idle = if cpu < IDLE_CPU { wait.idle + 1 } else { 0 };
            let (counted, limit) = match wait.kind {
                Kind::Make => (wait.seconds, MAKE_LIMIT),
                Kind::Frame => (wait.idle, FRAME_LIMIT),
                Kind::Loop => (wait.seconds, LOOP_LIMIT),
                Kind::Report => {
                    if wait.seconds % 60 == 0 {
                        found.push(Found::StillBuilding { what: wait.what.clone(), seconds: wait.seconds });
                    }
                    continue;
                }
            };
            let limit = self.limit.unwrap_or(limit);
            if counted >= limit && wait.kind == Kind::Loop && !self.ends_loop {
                if counted == limit {
                    found.push(Found::Suspicious { what: wait.what.clone(), seconds: wait.seconds });
                }
            } else if counted >= limit {
                found.push(Found::Hung { what: wait.what.clone(), thread: wait.thread.clone(), seconds: wait.seconds });
            }
        }
        found
    }
}

static WATCH: Mutex<Watch> = Mutex::new(Watch { waits: Vec::new(), next: 0, limit: None, ends_loop: cfg!(windows), running: false });
static BEGAN: Condvar = Condvar::new();

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A wait that ends when this is dropped.
pub struct Waiting(u64);

impl Waiting {
    /// The wait goes on, but something happened: its seconds start again.
    pub fn beat(&self) {
        if let Some(wait) = lock(&WATCH).waits.iter_mut().find(|w| w.id == self.0) {
            (wait.seconds, wait.idle) = (0, 0);
        }
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        lock(&WATCH).waits.retain(|w| w.id != self.0);
    }
}

/// Says that this thread now waits for `what`.
pub fn begin(kind: Kind, what: impl Into<String>) -> Waiting {
    let thread = std::thread::current().name().unwrap_or("?").to_owned();
    let mut watch = lock(&WATCH);
    let id = watch.begin(kind, what.into(), thread);
    if !watch.running {
        watch.limit = crate::dev::var("GRID_START_LIMIT").ok().and_then(|v| v.parse().ok()).filter(|&s| s > 0);
        watch.running = std::thread::Builder::new().name("start_watch".into()).spawn(run).is_ok();
    }
    drop(watch);
    BEGAN.notify_all();
    Waiting(id)
}

/// The watch thread: asleep while nothing waits.
fn run() {
    let mut cpu = cpu_seconds();
    loop {
        drop(BEGAN.wait_while(lock(&WATCH), |w| w.waits.is_empty()).unwrap_or_else(PoisonError::into_inner));
        std::thread::sleep(Duration::from_secs(1));
        let now = cpu_seconds();
        let found = lock(&WATCH).tick(now - cpu);
        cpu = now;
        for found in found {
            match found {
                Found::StillBuilding { what, seconds } => {
                    println!("start_watch version=1 event=still_building what={what:?} seconds={seconds}");
                }
                Found::Suspicious { what, seconds } => {
                    eprintln!("start_watch version=1 event=no_answer what={what:?} seconds={seconds}");
                }
                Found::Hung { what, thread, seconds } => hung(&what, &thread, seconds),
            }
        }
    }
}

/// The gate's holder.
static GATE: Mutex<Option<ThreadId>> = Mutex::new(None);
static FREED: Condvar = Condvar::new();

/// This thread's turn in the graphics driver's setup, until it is dropped.
pub struct Turn {
    /// False for a turn inside another one of the same thread.
    outermost: bool,
    _waiting: Waiting,
}

impl Drop for Turn {
    fn drop(&mut self) {
        if self.outermost {
            *lock(&GATE) = None;
            FREED.notify_one();
        }
    }
}

/// Waits until no other thread lists adapters or makes a device, then takes
/// the turn. That wait needs no deadline of its own: the thread that has the
/// turn has one.
pub fn turn(what: &str) -> Turn {
    turn_as(Kind::Make, what)
}

/// [`turn`] with another deadline than a device's.
pub fn turn_as(kind: Kind, what: &str) -> Turn {
    let me = std::thread::current().id();
    let mut holder = lock(&GATE);
    let outermost = *holder != Some(me);
    if outermost {
        holder = FREED.wait_while(holder, |h| h.is_some()).unwrap_or_else(PoisonError::into_inner);
        *holder = Some(me);
    }
    drop(holder);
    Turn { outermost, _waiting: begin(kind, what) }
}

/// The turn while Bevy's `RenderPlugin` builds, which lists the adapters and
/// makes the device before it returns.
#[derive(Resource)]
struct DeviceTurn {
    _turn: Turn,
}

struct TakeTurn;
struct GiveTurn;

impl Plugin for TakeTurn {
    fn build(&self, app: &mut App) {
        app.insert_resource(DeviceTurn { _turn: turn("graphics device") });
        simulate("device");
    }
}

impl Plugin for GiveTurn {
    fn build(&self, app: &mut App) {
        app.world_mut().remove_resource::<DeviceTurn>();
    }
}

/// `plugins` with the gate and the deadline around its renderer.
pub(crate) fn around(plugins: PluginGroupBuilder) -> PluginGroupBuilder {
    plugins
        .add_before::<bevy::render::RenderPlugin>(TakeTurn)
        .add_after::<bevy::render::RenderPlugin>(GiveTurn)
}

/// `GRID_START_PROBE`: only the graphics setup of a start, then the end of
/// the process: two threads that each list the adapters, drop that instance
/// and make a device, `both` at once as before the gate or by `turns`.
/// Many starts a second instead of one in five, to look for the driver's hang.
#[cfg(not(target_os = "android"))]
pub(crate) fn probe() {
    let Ok(mode) = crate::dev::var("GRID_START_PROBE") else { return };
    let made: Vec<_> = (0..2)
        .map(|_| {
            let turns = mode == "turns";
            std::thread::spawn(move || {
                let _turn = turns.then(|| turn("start probe"));
                let list = || {
                    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
                    desc.backends = wgpu::Backends::VULKAN;
                    let instance = wgpu::Instance::new(desc);
                    let adapters = bevy::tasks::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN));
                    (instance, adapters)
                };
                drop(list());
                let (_instance, adapters) = list();
                adapters.first().is_some_and(|adapter| {
                    let desc = wgpu::DeviceDescriptor {
                        required_features: adapter.features() - wgpu::Features::all_experimental_mask(),
                        required_limits: adapter.limits(),
                        ..default()
                    };
                    bevy::tasks::block_on(adapter.request_device(&desc)).is_ok()
                })
            })
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|thread| thread.join().unwrap_or(false))
        .collect();
    println!("start_probe version=1 mode={mode} devices={}", made.iter().filter(|m| **m).count());
    crate::log_out::exit(i32::from(made.contains(&false)));
}

fn attempt() -> u32 {
    std::env::var(ATTEMPT).ok().and_then(|v| v.parse().ok()).unwrap_or(1)
}

/// `GRID_SIMULATE_START_HANG`: never returns when it names `place`.
pub(crate) fn simulate(place: &str) {
    if crate::dev::var("GRID_SIMULATE_START_HANG").is_ok_and(|v| simulated(&v, place, attempt())) {
        eprintln!("start_hang_simulated place={place}");
        loop {
            std::thread::park();
        }
    }
}

/// `PLACE` or `PLACE:ATTEMPT`.
fn simulated(value: &str, place: &str, attempt: u32) -> bool {
    match value.split_once(':') {
        Some((name, only)) => name == place && only.parse() == Ok(attempt),
        None => value == place,
    }
}

/// Whether a hung start gets a second attempt.
fn retries(attempt: u32, developer: bool, asked: bool, android: bool) -> bool {
    attempt == 1 && !android && (!developer || asked)
}

/// The text the player reads when no attempt is left.
fn message(what: &str, dump: Option<&std::path::Path>, run_log: Option<&std::path::Path>) -> String {
    let mut text = format!(
        "DRIG could not start: the graphics driver did not answer ({what}).\n\n\
         Please start the game again. If this happens every time, restart the computer, \
         update the graphics driver and close programs that draw over games (overlays, recorders).\n"
    );
    for (name, path) in [("Run log", run_log), ("State of the threads", dump)] {
        if let Some(path) = path {
            text.push_str(&format!("\n{name}:\n{}\n", path.display()));
        }
    }
    text.push_str(if run_log.is_some() || dump.is_some() {
        "\nPlease attach these files when you report this problem."
    } else {
        "\nPlease attach this output when you report this problem."
    });
    text
}

/// A wait passed its deadline: writes down what is known, then a second
/// attempt or the message, and the end of this process.
fn hung(what: &str, thread: &str, seconds: u32) -> ! {
    let attempt = attempt();
    let retry = retries(
        attempt,
        crate::dev::ENABLED,
        crate::dev::var("GRID_START_RETRY").is_ok_and(|v| v == "1"),
        cfg!(target_os = "android"),
    );
    // Any of these steps can meet the lock the hung thread holds (output,
    // the library loader's, the heap's), so they run beside a time limit.
    let line = format!("start_hang version=1 wait={what:?} thread={thread:?} seconds={seconds} attempt={attempt} retry={retry}");
    within(Duration::from_secs(5), move || {
        eprintln!("{line}");
        crate::log_out::flush();
    });
    let dump = within(Duration::from_secs(10), || os::save_threads(&crate::settings::data_dir().join(DUMP_FILE))).flatten();
    if retry && within(Duration::from_secs(10), start_again).unwrap_or(false) {
        os::end(0);
    }
    let text = message(what, dump.as_deref(), crate::player::run_log_path());
    #[cfg(target_os = "android")]
    {
        crate::android::fatal(&text);
        std::thread::sleep(Duration::from_millis(500));
    }
    #[cfg(not(target_os = "android"))]
    within(Duration::from_secs(600), move || {
        if !(crate::player::started_without_terminal() && crate::gpu_recovery::message_box("DRIG could not start", &text)) {
            for line in text.lines().filter(|l| !l.is_empty()) {
                eprintln!("start_hang_message {line}");
            }
        }
        crate::log_out::flush();
    });
    os::end(START_HUNG)
}

/// `work`'s result, or None when it takes longer than `limit`.
fn within<T: Send + 'static>(limit: Duration, work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new().name("start_hang".into()).spawn(move || tx.send(work())).ok()?;
    rx.recv_timeout(limit).ok()
}

/// The same program with the same words once more; false when it did not start.
fn start_again() -> bool {
    #[cfg(target_os = "android")]
    return false;
    #[cfg(not(target_os = "android"))]
    {
        let Ok(exe) = std::env::current_exe() else { return false };
        let mut command = std::process::Command::new(exe);
        command.args(std::env::args_os().skip(1)).env(ATTEMPT, (attempt() + 1).to_string());
        let started = crate::output_relay::outlives(&mut command).spawn();
        eprintln!("start_hang second_attempt={}", started.is_ok());
        started.is_ok()
    }
}

/// Processor time of the whole process so far.
#[cfg(unix)]
fn cpu_seconds() -> f64 {
    // SAFETY: getrusage fills the zeroed struct it is given.
    unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &mut usage);
        let seconds = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 * 1e-6;
        seconds(usage.ru_utime) + seconds(usage.ru_stime)
    }
}

#[cfg(windows)]
fn cpu_seconds() -> f64 {
    crate::win32::process_ticks().unwrap_or(0) as f64 * 1e-7
}

#[cfg(windows)]
mod os {
    use std::os::windows::io::AsRawHandle;
    use std::path::{Path, PathBuf};

    use crate::win32::{GetCurrentProcess, GetProcAddress};

    type Handle = *mut core::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn TerminateProcess(process: isize, code: u32) -> i32;
        fn LoadLibraryW(name: *const u16) -> Handle;
    }

    type WriteDump = unsafe extern "system" fn(isize, u32, Handle, u32, Handle, Handle, Handle) -> i32;
    /// `MiniDumpWithThreadInfo`: stacks, modules and thread times, no heap.
    const WITH_THREAD_INFO: u32 = 0x1000;

    /// The stacks of all threads as a minidump.
    pub fn save_threads(path: &Path) -> Option<PathBuf> {
        let name: Vec<u16> = "dbghelp.dll".encode_utf16().chain(Some(0)).collect();
        // SAFETY: a system library's documented export, called with its
        // documented signature on this process and an open file.
        let ok = unsafe {
            let module = LoadLibraryW(name.as_ptr());
            if module.is_null() {
                return None;
            }
            let write = GetProcAddress(module, c"MiniDumpWriteDump".as_ptr());
            if write.is_null() {
                return None;
            }
            let write = std::mem::transmute::<Handle, WriteDump>(write);
            let file = std::fs::File::create(path).ok()?;
            let none = std::ptr::null_mut();
            write(GetCurrentProcess(), std::process::id(), file.as_raw_handle(), WITH_THREAD_INFO, none, none, none) != 0
        };
        eprintln!("start_hang threads={} path={}", if ok { "saved" } else { "failed" }, path.display());
        ok.then(|| path.to_path_buf())
    }

    /// Ends this process at once, without DLL notifications, which would
    /// wait for the loader's lock.
    pub fn end(code: i32) -> ! {
        // SAFETY: this process; the call does not return.
        unsafe { TerminateProcess(GetCurrentProcess(), code as u32) };
        std::process::abort()
    }
}

#[cfg(unix)]
pub(crate) mod os {
    use std::path::{Path, PathBuf};

    /// Every thread's name and the kernel function it sleeps in, to the log.
    pub fn save_threads(_path: &Path) -> Option<PathBuf> {
        for task in std::fs::read_dir("/proc/self/task").into_iter().flatten().flatten() {
            let read = |name: &str| std::fs::read_to_string(task.path().join(name)).unwrap_or_default();
            eprintln!(
                "start_hang_thread id={} name={:?} waits_in={:?}",
                task.file_name().display(),
                read("comm").trim(),
                read("wchan").trim()
            );
        }
        None
    }

    /// Ends this process at once, without exit handlers.
    pub fn end(code: i32) -> ! {
        // SAFETY: async-signal-safe and does not return.
        unsafe { libc::_exit(code) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hung_after(watch: &mut Watch, cpu: f64, seconds: u32) -> Option<u32> {
        (1..=seconds).find(|_| watch.tick(cpu).iter().any(|f| matches!(f, Found::Hung { .. })))
    }

    #[cfg(windows)]
    #[test]
    fn a_dump_of_the_threads_is_written() {
        let path = std::env::temp_dir().join(format!("drig-start-dump-{}.dmp", std::process::id()));
        let saved = os::save_threads(&path);
        let start = std::fs::read(&path).unwrap_or_default();
        let _ = std::fs::remove_file(&path);
        assert!(saved.is_some() && start.starts_with(b"MDMP"));
        assert!(cpu_seconds() > 0.);
    }

    #[test]
    fn a_device_has_a_deadline_however_busy_the_process_is() {
        for cpu in [0., 8.] {
            let mut watch = Watch::default();
            watch.begin(Kind::Make, "graphics device".into(), "t".into());
            assert_eq!(hung_after(&mut watch, cpu, 1000), Some(MAKE_LIMIT));
        }
    }

    #[test]
    fn a_first_frame_hangs_only_while_nothing_computes() {
        let mut watch = Watch::default();
        watch.begin(Kind::Frame, "first frame".into(), "t".into());
        assert_eq!(hung_after(&mut watch, 1., 3600), None, "shaders compile");
        assert_eq!(hung_after(&mut watch, 0.02, FRAME_LIMIT - 1), None);
        assert_eq!(hung_after(&mut watch, 1., 1), None, "a busy second starts the count again");
        assert_eq!(hung_after(&mut watch, 0.02, 1000), Some(FRAME_LIMIT));
    }

    #[test]
    fn the_event_loop_may_wait_for_the_frame_it_draws() {
        let mut watch = Watch { ends_loop: true, ..default() };
        watch.begin(Kind::Loop, "window".into(), "t".into());
        let frame = watch.begin(Kind::Frame, "first frame".into(), "t".into());
        assert_eq!(hung_after(&mut watch, 1., 3600), None);
        watch.waits.retain(|w| w.id != frame);
        assert_eq!(hung_after(&mut watch, 1., 1000), Some(LOOP_LIMIT));
        let mut watch = Watch::default();
        watch.begin(Kind::Loop, "window".into(), "t".into());
        let lines: Vec<_> = (0..500).flat_map(|_| watch.tick(1.)).collect();
        assert_eq!(lines, [Found::Suspicious { what: "window".into(), seconds: LOOP_LIMIT }], "one line");
    }

    #[test]
    fn a_long_build_is_only_reported() {
        let mut watch = Watch::default();
        watch.begin(Kind::Report, "Race".into(), "t".into());
        let lines: Vec<_> = (0..180).flat_map(|_| watch.tick(0.)).collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[1], Found::StillBuilding { what: "Race".into(), seconds: 120 });
    }

    #[test]
    fn one_thread_at_a_time_and_none_inside_its_own_turn() {
        use std::sync::atomic::{AtomicU32, Ordering};
        static INSIDE: AtomicU32 = AtomicU32::new(0);
        let threads: Vec<_> = (0..8)
            .map(|_| {
                std::thread::spawn(|| {
                    for _ in 0..50 {
                        let _outer = turn("test");
                        assert_eq!(INSIDE.fetch_add(1, Ordering::SeqCst), 0);
                        drop(turn("inner"));
                        std::thread::yield_now();
                        assert_eq!(INSIDE.fetch_sub(1, Ordering::SeqCst), 1);
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
    }

    #[test]
    fn a_panic_gives_the_turn_back() {
        let _ = std::thread::spawn(|| {
            let mut app = App::new();
            TakeTurn.build(&mut app);
            std::panic::resume_unwind(Box::new("no adapter"));
        })
        .join();
        drop(turn("after the panic"));
    }

    #[test]
    fn who_gets_a_second_attempt() {
        assert!(retries(1, false, false, false), "the player build");
        assert!(!retries(2, false, false, false), "only one more");
        assert!(!retries(1, true, false, false) && retries(1, true, true, false), "developer builds on request");
        assert!(!retries(1, false, false, true), "an activity cannot start itself again");
        assert!(simulated("device", "device", 2) && simulated("device:1", "device", 1) && !simulated("device:1", "device", 2));
        assert!(!simulated("device", "frame", 1));
    }

    #[test]
    fn the_message_names_the_files_there_are() {
        let file = std::path::Path::new("D/start-hang.dmp");
        let with = message("graphics device", Some(file), None);
        assert!(with.contains("(graphics device)") && with.contains("D/start-hang.dmp") && with.ends_with("these files when you report this problem."));
        assert!(!with.contains("Run log"));
        assert!(message("graphics device", None, None).contains("attach this output"));
    }

    #[test]
    fn work_that_hangs_is_left_behind() {
        assert_eq!(within(Duration::from_secs(5), || 7), Some(7));
        let begun = std::time::Instant::now();
        assert_eq!(within(Duration::from_millis(50), || std::thread::sleep(Duration::from_secs(60))), None);
        assert!(begun.elapsed() < Duration::from_secs(30));
    }

    #[test]
    fn processor_time_moves_on() {
        let begun = cpu_seconds();
        let mut x = 1u64;
        while cpu_seconds() - begun < 0.02 {
            x = std::hint::black_box(x.wrapping_mul(31));
        }
    }
}
