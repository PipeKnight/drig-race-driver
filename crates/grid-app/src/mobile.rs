//! Mobile preset (AUTHORED, P12, docs/PERFORMANCE.md "Mobile preset"): the
//! Android default. It is off on the desktop unless `GRID_MOBILE_PRESET=1`
//! is set (for checks on the PC). It changes only:
//! - the render resolution: `[video] render_height = auto` by default (F559):
//!   the 3D view starts at half the screen's rows and rises to at most
//!   [`RENDER_ROWS`] rows while [`TARGET_FPS`] is held
//!   (`render_scale::Dynamic::starting_low`, `render_scale::mobile_range`), and is
//!   stretched over the screen. A share or a row count is a fixed height, `native`
//!   turns the scaling off. Heights saved before F559 are read as `auto`
//!   (`settings::RENDER_HEIGHT_VERSION`);
//! - the compute threads ([`init_threads`]), which do not change the picture,
//!   and the parallel finish of the render encoders on them (F965);
//! - the default sun shadow quality: low 512 instead of high 2048 (owner,
//!   2026-10-31; a saved `[video] shadows` wins).
//!   `shadow_layout::Quality::default_for`;
//! - the render profile `lean` (owner, 2026-11-25: the phone may show less
//!   detail and a worse picture; F928): no MSAA, a 256 px sun shadow map
//!   within 25 m with a 2x2 filter, small props cast no shadows and end at
//!   [`FAR_PROPS_METRES`], no car reflection overlays, no point or spot
//!   lights, no crowd coverage replay (`crowd_pairs.rs`). With it the main
//!   and the render world's schedules run on one thread each (`main_single`,
//!   `render_single`; phone pair p5, F972). It is the Performance test's
//!   base (`perf_test::Switches::MOBILE`, `base_for`); the setting word
//!   `full` (`[diagnostics] perf_test = full`) turns it off, `main_multi` and
//!   `render_multi` only the executor part.
//!   A shadow level the player chose keeps its own map size and reach.
//!   Car parts, damage and detachment are untouched;
//! - no ground cover (grass sprites) unless a player asks for it
//!   (`graphics_options.rs`; owner, 2026-12-22);
//! - the source motion blur takes the motion of the still world from the
//!   depth of the main pass instead of drawing the scene again
//!   (`track_grade::depth_motion`; `GRID_MOTION_DEPTH=0` is the old way);
//! - one staging copy for all mesh updates of a frame
//!   (`mesh_stream::batch_uploads`).
//!
//! F549 also cut the shadows, small-prop shadows and draw distance and the
//! grass distance. The owner (2026-10-22, after testing 9ac27f9a958a) found the
//! picture too poor and wants resolution as the only cut, so F555 removed
//! them; on 2026-11-25 the owner lifted that rule for the phone, and the
//! `lean` profile above brought the cuts back, measured on the phone (F927).
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::VisibilityRange;
use bevy::prelude::*;
use std::sync::OnceLock;

/// Highest dynamic render height (owner, 2026-10-22). The lowest is half the
/// screen's rows (`render_scale::mobile_range`; owner, 2026-12-22).
pub const RENDER_ROWS: u32 = 720;
/// The dynamic height rises above its floor only while this rate is held
/// (owner, 2027-01-01: as on the MacBook; 35 from 2026-12-22). A race that does
/// not reach it is drawn at half the screen's rows.
pub const TARGET_FPS: f32 = 60.;
/// Draw distance of small meshes with the Performance test's `far_props`.
pub const FAR_PROPS_METRES: f32 = 110.;
/// Bounding radius in metres below which a static mesh counts as small.
pub const SMALL_RADIUS_METRES: f32 = 4.;

/// The preset is in use: on Android, or with `GRID_MOBILE_PRESET=1`
/// (`GRID_MOBILE_PRESET=0` turns it off on Android for comparisons).
pub fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| match crate::dev::var("GRID_MOBILE_PRESET").as_deref() {
        Ok("1") => true,
        Ok("0") => false,
        _ => cfg!(target_os = "android"),
    })
}

/// Static driver figures (F943; owner, 2026-11-27): every driver outside
/// the head-cam holds one pose baked into its meshes, the opponents' Neutral
/// (as on every build) and the player's at s = 0 (`exterior_driver`): no
/// joint entities, no per-frame skinning or uploads. The head-cam's driver
/// stays the full skinned, posed figure (`driver::attach`). On with the
/// mobile preset, off on the desktop; `GRID_STATIC_DRIVERS=1` or `=0`
/// overrides.
pub fn static_drivers() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| static_drivers_for(crate::dev::var("GRID_STATIC_DRIVERS").ok().as_deref(), enabled()))
}

/// [`static_drivers`] for the switch's value and the preset.
fn static_drivers_for(switch: Option<&str>, mobile: bool) -> bool {
    match switch {
        Some("1") => true,
        Some("0") => false,
        _ => mobile,
    }
}

/// Static mesh (not a car part) with a bounding radius under
/// [`SMALL_RADIUS_METRES`].
pub fn small(aabb: &Aabb, transform: &GlobalTransform) -> bool {
    radius(aabb, transform) < SMALL_RADIUS_METRES
}

/// A mesh's bounding radius in metres.
pub fn radius(aabb: &Aabb, transform: &GlobalTransform) -> f32 {
    let scale = transform.compute_transform().scale.abs().max_element();
    Vec3::from(aabb.half_extents).length() * scale
}

/// The size cull (`cullNNN`) never hides a mesh nearer than this.
pub const SIZE_CULL_MIN_METRES: f32 = 40.;

/// The draw range of a static mesh: `far_props` for a small one
/// ([`far_range`]) and the size cull (`factor` times the bounding radius,
/// measured from the box centre so meshes built in world space cull by
/// their own place); the nearer of the two wins. `None` = no range.
pub fn static_range(far_prop: bool, factor: u16, radius: Option<f32>) -> Option<VisibilityRange> {
    let props = far_prop.then_some(FAR_PROPS_METRES);
    let size = (factor > 0)
        .then_some(radius)
        .flatten()
        .map(|r| (r * f32::from(factor)).max(SIZE_CULL_MIN_METRES));
    match (props, size) {
        (Some(p), Some(s)) if s < p => Some(size_range(s)),
        (Some(p), _) => Some(far_range(p)),
        (None, Some(s)) => Some(size_range(s)),
        (None, None) => None,
    }
}

/// The size cull's range: a 10 % fade, from the box centre.
pub fn size_range(metres: f32) -> VisibilityRange {
    VisibilityRange { start_margin: 0.0..0.0, end_margin: metres * 0.9..metres, use_aabb: true }
}

/// The draw-distance limit given to small meshes.
pub fn far_range(metres: f32) -> VisibilityRange {
    VisibilityRange {
        start_margin: 0.0..0.0,
        end_margin: metres - 10.0..metres,
        use_aabb: false,
    }
}

/// Compute threads with the preset: every core but two (the main and render
/// threads). Bevy's default leaves a quarter each to the IO and async pools,
/// which sit idle in a race: 4 of 8 cores on a phone (P12 phone profile).
pub fn compute_threads(cores: usize) -> usize {
    cores.saturating_sub(2).max(4).min(cores.max(1))
}

/// Stack of the compute pool's threads. The simulation's per-car stages
/// (`grid_tools::parallel::map`) wait inside a scope on this pool, and a
/// waiting thread runs other queued tasks on its own stack, so stacks nest:
/// one `drive_tick` needs 0.5–0.75 MB, and the grid-app tests overflowed
/// Bevy's default 2 MB when parallel tests' ticks nested. 64 MiB as
/// `grid_tools::parallel::pool`; a thread stack is reserved address space,
/// committed only as it is used (Windows and Android arm64 alike).
pub const COMPUTE_STACK: usize = 64 * 1024 * 1024;

/// The compute threads Bevy's task pool plugin gives `cores` cores by
/// default (`TaskPoolOptions::default`): what is left after a quarter, at
/// least 1 and at most 4, for IO and a quarter for async compute.
pub fn bevy_compute_threads(cores: usize) -> usize {
    let quarter = |remaining: usize| {
        let proportion = cores as f32 * 0.25;
        let mut desired = proportion as usize;
        if proportion - desired as f32 >= 0.5 {
            desired += 1;
        }
        desired.min(remaining).clamp(1, 4)
    };
    let mut remaining = cores;
    remaining = remaining.saturating_sub(quarter(remaining));
    remaining = remaining.saturating_sub(quarter(remaining));
    remaining.max(1)
}

/// Threads of Bevy's async compute pool, which compiles the render pipelines
/// (bevy_render `PipelineCache`: one task per pipeline). Bevy gives it a
/// quarter of the cores, at most 4. Cold Le Mans 24 warm-up on a 20-thread
/// PC (row 393, docs/PIPELINE_WARMUP.md 2.10): 4 threads 36.2 s, 8 threads
/// 28.5 s, 16 threads 25.4 s. Half the cores, at least Bevy's count and at
/// most [`MAX_PIPELINE_THREADS`]; the threads sleep when nothing compiles.
pub fn pipeline_threads(cores: usize) -> usize {
    let bevy = ((cores as f32 * 0.25).round() as usize).clamp(1, 4);
    (cores / 2).clamp(bevy, MAX_PIPELINE_THREADS.max(bevy))
}

/// The most pipeline compile threads (row 393).
pub const MAX_PIPELINE_THREADS: usize = 8;

/// The most compute threads on any platform (F860). The main and render
/// executors share this pool; on a 20-thread PC 8 threads gave +1.4 to
/// +2.8 fps over Bevy's 12 in every clean paired run (lower main and
/// render time), and 18 were slower. Machines with 16 or fewer logical
/// cores (phones, most Macs) keep their count.
pub const MAX_COMPUTE_THREADS: usize = 8;

/// The compute pool's thread count for `cores` logical cores: Bevy's split,
/// or [`compute_threads`] with the preset, both at most
/// [`MAX_COMPUTE_THREADS`].
pub fn pool_threads(cores: usize, preset: bool) -> usize {
    let threads = if preset { compute_threads(cores) } else { bevy_compute_threads(cores) };
    threads.min(MAX_COMPUTE_THREADS)
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod apple;

#[cfg(any(test, all(target_os = "macos", target_arch = "aarch64")))]
fn apple_frame_threads(threads: usize, split: bool, forced: Option<usize>, performance_cores: Option<u32>) -> bool {
    !split && forced.is_none() && threads == 4 && performance_cores == Some(4)
}

/// Creates Bevy's compute pool before the app does (its task pool plugin
/// keeps a pool that exists), with [`COMPUTE_STACK`]. Called first thing in
/// `main`. [`pool_threads`]; the preset split applies with the preset, or on
/// the desktop with `GRID_COMPUTE_SPLIT=preset` (F573 measurement).
pub fn init_threads() {
    let requested = crate::dev::var("GRID_COMPUTE_SPLIT").is_ok_and(|v| v == "preset");
    let split = enabled() || requested;
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let mut threads = pool_threads(cores, split);
    // `GRID_COMPUTE_THREADS=N` sets the count outright (F860 measurement).
    let forced = crate::dev::var("GRID_COMPUTE_THREADS").ok().and_then(|v| v.parse::<usize>().ok()).filter(|&n| n >= 1);
    if let Some(n) = forced {
        threads = n;
    }
    let on_spawn: fn() = crate::cpu_place::note_pool_thread;
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    let on_spawn = if apple_frame_threads(threads, split, forced, apple::performance_cores()) {
        // G502. Leave room for the render thread alongside the compute pool.
        threads = 3;
        bevy::render::pipelined_rendering::RENDER_THREAD_START.get_or_init(|| apple::frame_thread);
        apple::frame_thread as fn()
    } else {
        on_spawn
    };
    init_compute_pool(threads, on_spawn);
    if split || forced.is_some() || threads != bevy_compute_threads(cores) {
        log_line!("mobile_threads version=1 cores={cores} compute={threads}");
    }
    // `GRID_PIPELINE_THREADS=N` sets the pipeline compile threads outright
    // (row 393 measurement).
    let compile = crate::dev::var("GRID_PIPELINE_THREADS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|&n| n >= 1)
        .unwrap_or_else(|| pipeline_threads(cores));
    bevy::tasks::AsyncComputeTaskPool::get_or_init(|| {
        bevy::tasks::TaskPoolBuilder::new()
            .num_threads(compile)
            .thread_name("Async Compute Task Pool".into())
            .build()
    });
    log_line!("pipeline_threads version=1 cores={cores} async_compute={compile}");
    // Every platform finishes the render systems' command encoders together
    // on the compute pool: phone pair 6 (F965: render thread 25.8 -> 21.6 ms,
    // FPS median 35 -> 40, docs/ANDROID_CPU.md 5) and the desktop
    // (CAR_REFLECTIONS 4.6: RTX 4070 Donington static 106 -> 133 FPS,
    // pixel-identical frames); `GRID_BEVY_PARALLEL_FINISH=0` turns it off.
    bevy::render::renderer::set_parallel_finish_default(true);
    let on = bevy::render::renderer::parallel_finish_enabled();
    log_line!("parallel_finish version=1 on={on}");
    // Every platform records each camera's render systems into one command
    // encoder (CAR_REFLECTIONS 4.7: about fourteen encoders per view became
    // one); Core3d and Core2d then run single-threaded, which the phone
    // already chose (F983). `GRID_BEVY_VIEW_ENCODER=0` turns it off.
    bevy::render::renderer::set_view_encoder_default(true);
    let shared = bevy::render::renderer::view_encoder_enabled();
    log_line!("view_encoder version=1 on={shared}");
}

fn init_compute_pool(threads: usize, on_spawn: fn()) {
    bevy::tasks::ComputeTaskPool::get_or_init(|| {
        bevy::tasks::TaskPoolBuilder::new()
            .num_threads(threads)
            .thread_name("Compute Task Pool".into())
            .stack_size(COMPUTE_STACK)
            .on_thread_spawn(on_spawn)
            .build()
    });
}

/// The tests' compute pool: the thread count an App's executor would
/// create (`TaskPool::default`, every core) with [`COMPUTE_STACK`].
///
/// The first pool of a process stays, and Bevy's multi-threaded executor
/// creates `TaskPool::default` (threads "TaskPool (N)", the std default
/// 2 MiB stacks) when a schedule runs before any pool exists. Calling this
/// before each test App left the race to whichever parallel test reached
/// the pool first: about 90 test Apps did not call it, and when one of them
/// won, nested `drive_tick`s overflowed a 2 MiB "TaskPool (N)" thread in
/// about two full gates in three (F632, F886). So the test binaries create
/// the pool once at process start, before libtest runs any test, through
/// [`INIT_TEST_POOL`].
#[cfg(all(test, any(windows, target_os = "linux", target_os = "android", target_vendor = "apple")))]
extern "C" fn init_test_pool() {
    // Only `available_parallelism` and the pool's own thread spawns run
    // before `main`; nothing here touches `thread::current` on this thread,
    // which the runtime sets up in `main` (it aborts if code before main
    // already created it).
    init_compute_pool(
        std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get),
        crate::cpu_place::note_pool_thread,
    );
}

/// Runs [`init_test_pool`] at process start in test binaries: the C runtime
/// initializer table on Windows, `.init_array` on Linux and Android,
/// `__mod_init_func` on Apple targets.
#[cfg(all(test, any(windows, target_os = "linux", target_os = "android", target_vendor = "apple")))]
#[used]
#[cfg_attr(windows, unsafe(link_section = ".CRT$XCU"))]
#[cfg_attr(any(target_os = "linux", target_os = "android"), unsafe(link_section = ".init_array"))]
#[cfg_attr(target_vendor = "apple", unsafe(link_section = "__DATA,__mod_init_func"))]
static INIT_TEST_POOL: extern "C" fn() = init_test_pool;

pub fn install(_app: &mut App) {
    if !enabled() {
        return;
    }
    // The other cuts are the `lean` render profile with single-threaded
    // schedules (perf_test::Switches::MOBILE, base_for).
    log_line!(
        "mobile_preset version=4 render_rows={RENDER_ROWS} render_profile=lean ({})",
        crate::perf_test::Switches::MOBILE.label()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_drivers_follow_the_preset_unless_switched() {
        assert!(static_drivers_for(None, true));
        assert!(!static_drivers_for(None, false));
        assert!(static_drivers_for(Some("1"), false));
        assert!(!static_drivers_for(Some("0"), true));
        assert!(static_drivers_for(Some("x"), true));
    }

    /// Row 158: skinned meshes take Bevy's uniform skin path on every Adreno GPU (the
    /// storage path draws nothing there) and the storage path elsewhere, unless
    /// `GRID_BEVY_SKIN_UNIFORM` says "1" or "0" (vendored bevy_pbr skin.rs).
    #[test]
    fn skin_path_is_uniform_on_adreno_unless_switched() {
        use bevy::pbr::drig_skin_uniform_choice as uniform;
        assert!(uniform(None, Some(740)));
        assert!(uniform(None, Some(610)));
        assert!(!uniform(None, None));
        assert!(uniform(Some("1"), None));
        assert!(!uniform(Some("0"), Some(740)));
        assert!(uniform(Some("x"), Some(740)));
    }

    /// `cullNNN` ranges every static mesh by its size, from 40 m up; the
    /// nearer of it and `far_props` wins; nothing without a switch.
    #[test]
    fn static_range_takes_the_nearer_cull() {
        assert!(static_range(false, 0, Some(3.)).is_none());
        assert!(static_range(true, 0, Some(3.)) == Some(far_range(FAR_PROPS_METRES)));
        // 3 m x 100 = 300 m: far_props (110 m) is nearer.
        assert!(static_range(true, 100, Some(3.)) == Some(far_range(FAR_PROPS_METRES)));
        // 0.2 m x 100 = 20 m, raised to 40 m: nearer than far_props.
        assert!(static_range(true, 100, Some(0.2)) == Some(size_range(SIZE_CULL_MIN_METRES)));
        let big = static_range(false, 100, Some(12.)).unwrap();
        assert_eq!(big.end_margin, 1080.0..1200.0);
        assert!(big.use_aabb);
        assert!(static_range(false, 100, None).is_none());
    }

    #[test]
    fn pipeline_threads_take_half_the_cores_within_bevys_count_and_eight() {
        // Bevy's async compute share: a quarter, rounded, 1..=4.
        assert_eq!(pipeline_threads(1), 1);
        assert_eq!(pipeline_threads(4), 2);
        assert_eq!(pipeline_threads(6), 3);
        assert_eq!(pipeline_threads(8), 4);
        assert_eq!(pipeline_threads(20), 8);
        assert_eq!(pipeline_threads(64), 8);
    }

    #[test]
    fn bevy_compute_threads_match_the_task_pool_plugin() {
        // 25 % each for IO and async compute (1..=4), the rest compute.
        assert_eq!(bevy_compute_threads(1), 1);
        assert_eq!(bevy_compute_threads(4), 2);
        assert_eq!(bevy_compute_threads(8), 4);
        assert_eq!(bevy_compute_threads(20), 12);
        assert_eq!(bevy_compute_threads(32), 24);
    }

    #[test]
    fn apple_frame_threads_require_the_measured_split_and_respect_overrides() {
        assert!(apple_frame_threads(pool_threads(10, false), false, None, Some(4)));
        assert!(!apple_frame_threads(4, false, Some(4), Some(4)));
        assert!(!apple_frame_threads(4, true, None, Some(4)));
        assert!(!apple_frame_threads(3, false, None, Some(4)));
        for cores in [None, Some(0), Some(2), Some(6), Some(8)] {
            assert!(!apple_frame_threads(4, false, None, cores));
        }
    }

    #[test]
    fn pool_threads_cap_both_splits_at_eight() {
        assert_eq!(pool_threads(8, false), 4);
        assert_eq!(pool_threads(16, false), 8);
        assert_eq!(pool_threads(20, false), 8);
        assert_eq!(pool_threads(32, false), 8);
        assert_eq!(pool_threads(8, true), 6);
        assert_eq!(pool_threads(10, true), 8);
        assert_eq!(pool_threads(20, true), 8);
    }

    #[test]
    fn compute_threads_leave_two_cores_but_keep_four() {
        assert_eq!(compute_threads(8), 6);
        assert_eq!(compute_threads(20), 18);
        assert_eq!(compute_threads(4), 4);
        assert_eq!(compute_threads(2), 2);
        assert_eq!(compute_threads(1), 1);
    }

    #[test]
    fn test_apps_get_the_large_stack_compute_pool_before_any_test() {
        // `get` panics when no pool exists yet: the initializer made it
        // before libtest ran this or any other test. A task the pool's
        // workers run (block_on does not run the pool's queue here) is on a
        // thread of `init_compute_pool`'s builder, not Bevy's
        // `TaskPool::default` "TaskPool (N)" threads with 2 MiB stacks.
        // A thread inside the pool's `scope` (another test's App update, on
        // a libtest or an unnamed big-stack thread) may also run a spawned
        // task (F965: one full gate saw ""), so the check takes several
        // tasks: none may run on a default-pool thread, and one must reach
        // the large-stack pool's own workers.
        let pool = bevy::tasks::ComputeTaskPool::get();
        let names: Vec<String> = (0..16)
            .map(|_| bevy::tasks::block_on(pool.spawn(async { std::thread::current().name().unwrap_or_default().to_owned() })))
            .collect();
        assert!(!names.iter().any(|n| n.starts_with("TaskPool (")), "compute tasks ran on {names:?}");
        assert!(names.iter().any(|n| n.starts_with("Compute Task Pool (")), "compute tasks ran on {names:?}");
        assert_eq!(pool.thread_num(), std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get));
    }

    #[test]
    fn small_uses_the_scaled_radius() {
        let aabb = Aabb::from_min_max(Vec3::splat(-1.), Vec3::splat(1.));
        assert!(small(&aabb, &GlobalTransform::IDENTITY));
        assert!(!small(&aabb, &GlobalTransform::from_scale(Vec3::splat(3.))));
    }
}
