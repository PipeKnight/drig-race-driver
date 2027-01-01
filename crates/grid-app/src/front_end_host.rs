//! The one-window front end (`grid-app --menu`, docs/FRONT_END_FLOW.md):
//! the event menu, the loading screen and the race in one process and one
//! window, Menu → Loading → Race → Loading → Menu, as the original's front
//! end and race share one window.
//!
//! - winit allows one event loop per process, so an outer host app owns the
//!   window and the event loop; it has no renderer (no wgpu backend) and no
//!   audio. Each screen is an inner Bevy app ([`hosted`]: no winit or log
//!   plugin) that the host builds on a background thread, attaches to the
//!   window and updates once per host frame. Leaving a screen drops its app:
//!   its world (entities, assets, GPU resources, audio sink) and its render
//!   thread go with it, so nothing carries from one race to the next.
//! - Attach: the inner primary window gets the outer window's raw handle
//!   (its renderer then creates its own surface on the same OS window), size,
//!   scale factor, focus and cursor position. Only one app may have a surface
//!   on the window, so the previous app is dropped before the next one's
//!   first update.
//! - Every host frame the outer window's input and window messages go to the
//!   attached app with the window entity remapped; size, focus and cursor go
//!   outer → inner (the user resizes the OS window), the title inner → outer
//!   (the race shows its status there). Close, create, destroy and file drop
//!   messages are not forwarded; closing the window sends the app an
//!   [`AppExit::Success`] and one last update, so its exit systems run
//!   (camera save, force feedback stop).
//! - Size (AUTHORED): an attached app's requested size (`[graphics]` width
//!   and height for the race, 1280x800 for the menu) is applied to the window
//!   unless the user resized it since the host last set it.
//! - The inner apps end as their own processes did: the menu with
//!   [`event_menu::MENU_GO`] (race) or success (Back: quit), the race with
//!   [`event_menu::BACK_TO_MENU`] or any other code, which ends the process.
//! - States for the screens built on this ([`FrontEnd`]) are kept in the host
//!   world; see docs/FRONT_END_FLOW.md "Port state machine".
//! - Home: the player start without flags ([`run_main_menu`]) and `--career`
//!   ([`run_career`]) keep the career screen as home, whose zone 1 is the
//!   original main menu (GRID World, Race Day, Exit); Race Day's Back returns
//!   there. `--menu` and Android keep Race Day as home and the top screen.
//! - `GRID_FRONT_END=processes` keeps the older one-process-per-screen
//!   supervisor (`event_menu::supervise`), a diagnostic path; its windows
//!   follow the same preferences (docs/FRONT_END_FLOW.md).
//! - A race started without the menu ([`run_race`], [`hosts_race`]): a
//!   desktop launcher's `--settings` race and every Android race start open
//!   the host at Loading → Race, so the window and the event loop run while
//!   the race builds (F1020: GameActivity's `surfaceCreated` waited for the
//!   whole race load).
//! - Android menu ([`hosts_menu`]): the event menu opens in the host too, so
//!   the menu, Loading and the race it starts share one activity, window and
//!   process; Continue and Back to menu switch apps here instead of
//!   restarting the activity (F1019's per-screen relaunch is gone).
//! - Window handle (Android): the native window goes on suspend and a new
//!   one comes on resume (bevy_winit removes and re-inserts the outer
//!   `RawHandleWrapper`); `follow_handle` passes that on to the attached
//!   app, whose renderer then drops and remakes its surface.
//! - Gamepads (AUTHORED): the host has the process's one gamepad backend
//!   (SDL on macOS, gilrs elsewhere; each gilrs instance leaves a thread behind when
//!   dropped, gilrs 0.11.2 `ff::server`) and forwards the pads' connection,
//!   button and axis messages to the attached app, each pad as an entity of
//!   that app. An app attached while a pad is connected gets its connection
//!   first, as gilrs reports the pads present at startup.
//! - GPU devices (AUTHORED): screens of one kind ([`Gpu`]) render with one
//!   device for the whole process, made by the first of them and reused
//!   (`RenderCreation::Manual`): each Vulkan device the NVIDIA driver makes
//!   leaves kernel objects behind when it is destroyed, so a device per
//!   screen grew the handle count with every race (docs/FRONT_END_FLOW.md section 5).
//! - Diagnostics `GRID_MENU_LOOPS=N` with `GRID_MENU_AUTO=TICKS`: the races
//!   end at the tick limit and go back to the menu; after N races the host
//!   prints the memory, handle and entity counts at each menu and a verdict
//!   (the smoke check that nothing grows from race to race).

use bevy::app::PluginGroupBuilder;
use bevy::render::settings::{RenderCreation, RenderResources};
use std::sync::Mutex;

/// The GPU device a hosted screen renders with: the menu and the loading
/// screen share one, the races another (the race's device settings and
/// DLAA's Vulkan extensions, `texture_upload::render_creation`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gpu {
    Ui,
    Race,
}

/// The device of each [`Gpu`] kind, once a screen of that kind made it.
static DEVICES: Mutex<Vec<(Gpu, RenderResources)>> = Mutex::new(Vec::new());

/// The plugin group of an app the front end hosts: the host owns the event
/// loop (winit), the global log subscriber and the gamepad backend;
/// the app renders with its kind's device if one was made ([`keep_device`]).
pub(crate) fn hosted(plugins: PluginGroupBuilder, gpu: Gpu) -> PluginGroupBuilder {
    let plugins = plugins
        .disable::<bevy::winit::WinitPlugin>()
        .disable::<bevy::log::LogPlugin>()
        .disable::<bevy::gilrs::GilrsPlugin>();
    let devices = DEVICES.lock().unwrap_or_else(|e| e.into_inner());
    match devices.iter().find(|(kind, _)| *kind == gpu) {
        // The other `RenderPlugin` settings of hosted apps are the defaults.
        Some((_, resources)) => plugins.set(bevy::render::RenderPlugin {
            render_creation: RenderCreation::Manual(resources.clone()),
            ..Default::default()
        }),
        None => plugins,
    }
}

/// How long a screen change waits for the work of the screen before; what is
/// not free then is freed at the next change.
const RECLAIM_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

/// Waits on every kept device so that wgpu frees what a dropped app left
/// (buffers, textures, pipelines): a kept device outlives its apps, and wgpu
/// reclaims dropped resources only when the device is polled.
pub(crate) fn reclaim_devices() {
    let devices = DEVICES.lock().unwrap_or_else(|e| e.into_inner());
    for (gpu, resources) in devices.iter() {
        let wait = bevy::render::render_resource::PollType::Wait { submission_index: None, timeout: Some(RECLAIM_LIMIT) };
        if let Err(error) = resources.0.poll(wait) {
            eprintln!("grid-app: polling the {gpu:?} device failed: {error}");
        }
    }
    drop(devices);
    release_heap();
}

/// How many arenas glibc's allocator may use.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const HEAP_ARENAS: i32 = 2;

/// Caps glibc's allocator arenas; called before the program starts a thread.
/// By default every thread gets an arena of its own (up to 8 per core), and
/// memory freed into one is reused only by the threads that share it. Each
/// race runs on new threads, so the arenas kept growing by hundreds of
/// megabytes per race while the live allocations stayed level (row 566).
/// `MALLOC_ARENA_MAX` in the environment wins; the developer switch
/// `GRID_HEAP_ARENAS` sets another number, 0 for glibc's own.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub(crate) fn cap_heap_arenas() {
    if std::env::var_os("MALLOC_ARENA_MAX").is_some() {
        return;
    }
    let arenas = crate::dev::var_os("GRID_HEAP_ARENAS")
        .and_then(|value| value.to_str()?.parse().ok())
        .unwrap_or(HEAP_ARENAS);
    if arenas > 0 {
        // SAFETY: glibc's own call; no other thread allocates yet.
        unsafe { libc::mallopt(libc::M_ARENA_MAX, arenas) };
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub(crate) fn cap_heap_arenas() {}

/// Gives the pages a dropped app left free in the C heap back to the system
/// (glibc keeps them for later allocations otherwise; row 566).
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn release_heap() {
    if crate::dev::var_os("GRID_HEAP_KEEP").is_some() {
        return;
    }
    let begun = std::time::Instant::now();
    // SAFETY: glibc's own call, safe from any thread; it only returns free pages.
    let released = unsafe { libc::malloc_trim(0) } == 1;
    println!(
        "front_end version=1 event=heap_trim released={released} ms={:.1}",
        begun.elapsed().as_secs_f64() * 1e3
    );
}

/// The same on Windows, for every heap of the process. `HeapCompact` after it
/// returned 10 MB more in a test and mainly corrected the heaps' "committed"
/// counter, which overstates what they hold; private bytes are the measure.
#[cfg(windows)]
fn release_heap() {
    #[repr(C)]
    struct OptimizeResources {
        version: u32,
        flags: u32,
    }
    /// `HeapOptimizeResources` of `HEAP_INFORMATION_CLASS`.
    const OPTIMIZE_RESOURCES: i32 = 3;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn HeapSetInformation(heap: isize, class: i32, info: *const OptimizeResources, size: usize) -> i32;
    }
    if crate::dev::var_os("GRID_HEAP_KEEP").is_some() {
        return;
    }
    let private = || crate::fixed_ticks::process_memory().map_or(0., |m| m.private as f64 / 1048576.);
    let before = private();
    let begun = std::time::Instant::now();
    let info = OptimizeResources { version: 1, flags: 0 };
    // SAFETY: the documented call with its own structure; no heap = all of them.
    unsafe { HeapSetInformation(0, OPTIMIZE_RESOURCES, &info, size_of_val(&info)) };
    let ms = begun.elapsed().as_secs_f64() * 1e3;
    println!(
        "front_end version=1 event=heap_trim private_mb={before:.0} released_mb={:.0} ms={ms:.1}",
        before - private()
    );
}

#[cfg(not(any(windows, all(target_os = "linux", target_env = "gnu"))))]
fn release_heap() {}

/// Keeps a built app's device for the next screens of its kind, if none is
/// kept yet. The device is in the app's worlds after its plugins' `finish`.
pub(crate) fn keep_device(gpu: Gpu, app: &bevy::app::App) {
    use bevy::render::renderer::{
        RenderAdapter, RenderAdapterInfo, RenderDevice, RenderInstance, RenderQueue,
    };
    let mut devices = DEVICES.lock().unwrap_or_else(|e| e.into_inner());
    if devices.iter().any(|(kind, _)| *kind == gpu) {
        return;
    }
    let main = app.world();
    let Some(render) = app.get_sub_app(bevy::render::RenderApp).map(|a| a.world()) else {
        return;
    };
    let (Some(device), Some(queue), Some(info), Some(adapter), Some(instance)) = (
        main.get_resource::<RenderDevice>(),
        main.get_resource::<RenderQueue>(),
        main.get_resource::<RenderAdapterInfo>(),
        main.get_resource::<RenderAdapter>(),
        render.get_resource::<RenderInstance>(),
    ) else {
        return;
    };
    #[cfg(feature = "dlaa")]
    let Some(vulkan) =
        render.get_resource::<bevy::render::renderer::raw_vulkan_init::AdditionalVulkanFeatures>()
    else {
        return;
    };
    devices.push((
        gpu,
        RenderResources(
            device.clone(),
            queue.clone(),
            info.clone(),
            adapter.clone(),
            instance.clone(),
            #[cfg(feature = "dlaa")]
            vulkan.clone(),
        ),
    ));
}

/// Flags that make a start no interactive race (an offscreen render, a
/// headless run, help, a geometry audit) or another screen.
const NOT_HOSTED: [&str; 7] = [
    "--render",
    "--headless",
    "--help",
    "--help-dev",
    "--geometry-ray",
    "--menu-screen",
    "--career-screen",
];

/// Whether this start's race runs in the host's window ([`run_race`]): every
/// race start on Android, and a desktop launcher's race (`--settings`
/// PROFILE); not the starts of [`NOT_HOSTED`], a race the process
/// supervisor started (`supervised`: its hand-off variables are set) or one
/// under `GRID_FRONT_END=processes` (`processes`). Other developer starts
/// (`--drive --route ...`) keep their own window.
pub fn hosts_race(args: &[String], android: bool, processes: bool, supervised: bool) -> bool {
    let excluded = args.iter().any(|a| {
        NOT_HOSTED
            .iter()
            .any(|flag| a == flag || a.strip_prefix(flag).is_some_and(|rest| rest.starts_with('=')))
    });
    let launcher = args.iter().any(|a| a == "--settings" || a.starts_with("--settings="));
    !excluded && !processes && !supervised && (android || launcher)
}

/// Whether a `--menu-screen` start opens the menu in the host ([`run`]):
/// on Android, where the menu, its races and Back to menu all run in one
/// activity; the desktop's `--menu-screen` is the process supervisor's
/// child, a window of its own.
pub fn hosts_menu(args: &[String], android: bool) -> bool {
    android && args.iter().any(|a| a == "--menu-screen")
}

/// [`hosts_race`] for this process: its platform and environment.
pub fn hosts_this_race(args: &[String]) -> bool {
    use crate::transition::{GO_ENV, HANDED_ENV, READY_ENV};
    let supervised = [GO_ENV, READY_ENV, HANDED_ENV]
        .iter()
        .any(|name| std::env::var_os(name).is_some());
    let processes = crate::dev::var("GRID_FRONT_END").is_ok_and(|v| v == "processes");
    hosts_race(args, cfg!(target_os = "android"), processes, supervised)
}

#[cfg(test)]
mod tests {
    use super::{hosts_menu, hosts_race};

    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn launcher_races_are_hosted_on_the_desktop() {
        assert!(hosts_race(&args("--settings p.ini"), false, false, false));
        assert!(hosts_race(&args("--settings=p.ini --aa fxaa"), false, false, false));
        // Developer starts without a profile keep their own window.
        assert!(!hosts_race(&args("--drive --route tracks/x"), false, false, false));
        assert!(!hosts_race(&[], false, false, false));
    }

    #[test]
    fn only_the_android_menu_is_hosted() {
        assert!(hosts_menu(&args("--menu-screen"), true));
        assert!(hosts_menu(&args("--menu-screen --data-dir d"), true));
        // The desktop's menu screen is a supervised child of its own.
        assert!(!hosts_menu(&args("--menu-screen"), false));
        assert!(!hosts_menu(&[], true));
        assert!(!hosts_menu(&args("--settings d/event-menu.ini --from-menu"), true));
        assert!(!hosts_menu(&args("--career-screen"), true));
    }

    #[test]
    fn every_android_race_start_is_hosted() {
        assert!(hosts_race(&[], true, false, false));
        assert!(hosts_race(&args("--settings d/event-menu.ini --from-menu"), true, false, false));
        // The bench (tools/android_bench.ps1).
        assert!(hosts_race(&args("--settings d/bench.ini --drive-ticks 600"), true, false, false));
    }

    #[test]
    fn non_races_and_supervised_races_are_not_hosted() {
        for line in [
            "--settings p.ini --render local/a.png",
            "--settings p.ini --render=local/a.png",
            "--settings p.ini --headless --drive --drive-ticks 10",
            "--settings p.ini --help",
            "--settings p.ini --geometry-ray 1,2",
            "--menu-screen",
            "--career-screen --settings p.ini",
        ] {
            assert!(!hosts_race(&args(line), false, false, false), "{line}");
            assert!(!hosts_race(&args(line), true, false, false), "{line}");
        }
        assert!(!hosts_race(&args("--settings p.ini"), false, true, false));
        assert!(!hosts_race(&args("--settings p.ini"), false, false, true));
        assert!(!hosts_race(&[], true, false, true));
    }
}

pub use host::*;

mod host {
    use crate::{event_menu, start_watch};
    use bevy::app::{AppExit, PluginsState};
    use bevy::ecs::schedule::MainThreadExecutor;
    use bevy::input::gamepad::{
        GamepadConnection, GamepadConnectionEvent, RawGamepadAxisChangedEvent,
        RawGamepadButtonChangedEvent, RawGamepadEvent,
    };
    use std::collections::HashMap;
    use bevy::prelude::*;
    use bevy::window::{
        ExitCondition, PrimaryWindow, RawHandleWrapper, RawHandleWrapperHolder, WindowEvent,
        WindowPosition,
    };
    use std::path::PathBuf;
    use std::sync::mpsc::{self, Receiver, TryRecvError};
    use std::time::{Duration, Instant};

    /// The shortest time the loading screen stays up, the stat panel's
    /// `on_time` minimum [D, docs/FRONT_END_FLOW.md section 2]: a fast load
    /// does not flash it.
    const LOADING_MIN: Duration = Duration::from_millis(800);

    /// The screen the window shows, for the screens built on the host (the
    /// main-menu shell). `Loading` while the next screen is built.
    #[derive(States, Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum FrontEnd {
        /// Before the first screen is attached.
        #[default]
        Starting,
        Menu,
        #[cfg(not(target_os = "android"))]
        Career,
        Loading,
        Race,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Screen {
        Menu,
        #[cfg(not(target_os = "android"))]
        Career,
        /// The loading screen (`loading_screen.rs`), shown while the next
        /// screen is built.
        Loading,
        Race,
    }

    impl Screen {
        fn gpu(self) -> super::Gpu {
            match self {
                Screen::Menu | Screen::Loading => super::Gpu::Ui,
                #[cfg(not(target_os = "android"))]
                Screen::Career => super::Gpu::Ui,
                Screen::Race => super::Gpu::Race,
            }
        }

        fn state(self) -> FrontEnd {
            match self {
                Screen::Menu => FrontEnd::Menu,
                #[cfg(not(target_os = "android"))]
                Screen::Career => FrontEnd::Career,
                Screen::Loading => FrontEnd::Loading,
                Screen::Race => FrontEnd::Race,
            }
        }
    }

    /// A built inner app, sent from the build thread.
    struct Built(App);
    // SAFETY: `App` is not `Send` only because its runner is a boxed
    // `FnOnce` without a `Send` bound; the runner is replaced with a
    // non-capturing function before sending. Its worlds are `Send`, and no
    // plugin of these apps (Bevy 0.19's and this crate's) inserts a
    // non-send resource, which would tie a world to its thread.
    unsafe impl Send for Built {}

    /// Builds a screen's app on a background thread up to its plugins'
    /// `finish`; `Host::attach` does the rest on the main thread.
    fn build(
        screen: Screen,
        args: Vec<String>,
        loading: Option<crate::loading_screen::CareerLoad>,
        film: Option<crate::film::Film>,
    ) -> Receiver<Result<Built, String>> {
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("front-end-build".into())
            .spawn(move || {
                let started = std::time::Instant::now();
                let _building = start_watch::begin(start_watch::Kind::Report, format!("{screen:?}"));
                let result = (|| -> Result<App, Box<dyn std::error::Error>> {
                    let mut app = match screen {
                        Screen::Menu => event_menu::screen_app(&args, true)?,
                        #[cfg(not(target_os = "android"))]
                        Screen::Career => crate::career_screen::screen_app(&args, true)?,
                        Screen::Loading => crate::loading_screen::app(&args, loading, film)?,
                        Screen::Race => crate::race_app(args, true)?
                            .ok_or("the race arguments start no race")?,
                    };
                    app.set_runner(|_| AppExit::Success);
                    while app.plugins_state() == PluginsState::Adding {
                        bevy::tasks::tick_global_task_pools_on_main_thread();
                        std::thread::yield_now();
                    }
                    // `cleanup` (the render thread) runs at attach, on the
                    // main thread (`Host::attach`).
                    // The driver's pipeline cache is opened here.
                    let finishing = start_watch::begin(start_watch::Kind::Frame, format!("graphics setup of {screen:?}"));
                    app.finish();
                    drop(finishing);
                    super::keep_device(screen.gpu(), &app);
                    Ok(app)
                })();
                println!(
                    "front_end version=1 event=built screen={screen:?} ok={} seconds={:.2}",
                    result.is_ok(),
                    started.elapsed().as_secs_f64()
                );
                let _ = tx.send(result.map(Built).map_err(|e| e.to_string()));
            });
        if let Err(error) = spawned {
            let (tx, rx2) = mpsc::channel();
            let _ = tx.send(Err(format!("cannot start the build thread: {error}")));
            return rx2;
        }
        rx
    }

    struct Shown {
        app: App,
        screen: Screen,
        /// The inner app's primary window.
        window: Entity,
        /// Exited: no more updates; kept on screen until the next one.
        frozen: bool,
        /// Host pad entity -> this app's entity for it.
        pads: HashMap<Entity, Entity>,
        /// The window handle the app has (`follow_handle`).
        handle: Option<RawHandleWrapper>,
        /// Updates so far, up to [`FIRST_FRAMES`].
        updates: u32,
        /// The loading screen's turn in the graphics setup, for its first
        /// [`SURFACE_FRAMES`]: the screen behind it makes its device now.
        turn: Option<start_watch::Turn>,
    }

    /// Updates until the render thread has made the window's surface and
    /// swap chain (it runs one frame behind).
    const SURFACE_FRAMES: u32 = 3;

    /// An app's updates that make its surface, swap chain and first pipelines,
    /// each with a deadline (`start_watch`).
    const FIRST_FRAMES: u32 = 10;

    struct Host {
        /// Flags every screen gets (`event_menu::passed_on`).
        flags: Vec<String>,
        dir: PathBuf,
        /// The screen Back returns to from the menu (desktop: the career screen's
        /// Back arm is the only reader; L11).
        #[cfg(not(target_os = "android"))]
        home: Screen,
        /// The child menu and any races it launches outlive the parent app.
        /// Restore its link, not an index into a potentially rebuilt button list.
        #[cfg(not(target_os = "android"))]
        parent_link: Option<String>,
        race_return: Screen,
        /// The race on its way plays a saved replay.
        playing_saved: bool,
        shown: Option<Shown>,
        building: Vec<(Screen, Receiver<Result<Built, String>>)>,
        /// Built, waiting to be attached.
        ready: Vec<(Screen, App)>,
        cloth_wind: Option<crate::route_cloth_live::SceneWind>,
        /// Plays on the next loading screen (film.rs).
        film: Option<crate::film::Film>,
        /// When the loading screen was attached.
        loading_since: Option<Instant>,
        /// The logical size the host last gave the window.
        adopted: Vec2,
        /// The player chose the window size or full screen (`--resolution`,
        /// `--fullscreen`, settings.ini [video]): screens do not resize it.
        fixed: bool,
        /// `GRID_SERIES_EXPERIMENTAL` was set by the user, not by the host.
        user_experimental: bool,
        loops: Option<Loops>,
        /// The launcher race that started this process, black until the
        /// window shows (`event_menu::spawn_menu`).
        outer: crate::transition::OuterReady,
        /// Inner updates drawn while the window is still hidden.
        hidden_frames: Option<u32>,
        /// Until the window shows: the host's frames have a deadline.
        opening: Option<start_watch::Waiting>,
    }

    /// `GRID_MENU_LOOPS`: races to run and the samples at each menu.
    struct Loops {
        races: u32,
        done: u32,
        samples: Vec<Sample>,
    }

    #[derive(Clone, Copy)]
    struct Sample {
        private_mb: f64,
        handles: u32,
        host_entities: usize,
        threads: u32,
    }

    /// Outer window and gamepad messages of this frame, for the attached
    /// app, and the pads connected now (host entity, connection).
    #[derive(Resource, Default)]
    struct Forward {
        window: Vec<WindowEvent>,
        pads: Vec<RawGamepadEvent>,
        connected: Vec<(Entity, GamepadConnection)>,
    }

    fn collect(
        mut events: MessageReader<WindowEvent>,
        mut pads: MessageReader<RawGamepadEvent>,
        mut forward: ResMut<Forward>,
    ) {
        forward.window.extend(events.read().cloned());
        for event in pads.read() {
            if let RawGamepadEvent::Connection(c) = event {
                forward.connected.retain(|(pad, _)| *pad != c.gamepad);
                if matches!(c.connection, GamepadConnection::Connected { .. }) {
                    forward.connected.push((c.gamepad, c.connection.clone()));
                }
            }
            forward.pads.push(event.clone());
        }
    }

    /// The menu first: `grid-app --menu ...` on the desktop, every menu
    /// start on Android ([`super::hosts_menu`]). Returns the exit code.
    pub fn run(args: &[String]) -> Result<i32, Box<dyn std::error::Error>> {
        open(args, event_menu::passed_on(args), Screen::Menu, Screen::Menu, None)
    }

    /// Opens GRID World and returns each career race to its saved event.
    #[cfg(not(target_os = "android"))]
    pub fn run_career(args: &[String]) -> Result<i32, Box<dyn std::error::Error>> {
        open(args, event_menu::passed_on(args), Screen::Career, Screen::Career, None)
    }

    /// The player start without flags (main.rs, player.rs): the original's
    /// main menu (the career screen's zone 1: GRID World, Race Day, Exit) is
    /// home. Race Day is one of its pages and Back there returns to it
    /// ([`event_menu::UNDER_MAIN_MENU`]); a quick start (`--race`,
    /// `--track`) opens Race Day first, which takes it. Returns the exit
    /// code.
    #[cfg(not(target_os = "android"))]
    pub fn run_main_menu(args: &[String]) -> Result<i32, Box<dyn std::error::Error>> {
        let first = if crate::player::quick_start_pending() {
            Screen::Menu
        } else {
            Screen::Career
        };
        open(args, event_menu::passed_on(args), Screen::Career, first, None)
    }

    /// A race started without the menu ([`super::hosts_race`]): the host
    /// opens at Loading → Race with `args` as the race's arguments, so the
    /// window and the event loop run while the race builds. Leaving to the
    /// menu (desktop) opens the menu here with the launcher's flags. Returns
    /// the exit code.
    pub fn run_race(args: &[String]) -> Result<i32, Box<dyn std::error::Error>> {
        open(args, event_menu::launcher_menu_flags(args), Screen::Menu, Screen::Menu, Some(args.to_vec()))
    }

    /// The host at `first` (or the race of `race`); `home` is the screen a
    /// Race Day Back (Career) or a race's Back to menu returns to.
    fn open(
        args: &[String],
        flags: Vec<String>,
        home: Screen,
        first: Screen,
        race: Option<Vec<String>>,
    ) -> Result<i32, Box<dyn std::error::Error>> {
        let dir = flags
            .windows(2)
            .rev()
            .find(|w| w[0] == "--data-dir")
            .map(|w| PathBuf::from(&w[1]))
            .unwrap_or_else(crate::settings::default_data_dir);
        let loops = if home == Screen::Menu {
            crate::dev::var("GRID_MENU_LOOPS")
                .ok()
                .and_then(|v| v.parse::<u32>().ok())
                .filter(|&n| n > 0)
        } else {
            None
        };
        if loops.is_some() && event_menu::auto_ticks().is_none() {
            return Err("GRID_MENU_LOOPS needs GRID_MENU_AUTO=TICKS".into());
        }
        // The player's window (player.rs, docs/SETTINGS.md section 6).
        #[cfg(not(target_os = "android"))]
        let (mode, resolution) = crate::settings::window_preferences(args, &dir);
        // Android: the window is the activity's surface (android_display.rs).
        #[cfg(target_os = "android")]
        let (mode, resolution): (Option<crate::settings::WindowMode>, Option<(u32, u32)>) = {
            let _ = args;
            (None, None)
        };
        let fullscreen = mode == Some(crate::settings::WindowMode::Fullscreen);
        let fixed = fullscreen || resolution.is_some() || cfg!(target_os = "android");
        let (shown, (width, height)) =
            crate::settings::window_shape(mode, resolution, crate::settings::WINDOW_SIZE);
        let size = Vec2::new(width as f32, height as f32);
        // The window opens hidden and shows once the first screen has drawn
        // ([`Host::reveal`]), so the desktop never shows the system's blank
        // (white) window while the screen loads (transition::window).
        // Started by a launcher race (the hand-off, docs/SCREEN_FLOW.md
        // section 2.3), it opens where the race's window was.
        let outer = crate::transition::OuterReady::from_env();
        let handed = outer.waiting();
        let hidden = crate::transition::starts_hidden(handed);
        let position = match crate::transition::window_at() {
            Some(at) if handed => WindowPosition::At(at),
            _ => WindowPosition::default(),
        };
        // Also the gamepad backend's and the window system's own start.
        let opening = (hidden && !cfg!(target_os = "android"))
            .then(|| start_watch::begin(start_watch::Kind::Loop, "window and event loop"));
        let mut app = App::new();
        // The host only owns the window, the event loop and the input
        // (gamepads included); the attached app renders. No renderer, assets
        // beyond the cursor's images or audio here (each logs or opens
        // devices).
        #[cfg(feature = "profile")]
        let log = bevy::log::LogPlugin {
            custom_layer: |_| Some(Box::new(crate::span_profile::SpanProfile)),
            ..default()
        };
        #[cfg(not(feature = "profile"))]
        let log = bevy::log::LogPlugin::default();
        app.add_plugins((
            bevy::app::PanicHandlerPlugin,
            log,
            bevy::app::TaskPoolPlugin::default(),
            bevy::diagnostic::FrameCountPlugin,
            bevy::time::TimePlugin,
            bevy::input::InputPlugin,
            WindowPlugin {
                primary_window: Some(Window {
                    title: "DRIG".into(),
                    resolution: (size.x as u32, size.y as u32).into(),
                    position,
                    visible: !hidden,
                    mode: shown,
                    ..default()
                }),
                exit_condition: ExitCondition::OnAllClosed,
                ..default()
            },
            bevy::a11y::AccessibilityPlugin,
            bevy::app::TerminalCtrlCHandlerPlugin,
            bevy::asset::AssetPlugin::default(),
            bevy::winit::WinitPlugin::default(),
            // Android: android_pad.rs reads the pads (MainActivity's PadBridge).
            #[cfg(not(any(target_os = "macos", target_os = "android")))]
            bevy::gilrs::GilrsPlugin,
            bevy::state::app::StatesPlugin,
        ))
        // The winit cursor system reads the image assets (custom cursors).
        .init_asset::<Image>()
        .init_state::<FrontEnd>()
        .init_resource::<Forward>()
        .add_systems(Update, (collect, drive).chain());
        #[cfg(target_os = "macos")]
        crate::macos_pad::install(&mut app);
        // The window follows the native surface; the attached app gets its
        // size from here (`sync_in`).
        #[cfg(target_os = "android")]
        app.add_systems(PreUpdate, crate::android_display::follow);
        let mut host = Host {
            flags,
            dir,
            #[cfg(not(target_os = "android"))]
            home,
            #[cfg(not(target_os = "android"))]
            parent_link: None,
            race_return: first,
            playing_saved: false,
            shown: None,
            building: Vec::new(),
            ready: Vec::new(),
            cloth_wind: None,
            film: None,
            loading_since: None,
            adopted: size,
            fixed,
            user_experimental: crate::dev::var_os("GRID_SERIES_EXPERIMENTAL").is_some(),
            loops: loops.map(|races| Loops {
                races,
                done: 0,
                samples: Vec::new(),
            }),
            outer,
            hidden_frames: hidden.then_some(0),
            opening,
        };
        // Race Day under the career screen's main menu: Back returns to it.
        #[cfg(not(target_os = "android"))]
        event_menu::UNDER_MAIN_MENU.store(home == Screen::Career, std::sync::atomic::Ordering::Relaxed);
        #[cfg(not(target_os = "android"))]
        if race.is_none() && first == Screen::Career {
            host.film = crate::settings::load(args).ok().and_then(|profile| crate::film::opening(&profile));
        }
        match race {
            Some(args) => host.build_screen(Screen::Race, args, None),
            // Diagnostics `GRID_CAREER_RETURN`: open as after the race whose
            // result waits in the data folder, for its reward pages.
            #[cfg(not(target_os = "android"))]
            None if first == Screen::Career && crate::dev::var_os("GRID_CAREER_RETURN").is_some() => host.return_to_career(true),
            None => host.start(first),
        }
        app.world_mut().insert_non_send(host);
        println!("front_end version=1 event=open window=one");
        start_watch::simulate("loop");
        Ok(match app.run() {
            AppExit::Success => 0,
            AppExit::Error(code) => i32::from(code.get()),
        })
    }

    /// The host's frame: finished builds, the attached app's update and the
    /// screen changes its exit asks for.
    fn drive(world: &mut World) {
        let (events, pads, connected) = {
            let mut forward = world.resource_mut::<Forward>();
            let window = std::mem::take(&mut forward.window);
            let pads = std::mem::take(&mut forward.pads);
            (window, pads, forward.connected.clone())
        };
        let Ok(outer) = world
            .query_filtered::<Entity, With<PrimaryWindow>>()
            .single(world)
        else {
            return;
        };
        let Some(mut host) = world.remove_non_send::<Host>() else {
            return;
        };
        if let Some(opening) = &host.opening {
            opening.beat();
        }
        let exit = host.frame(world, outer, &events, &pads, &connected);
        world.insert_non_send(host);
        if let Some(code) = exit {
            world.write_message(if code == 0 {
                AppExit::Success
            } else {
                AppExit::from_code(code.clamp(1, 255) as u8)
            });
        }
    }

    impl Host {
        #[cfg(not(target_os = "android"))]
        fn start_career_race(&mut self, direct_next_round: bool) {
            self.race_return = Screen::Career;
            let args = crate::career_screen::race_args(&self.dir, self.flags.clone());
            let first_race = crate::settings::load(&args).ok().and_then(|p| p.career_speech).is_some_and(|s| s.intro_race);
            self.film = (first_race && crate::film::wanted()).then_some(crate::film::FIRST_RACE);
            // Only Results → next round keeps the race-to-race loading phase.
            // Garage entry, including Resume, uses the facts page.
            let standings = direct_next_round
                .then(|| crate::career_screen::LoadingStandings::capture(&self.dir, false))
                .flatten();
            self.build_screen(Screen::Race, args, Some(crate::loading_screen::CareerLoad { exit: false, standings }));
        }

        /// The race leads back to the career, over the pages of a `finished`
        /// one's result.
        #[cfg(not(target_os = "android"))]
        fn return_to_career(&mut self, finished: bool) {
            let standings = finished.then(|| crate::career_screen::LoadingStandings::capture(&self.dir, true)).flatten();
            self.build_screen(Screen::Career, self.flags.clone(), Some(crate::loading_screen::CareerLoad { exit: true, standings }));
        }

        fn start(&mut self, screen: Screen) {
            let mut args = self.flags.clone();
            // A saved race the menu chose to play (replay/save.rs).
            let saved = (screen == Screen::Race).then(crate::replay::save::take_chosen).flatten();
            self.playing_saved = saved.is_some();
            if let Some(file) = saved {
                args.extend([crate::replay::file::FLAG.into(), file.display().to_string()]);
            } else if screen == Screen::Race {
                // An experimental series runs with the gate (none since F420).
                if !self.user_experimental {
                    if event_menu::experimental(&self.dir) {
                        // SAFETY: set on the main thread before the build
                        // thread starts; no thread reads the environment
                        // through C at this time (std's own lock covers Rust
                        // readers).
                        unsafe { std::env::set_var("GRID_SERIES_EXPERIMENTAL", "1") };
                    } else {
                        // SAFETY: as above.
                        unsafe { std::env::remove_var("GRID_SERIES_EXPERIMENTAL") };
                    }
                }
                args.push("--settings".into());
                args.push(self.dir.join(event_menu::PROFILE).display().to_string());
                args.push("--from-menu".into());
                if let Some(ticks) = event_menu::race_ticks() {
                    args.push("--drive-ticks".into());
                    args.push(ticks.to_string());
                }
            }
            self.build_screen(screen, args, None);
        }

        /// Builds `screen` with `args`, and the loading screen in front of it.
        fn build_screen(
            &mut self,
            screen: Screen,
            args: Vec<String>,
            loading: Option<crate::loading_screen::CareerLoad>,
        ) {
            println!("front_end version=1 event=build screen={screen:?}");
            // The loading screen and the screen behind it build at the same
            // time; the loading screen is small and attaches first.
            self.building
                .push((Screen::Loading, build(Screen::Loading, self.flags.clone(), loading, self.film.take())));
            self.building.push((screen, build(screen, args, None, None)));
        }

        /// Finished builds into `ready`. A failed loading screen is skipped
        /// (the next screen attaches without it); any other failure ends the
        /// process.
        fn poll_builds(&mut self) -> Result<(), String> {
            let mut index = 0;
            while index < self.building.len() {
                let screen = self.building[index].0;
                let result = match self.building[index].1.try_recv() {
                    Err(TryRecvError::Empty) => {
                        index += 1;
                        continue;
                    }
                    Ok(result) => result,
                    Err(TryRecvError::Disconnected) => Err("the build thread ended".into()),
                };
                self.building.remove(index);
                match result {
                    Ok(Built(app)) => self.ready.push((screen, app)),
                    Err(error) if screen == Screen::Loading => {
                        eprintln!("grid-app: no loading screen: {error}");
                    }
                    // A file or a car that is gone must not end the game.
                    Err(error) if screen == Screen::Race && self.playing_saved => {
                        eprintln!("grid-app: the saved replay cannot be played: {error}");
                        self.start(self.race_return);
                    }
                    // The other player did not come, or has other files: the
                    // page they met on says so.
                    #[cfg(not(target_os = "android"))]
                    Err(error) if screen == Screen::Race && crate::online::in_trouble() => {
                        eprintln!("grid-app: {error}");
                        self.building.push((Screen::Menu, build(Screen::Menu, self.flags.clone(), None, None)));
                    }
                    Err(error) => return Err(format!("the {screen:?} build failed: {error}")),
                }
            }
            Ok(())
        }

        /// The ready app to attach now, if any: the loading screen as soon as
        /// it is built; the next screen once no loading screen is still
        /// building and the shown one has been up for [`LOADING_MIN`].
        fn next_ready(&mut self) -> Option<(Screen, App)> {
            let take = |ready: &mut Vec<(Screen, App)>, i: usize| Some(ready.remove(i));
            if let Some(i) = self.ready.iter().position(|(s, _)| *s == Screen::Loading) {
                return take(&mut self.ready, i);
            }
            if self.building.iter().any(|(s, _)| *s == Screen::Loading) {
                return None;
            }
            let loading = self.shown.as_ref().filter(|s| s.screen == Screen::Loading);
            if loading.is_some_and(|s| {
                self.loading_since.is_some_and(|t| t.elapsed() < LOADING_MIN)
                    || !crate::loading_screen::ready(&s.app, LOADING_MIN.as_secs_f32())
            }) {
                return None;
            }
            let i = self.ready.iter().position(|(s, _)| *s != Screen::Loading)?;
            let (screen, app) = self.ready.remove(i);
            #[cfg(not(target_os = "android"))]
            let app = {
                let mut app = app;
                if screen == Screen::Career && let Some(loading) = loading {
                    crate::career_screen::skip_shown_rewards(&mut app, crate::loading_screen::shown_after_event(&loading.app));
                }
                app
            };
            Some((screen, app))
        }

        /// One host frame; `Some(code)` ends the process with that code.
        fn frame(
            &mut self,
            world: &mut World,
            outer: Entity,
            events: &[WindowEvent],
            pads: &[RawGamepadEvent],
            connected: &[(Entity, GamepadConnection)],
        ) -> Option<i32> {
            let closing = events
                .iter()
                .any(|e| matches!(e, WindowEvent::WindowCloseRequested(_)));
            if closing {
                if let Some(mut shown) = self.shown.take()
                    && !shown.frozen
                {
                    shown.app.world_mut().write_message(AppExit::Success);
                    shown.app.update();
                }
                println!("front_end version=1 event=close");
                return None;
            }
            if let Err(error) = self.poll_builds() {
                eprintln!("grid-app: {error}");
                return Some(1);
            }
            if let Some(handle) = world.get::<RawHandleWrapper>(outer).cloned()
                && let Some((screen, app)) = self.next_ready()
            {
                self.loading_since = (screen == Screen::Loading).then(Instant::now);
                // The old app's surface goes before the new one's is made.
                self.shown = None;
                super::reclaim_devices();
                match self.attach(world, outer, handle, screen, app, connected) {
                    Ok(shown) => self.shown = Some(shown),
                    Err(error) => {
                        eprintln!("grid-app: {error}");
                        return Some(1);
                    }
                }
                if screen == Screen::Menu
                    && let Some(code) = self.sample(world)
                {
                    return Some(code);
                }
            }
            let shown = self.shown.as_mut()?;
            if shown.frozen {
                return None;
            }
            follow_handle(world, outer, shown);
            forward(shown.app.world_mut(), shown.window, events);
            forward_pads(world, shown, pads);
            sync_in(world, outer, shown, events);
            let first = (shown.updates < FIRST_FRAMES).then(|| {
                shown.updates += 1;
                start_watch::begin(start_watch::Kind::Frame, format!("first frames of {:?}", shown.screen))
            });
            if first.is_some() {
                start_watch::simulate("frame");
            }
            shown.app.update();
            drop(first);
            if shown.updates >= SURFACE_FRAMES {
                shown.turn = None;
            }
            #[cfg(target_os = "macos")]
            forward_rumble(world, shown);
            sync_out(world, outer, shown);
            // PC Settings > Display: from now on screens do not resize it.
            if let Some(wish) = shown.app.world_mut().remove_resource::<crate::front_end::WindowWish>()
                && let Some(mut window) = world.get_mut::<Window>(outer)
            {
                wish.apply(&mut window);
                self.fixed = true;
            }
            self.reveal(world, outer);
            let shown = self.shown.as_mut()?;
            let code = match shown.app.should_exit()? {
                AppExit::Success => 0,
                AppExit::Error(code) => i32::from(code.get()),
            };
            shown.frozen = true;
            let screen = shown.screen;
            println!("front_end version=1 event=exit screen={screen:?} code={code}");
            match (screen, code) {
                (Screen::Menu, event_menu::MENU_GO) => {
                    // GRID_MENU_AUTO_RACES counts the menu's own races, not
                    // a launcher race the host started with (run_race); the
                    // loops smoke ends by its own count instead.
                    if self.loops.is_none() {
                        event_menu::HOST_ROUND.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                    self.race_return = Screen::Menu;
                    self.start(Screen::Race)
                }
                #[cfg(not(target_os = "android"))]
                (Screen::Career, crate::career_screen::CAREER_GO) => self.start_career_race(false),
                #[cfg(not(target_os = "android"))]
                (Screen::Race, crate::career_screen::CAREER_NEXT_ROUND | event_menu::BACK_TO_MENU)
                    if self.race_return == Screen::Career
                        && (code == crate::career_screen::CAREER_NEXT_ROUND || crate::career_screen::next_match(&self.dir)) =>
                {
                    if let Err(error) = crate::career_screen::prepare_next_round(&self.dir, &self.flags) {
                        eprintln!("grid-app: Career next round: {error}");
                        return Some(1);
                    }
                    self.shown = None;
                    super::reclaim_devices();
                    // A knockout has no standings between its matches: the
                    // facts page, as from the garage [V].
                    self.start_career_race(code == crate::career_screen::CAREER_NEXT_ROUND);
                }
                #[cfg(not(target_os = "android"))]
                (Screen::Career, crate::career_screen::CAREER_RACE_DAY) => {
                    self.parent_link = shown.app.world()
                        .get_resource::<crate::garage_menu::Menu>()
                        .and_then(|menu| menu.selected_link(1))
                        .map(str::to_owned);
                    self.start(Screen::Menu);
                }
                #[cfg(not(target_os = "android"))]
                (Screen::Menu, 0) if self.home == Screen::Career => self.start(Screen::Career),
                (Screen::Race, event_menu::BACK_TO_MENU | crate::career_screen::CAREER_SAVE_EXIT | crate::career_screen::CAREER_RETIRE_EVENT) => {
                    // Free the race before the menu is built.
                    self.shown = None;
                    super::reclaim_devices();
                    if let Some(loops) = &mut self.loops {
                        loops.done += 1;
                    }
                    #[cfg(not(target_os = "android"))]
                    if self.race_return == Screen::Career && code != crate::career_screen::CAREER_SAVE_EXIT {
                        self.return_to_career(code == event_menu::BACK_TO_MENU);
                    } else {
                        self.start(self.race_return);
                    }
                    #[cfg(target_os = "android")]
                    self.start(self.race_return);
                }
                _ => return Some(code),
            }
            world
                .resource_mut::<NextState<FrontEnd>>()
                .set(FrontEnd::Loading);
            None
        }

        /// A window opened hidden shows on the first screen's
        /// `transition::SHOW_FRAME`th update, set in Update so bevy_winit
        /// applies it in this frame's Last (the F773 window-show hang); the
        /// launcher race's marker follows a frame later, once it is shown.
        fn reveal(&mut self, world: &mut World, outer: Entity) {
            let Some(frames) = self.hidden_frames.as_mut() else {
                return;
            };
            *frames += 1;
            if *frames == crate::transition::SHOW_FRAME
                && let Some(mut window) = world.get_mut::<Window>(outer)
            {
                window.visible = true;
                window.focused = true;
                let mode = if matches!(window.mode, bevy::window::WindowMode::Windowed) { "windowed" } else { "fullscreen" };
                println!(
                    "front_end version=1 event=window_shown physical={}x{} mode={mode}",
                    window.physical_width(),
                    window.physical_height()
                );
            } else if *frames > crate::transition::SHOW_FRAME {
                self.hidden_frames = None;
                self.opening = None;
                if self.outer.waiting() {
                    self.outer.write();
                    println!("front_end version=1 event=handoff_ready");
                }
            }
        }

        fn attach(
            &mut self,
            world: &mut World,
            outer: Entity,
            handle: RawHandleWrapper,
            screen: Screen,
            mut app: App,
            connected: &[(Entity, GamepadConnection)],
        ) -> Result<Shown, String> {
            let inner = app
                .world_mut()
                .query_filtered::<Entity, With<PrimaryWindow>>()
                .single(app.world())
                .map_err(|e| format!("the {screen:?} app has no window: {e}"))?;
            let requested = app
                .world()
                .get::<Window>(inner)
                .map(|w| w.resolution.size())
                .unwrap_or(self.adopted);
            // The loading screen keeps the size of the screen before it.
            if screen != Screen::Loading
                && !self.fixed
                && let Some(mut window) = world.get_mut::<Window>(outer)
            {
                let now = window.resolution.size();
                let untouched = (now - self.adopted).abs().max_element() < 1.;
                if untouched && (requested - now).abs().max_element() >= 1. {
                    window.resolution.set(requested.x, requested.y);
                    self.adopted = requested;
                }
            }
            // The executor for the systems that must run on the main thread
            // (Bevy's `NonSendMarker`, e.g. `tick_global_task_pools` in
            // `Last`) is the creating thread's: made on the build thread, it
            // would never be ticked and the first update would wait for ever.
            // So it is made here, and `cleanup` (which gives the render world
            // a copy and starts the render thread) runs after it.
            if app.world().contains_resource::<MainThreadExecutor>() {
                app.insert_resource(MainThreadExecutor::new());
            }
            crate::route_cloth_live::attach(&mut app, &mut self.cloth_wind);
            app.cleanup();
            let inner_world = app.world_mut();
            #[cfg(not(target_os = "android"))]
            if screen == Screen::Career
                && let Some(link) = self.parent_link.take()
                && let Some(mut menu) = inner_world.get_resource_mut::<crate::garage_menu::Menu>()
            {
                menu.select_link(1, &link);
            }
            if let Some(holder) = inner_world.get::<RawHandleWrapperHolder>(inner) {
                *holder.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle.clone());
            }
            inner_world.entity_mut(inner).insert(handle.clone());
            let mut shown = Shown {
                app,
                screen,
                window: inner,
                frozen: false,
                pads: HashMap::new(),
                handle: Some(handle),
                updates: 0,
                turn: (screen == Screen::Loading)
                    .then(|| start_watch::turn_as(start_watch::Kind::Frame, "window surface of Loading")),
            };
            // The pads connected now, as gilrs reports them at startup.
            let connections: Vec<_> = connected
                .iter()
                .map(|(pad, c)| {
                    RawGamepadEvent::Connection(GamepadConnectionEvent::new(*pad, c.clone()))
                })
                .collect();
            #[cfg(target_os = "macos")]
            let connections: Vec<_> = connections.into_iter()
                .chain(connected.iter().flat_map(|(pad, _)| crate::macos_pad::snapshot(world, *pad)))
                .collect();
            forward_pads(world, &mut shown, &connections);
            sync_in(world, outer, &mut shown, &[]);
            world
                .resource_mut::<NextState<FrontEnd>>()
                .set(screen.state());
            println!("front_end version=1 event=attach screen={screen:?}");
            Ok(shown)
        }

        /// `GRID_MENU_LOOPS`: a sample at each menu; the verdict after the
        /// last race.
        fn sample(&mut self, world: &mut World) -> Option<i32> {
            let loops = self.loops.as_mut()?;
            let (private_mb, handles, threads) = usage();
            let host_entities = world.query::<Entity>().iter(world).count();
            loops.samples.push(Sample {
                private_mb,
                handles,
                host_entities,
                threads,
            });
            println!(
                "front_end_loops version=1 event=menu races={} private_mb={private_mb:.0} handles={handles} threads={threads} host_entities={host_entities} names={} handle_types={}{}{}",
                loops.done,
                self::threads().1,
                handle_types(),
                crate::mem_report::heap_fields(),
                crate::mem_report::live_fields()
            );
            if loops.done < loops.races {
                // The menu's GRID_MENU_AUTO presses Continue after 3 s.
                return None;
            }
            Some(verdict(&loops.samples))
        }
    }

    /// The verdict over the samples at each menu (AUTHORED limits): the first
    /// races fill process-wide caches (shader and texture caches, allocator
    /// pools of the kept devices), so growth is measured from the middle menu
    /// to the last one; a leak per race still shows there.
    fn verdict(samples: &[Sample]) -> i32 {
        const MB_PER_RACE: f64 = 48.;
        const HANDLES_PER_RACE: f64 = 40.;
        // Threads: none may outlive its screen. A pool or driver thread may
        // still be ending at the menu, so the last count may exceed the
        // base's by this much.
        const THREADS_SLACK: u32 = 2;
        let list = |f: &dyn Fn(&Sample) -> String| {
            samples.iter().map(f).collect::<Vec<_>>().join(",")
        };
        // Growth is measured over the second half of the races: the first
        // races fill process-wide caches and the kept devices' allocators
        // (docs/FRONT_END_FLOW.md section 5: 1.47 to 1.79 GB over races 1-6, then 1.74-1.91 GB to race 12).
        let mid = (samples.len() / 2).max(1);
        let base = samples.get(mid).or(samples.first()).copied();
        let last = samples.last().copied();
        let (growth_mb, growth_handles, races) = match (base, last) {
            (Some(b), Some(l)) => (
                l.private_mb - b.private_mb,
                f64::from(l.handles) - f64::from(b.handles),
                (samples.len().saturating_sub(mid + 1)).max(1) as f64,
            ),
            _ => (0., 0., 1.),
        };
        let entities_same = samples.windows(2).all(|w| w[0].host_entities == w[1].host_entities);
        let threads_flat = match (base, last) {
            (Some(b), Some(l)) => l.threads <= b.threads + THREADS_SLACK,
            _ => true,
        };
        let pass = samples.len() >= 5
            && growth_mb <= MB_PER_RACE * races
            && growth_handles <= HANDLES_PER_RACE * races
            && entities_same
            && threads_flat;
        println!(
            "front_end_loops version=1 races={} private_mb=[{}] handles=[{}] threads=[{}] host_entities=[{}] from_menu={mid} growth_mb={growth_mb:.0} growth_handles={growth_handles:.0} limit_mb_per_race={MB_PER_RACE} verdict={}",
            samples.len().saturating_sub(1),
            list(&|s| format!("{:.0}", s.private_mb)),
            list(&|s| s.handles.to_string()),
            list(&|s| s.threads.to_string()),
            list(&|s| s.host_entities.to_string()),
            if pass { "pass" } else { "fail" }
        );
        if pass { 0 } else { 1 }
    }

    /// The outer window's messages for the attached app, with its window.
    fn forward(world: &mut World, inner: Entity, events: &[WindowEvent]) {
        use WindowEvent as E;
        for event in events {
            let mut event = event.clone();
            macro_rules! with_window {
                ($m:expr) => {{
                    $m.window = inner;
                    world.write_message($m.clone());
                }};
            }
            match &mut event {
                E::CursorEntered(m) => with_window!(m),
                E::CursorLeft(m) => with_window!(m),
                E::CursorMoved(m) => with_window!(m),
                E::MouseButtonInput(m) => with_window!(m),
                E::MouseWheel(m) => with_window!(m),
                E::TouchInput(m) => with_window!(m),
                E::KeyboardInput(m) => with_window!(m),
                E::WindowFocused(m) => with_window!(m),
                E::WindowOccluded(m) => with_window!(m),
                E::WindowResized(m) => with_window!(m),
                E::WindowScaleFactorChanged(m) => with_window!(m),
                E::WindowBackendScaleFactorChanged(m) => with_window!(m),
                E::WindowMoved(m) => with_window!(m),
                E::WindowThemeChanged(m) => with_window!(m),
                E::Ime(m) => {
                    match m {
                        bevy::window::Ime::Preedit { window, .. }
                        | bevy::window::Ime::Commit { window, .. }
                        | bevy::window::Ime::Enabled { window }
                        | bevy::window::Ime::Disabled { window } => *window = inner,
                    }
                    world.write_message(m.clone());
                }
                E::MouseMotion(m) => {
                    world.write_message(*m);
                }
                E::PinchGesture(m) => {
                    world.write_message(*m);
                }
                E::RotationGesture(m) => {
                    world.write_message(*m);
                }
                E::DoubleTapGesture(m) => {
                    world.write_message(*m);
                }
                E::PanGesture(m) => {
                    world.write_message(*m);
                }
                E::KeyboardFocusLost(m) => {
                    world.write_message(m.clone());
                }
                E::AppLifecycle(m) => {
                    world.write_message(*m);
                }
                E::RequestRedraw(m) => {
                    world.write_message(m.clone());
                }
                E::FileDragAndDrop(_)
                | E::WindowCloseRequested(_)
                | E::WindowCreated(_)
                | E::WindowDestroyed(_) => continue,
            }
            world.write_message(event);
        }
    }

    /// Host gamepad messages for the attached app, each pad as an entity of
    /// that app (spawned at its connection), written raw and typed as
    /// the platform backend writes them.
    fn forward_pads(#[cfg_attr(not(target_os = "macos"), allow(unused_variables))] host: &World, shown: &mut Shown, events: &[RawGamepadEvent]) {
        let world = shown.app.world_mut();
        for event in events {
            match event {
                RawGamepadEvent::Connection(c) => {
                    let connected = matches!(c.connection, GamepadConnection::Connected { .. });
                    let pad = match shown.pads.get(&c.gamepad) {
                        Some(&pad) => pad,
                        None if connected => {
                            let pad = world.spawn_empty().id();
                            #[cfg(target_os = "macos")]
                            if crate::macos_pad::classified(host, c.gamepad) {
                                world.entity_mut(pad).insert(crate::input::ClassifiedPad);
                            }
                            shown.pads.insert(c.gamepad, pad);
                            pad
                        }
                        None => continue,
                    };
                    let event = GamepadConnectionEvent::new(pad, c.connection.clone());
                    world.write_message(RawGamepadEvent::from(event.clone()));
                    world.write_message(event);
                }
                RawGamepadEvent::Button(b) => {
                    let Some(&pad) = shown.pads.get(&b.gamepad) else {
                        continue;
                    };
                    let event = RawGamepadButtonChangedEvent::new(pad, b.button, b.value);
                    world.write_message(RawGamepadEvent::from(event));
                    world.write_message(event);
                }
                RawGamepadEvent::Axis(a) => {
                    let Some(&pad) = shown.pads.get(&a.gamepad) else {
                        continue;
                    };
                    let event = RawGamepadAxisChangedEvent::new(pad, a.axis, a.value);
                    world.write_message(RawGamepadEvent::from(event));
                    world.write_message(event);
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn forward_rumble(world: &mut World, shown: &mut Shown) {
        use crate::macos_pad::Rumble;
        let Some(mut requests) = shown.app.world_mut().get_resource_mut::<Messages<Rumble>>() else {
            return;
        };
        for request in requests.drain() {
            if let Some((&pad, _)) = shown.pads.iter().find(|(_, target)| **target == request.pad) {
                world.write_message(Rumble { pad, ..request });
            }
        }
    }

    /// The outer window's raw handle → the attached app's window. Android
    /// drops the native window on suspend (bevy_winit removes the outer
    /// `RawHandleWrapper` and runs one more update) and makes a new one on
    /// resume. The inner window loses its handle too, so its renderer drops
    /// the surface (bevy_render `extract_windows`), and gets the new one for
    /// a new surface. A changed handle is removed for one update first, so
    /// the old surface goes before the new one is made.
    fn follow_handle(world: &World, outer: Entity, shown: &mut Shown) {
        let now = world.get::<RawHandleWrapper>(outer);
        let same = match (&shown.handle, now) {
            (Some(had), Some(now)) => had.get_window_handle() == now.get_window_handle(),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        let next = if shown.handle.is_some() { None } else { now.cloned() };
        let inner = shown.app.world_mut();
        if let Some(holder) = inner.get::<RawHandleWrapperHolder>(shown.window) {
            *holder.0.lock().unwrap_or_else(|e| e.into_inner()) = next.clone();
        }
        match &next {
            Some(handle) => {
                inner.entity_mut(shown.window).insert(handle.clone());
            }
            None => {
                inner.entity_mut(shown.window).remove::<RawHandleWrapper>();
            }
        }
        println!(
            "front_end version=1 event=window_handle screen={:?} present={}",
            shown.screen,
            next.is_some()
        );
        shown.handle = next;
    }

    /// Bevy UI tests `just_pressed` against the window's current cursor. A
    /// later move or leave in the same batch would redirect or lose a click.
    /// Only override this update when the batch locates the press itself.
    fn press_position(outer: Entity, events: &[WindowEvent]) -> Option<Vec2> {
        let mut position = None;
        for event in events {
            match event {
                WindowEvent::CursorMoved(m) if m.window == outer => position = Some(m.position),
                WindowEvent::CursorLeft(m) if m.window == outer => position = None,
                WindowEvent::MouseButtonInput(m) if m.window == outer
                    && m.button == MouseButton::Left && m.state.is_pressed() => return position,
                _ => {}
            }
        }
        None
    }

    #[test]
    fn a_pointer_press_uses_its_own_position_even_if_the_cursor_leaves_before_update() {
        use bevy::input::{ButtonState, mouse::MouseButtonInput};
        use bevy::window::{CursorLeft, CursorMoved};
        let window = Entity::PLACEHOLDER;
        let moved = |position| WindowEvent::CursorMoved(CursorMoved { window, position, delta: None });
        let left = || WindowEvent::CursorLeft(CursorLeft { window });
        let button = |state| WindowEvent::MouseButtonInput(MouseButtonInput {
            window, button: MouseButton::Left, state,
        });
        let at = Vec2::new(120., 60.);
        let press = || button(ButtonState::Pressed);
        assert_eq!(press_position(window, &[moved(at), press(), left()]), Some(at));
        assert_eq!(press_position(window, &[moved(at), press(), moved(Vec2::ZERO)]), Some(at));
        assert_eq!(press_position(window, &[moved(at), left(), press()]), None);
        assert_eq!(press_position(window, &[moved(at), button(ButtonState::Released)]), None);
    }

    /// Outer → inner: size, scale factor, focus and cursor.
    fn sync_in(world: &World, outer: Entity, shown: &mut Shown, events: &[WindowEvent]) {
        let Some(from) = world.get::<Window>(outer) else {
            return;
        };
        let Some(mut to) = shown.app.world_mut().get_mut::<Window>(shown.window) else {
            return;
        };
        if to.resolution.physical_size() != from.resolution.physical_size()
            || to.resolution.scale_factor() != from.resolution.scale_factor()
        {
            to.resolution = from.resolution.clone();
        }
        if to.focused != from.focused {
            to.focused = from.focused;
        }
        let cursor = press_position(outer, events)
            .map(|logical| logical * from.scale_factor())
            .or_else(|| from.physical_cursor_position());
        if to.physical_cursor_position() != cursor {
            to.set_physical_cursor_position(cursor.map(|p| p.as_dvec2()));
        }
    }

    /// Inner → outer: the title.
    fn sync_out(world: &mut World, outer: Entity, shown: &Shown) {
        let Some(title) = shown
            .app
            .world()
            .get::<Window>(shown.window)
            .map(|w| w.title.clone())
        else {
            return;
        };
        if let Some(mut window) = world.get_mut::<Window>(outer)
            && window.title != title
        {
            window.title = title;
        }
    }

    /// Private bytes (MB), handle and thread counts of this process.
    #[cfg(windows)]
    fn usage() -> (f64, u32, u32) {
        #[repr(C)]
        #[derive(Default)]
        struct Counters {
            cb: u32,
            page_fault_count: u32,
            peak_working_set_size: usize,
            working_set_size: usize,
            quota_peak_paged_pool_usage: usize,
            quota_paged_pool_usage: usize,
            quota_peak_non_paged_pool_usage: usize,
            quota_non_paged_pool_usage: usize,
            pagefile_usage: usize,
            peak_pagefile_usage: usize,
            private_usage: usize,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, cb: u32) -> i32;
            fn GetProcessHandleCount(process: isize, count: *mut u32) -> i32;
        }
        let mut counters = Counters {
            cb: std::mem::size_of::<Counters>() as u32,
            ..Default::default()
        };
        let mut handles = 0u32;
        // SAFETY: the pseudo handle of this process and out-pointers to
        // locals of the sizes the calls are given.
        unsafe {
            let process = crate::win32::GetCurrentProcess();
            K32GetProcessMemoryInfo(process, &mut counters, counters.cb);
            GetProcessHandleCount(process, &mut handles);
        }
        (counters.private_usage as f64 / 1048576., handles, threads().0)
    }

    /// Private resident memory (MB), open files and threads of this process
    /// (zeros without `/proc`).
    #[cfg(not(windows))]
    fn usage() -> (f64, u32, u32) {
        let entries = |dir: &str| std::fs::read_dir(dir).map_or(0, |d| d.count() as u32);
        let private = crate::fixed_ticks::process_memory().map_or(0, |m| m.private);
        (private as f64 / 1048576., entries("/proc/self/fd"), threads().0)
    }

    #[cfg(not(windows))]
    fn threads() -> (u32, String) {
        let count = std::fs::read_dir("/proc/self/task").map_or(0, |d| d.count() as u32);
        (count, String::new())
    }

    #[cfg(not(windows))]
    fn handle_types() -> String {
        String::new()
    }

    /// This process's handles by object type (`Event:120,File:40,...`), for
    /// finding a handle that outlives its screen.
    #[cfg(windows)]
    fn handle_types() -> String {
        #[repr(C)]
        struct Entry {
            object: usize,
            process: usize,
            handle: usize,
            access: u32,
            back_trace: u16,
            type_index: u16,
            attributes: u32,
            reserved: u32,
        }
        #[link(name = "ntdll")]
        unsafe extern "system" {
            fn NtQuerySystemInformation(class: u32, info: *mut u8, len: u32, ret: *mut u32) -> i32;
            fn NtQueryObject(handle: usize, class: u32, info: *mut u8, len: u32, ret: *mut u32) -> i32;
        }
        const SYSTEM_EXTENDED_HANDLE_INFORMATION: u32 = 64;
        const OBJECT_TYPE_INFORMATION: u32 = 2;
        let me = std::process::id() as usize;
        let mut buffer = vec![0u64; 1 << 17];
        // SAFETY: the buffer is 8-aligned and its byte length is passed; it
        // grows until the call fits. The entries read are within the count
        // the call wrote. Type names are read from this process's own
        // handles into a buffer of the length passed.
        unsafe {
            loop {
                let bytes = (buffer.len() * 8) as u32;
                let mut needed = 0;
                let status = NtQuerySystemInformation(
                    SYSTEM_EXTENDED_HANDLE_INFORMATION,
                    buffer.as_mut_ptr().cast(),
                    bytes,
                    &mut needed,
                );
                if status == 0 {
                    break;
                }
                // STATUS_INFO_LENGTH_MISMATCH
                if status as u32 != 0xC000_0004 || buffer.len() > 1 << 25 {
                    return String::new();
                }
                buffer.resize(buffer.len().max(needed as usize / 8 + 1024) * 2, 0);
            }
            let count = buffer[0] as usize;
            let entries = buffer.as_ptr().add(2).cast::<Entry>();
            let mut by_type = std::collections::BTreeMap::<u16, (u32, usize)>::new();
            for i in 0..count {
                let entry = &*entries.add(i);
                if entry.process == me {
                    by_type.entry(entry.type_index).or_insert((0, entry.handle)).0 += 1;
                }
            }
            let mut named = std::collections::BTreeMap::<String, u32>::new();
            let mut info = vec![0u64; 128];
            for (index, (n, handle)) in by_type {
                let mut ret = 0;
                let mut name = format!("type{index}");
                if NtQueryObject(handle, OBJECT_TYPE_INFORMATION, info.as_mut_ptr().cast(), 1024, &mut ret) == 0 {
                    // UNICODE_STRING: length in bytes, then the buffer pointer.
                    let len = (info[0] & 0xffff) as usize / 2;
                    let text = info[1] as *const u16;
                    if !text.is_null() && len > 0 {
                        name = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
                    }
                }
                *named.entry(name).or_default() += n;
            }
            named
                .iter()
                .map(|(name, n)| format!("{name}:{n}"))
                .collect::<Vec<_>>()
                .join(",")
        }
    }

    /// Threads of this process (Toolhelp snapshot) and their count by name
    /// (`name:count,...`, unnamed as `?`), for finding a thread that
    /// outlives its screen.
    #[cfg(windows)]
    fn threads() -> (u32, String) {
        #[repr(C)]
        struct ThreadEntry {
            size: u32,
            usage: u32,
            thread_id: u32,
            owner_process_id: u32,
            base_priority: i32,
            delta_priority: i32,
            flags: u32,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CreateToolhelp32Snapshot(flags: u32, process: u32) -> isize;
            fn Thread32First(snapshot: isize, entry: *mut ThreadEntry) -> i32;
            fn Thread32Next(snapshot: isize, entry: *mut ThreadEntry) -> i32;
            fn CloseHandle(handle: isize) -> i32;
            fn OpenThread(access: u32, inherit: i32, thread_id: u32) -> isize;
            fn GetThreadDescription(thread: isize, description: *mut *mut u16) -> i32;
            fn LocalFree(memory: *mut u16) -> *mut u16;
        }
        const TH32CS_SNAPTHREAD: u32 = 4;
        const THREAD_QUERY_LIMITED_INFORMATION: u32 = 0x0800;
        let mut names = std::collections::BTreeMap::<String, u32>::new();
        let me = std::process::id();
        let mut entry = ThreadEntry {
            size: std::mem::size_of::<ThreadEntry>() as u32,
            usage: 0,
            thread_id: 0,
            owner_process_id: 0,
            base_priority: 0,
            delta_priority: 0,
            flags: 0,
        };
        let mut count = 0;
        // SAFETY: a snapshot handle checked for INVALID_HANDLE_VALUE, walked
        // with an entry of the size it declares, then closed.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
            if snapshot == -1 {
                return (0, String::new());
            }
            let mut more = Thread32First(snapshot, &mut entry) != 0;
            while more {
                if entry.owner_process_id == me {
                    count += 1;
                    let mut name = String::from("?");
                    let thread = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, entry.thread_id);
                    if thread != 0 {
                        let mut text: *mut u16 = std::ptr::null_mut();
                        // HRESULT >= 0 is success; the text is NUL-terminated
                        // and freed with LocalFree.
                        if GetThreadDescription(thread, &mut text) >= 0 && !text.is_null() {
                            let mut len = 0;
                            while *text.add(len) != 0 {
                                len += 1;
                            }
                            let read = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
                            if !read.is_empty() {
                                name = read;
                            }
                            LocalFree(text);
                        }
                        CloseHandle(thread);
                    }
                    *names.entry(name).or_default() += 1;
                }
                more = Thread32Next(snapshot, &mut entry) != 0;
            }
            CloseHandle(snapshot);
        }
        let names = names
            .iter()
            .map(|(name, n)| format!("{}:{n}", name.replace([' ', ','], "_")))
            .collect::<Vec<_>>()
            .join(",");
        (count, names)
    }
}
