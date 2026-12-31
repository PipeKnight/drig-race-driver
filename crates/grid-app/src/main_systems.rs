//! Main-thread budget per system (docs/PERFORMANCE.md "Main thread per
//! system"): with `GRID_MAIN_SYSTEMS=1`, times every system of the main
//! schedules and the fixed schedules they run, and prints the busiest ones
//! per window of frames.
//!
//! At the end of app setup (`Plugin::cleanup`) every system of `Main`, of
//! each schedule in `MainScheduleOrder` (First, PreUpdate, RunFixedMainLoop,
//! Update, SpawnScene, PostUpdate, Last and any inserted, such as
//! StateTransition), of `FixedMain` and of each schedule in
//! `FixedMainScheduleOrder` is wrapped in a timer, the same way as
//! fixed_ticks.rs: two `Instant::now`, a thread-local read and two atomic
//! adds per run, plus its deferred commands. Off by default: without the
//! variable nothing is wrapped.
//!
//! After the first frame the wrapper of `Main`'s one system (`run_main`)
//! runs the schedules of `MainScheduleOrder` itself, the same way, to time
//! each (the first frame, with the startup schedules, runs the original).
//!
//! Output, every `GRID_MAIN_SYSTEMS` frames (`1`: 600; a frame is one run of
//! `Main`):
//! - `main_systems window=N frames= main_ms=`: the mean wall time of `Main`
//!   per frame (the whole update, as `frame_stats` `main_ms`, plus the
//!   startup schedules in the first frame).
//! - `main_schedules window=N First= PreUpdate= ...`: the mean wall time of
//!   each main schedule per frame, ms. Together they make up `main_ms`.
//! - `main_system rank= name=<schedule>/#<index> ms= main_thread_ms= runs=`
//!   for the 40 (`GRID_MAIN_SYSTEMS_TOP=N`: N) busiest systems. `ms` is the wall time of the
//!   system's runs, `main_thread_ms` the part that ran on the main thread,
//!   `runs` its runs per frame. Systems of one schedule run in parallel on
//!   the task pool, so their times overlap and add up to more than
//!   `main_ms`; an exclusive system that runs a schedule (`Main/#0`,
//!   RunFixedMainLoop's `run_fixed_main_schedule`, `FixedMain/#0`) includes
//!   the systems of that schedule.
//! - `main_tail window=N sched=<schedule> rank= name= end_ms= ms=`: per
//!   main schedule of `TAIL_SCHEDULES`, the `TAIL` systems that finish last,
//!   by the mean time from the schedule's start to the end of their run
//!   (the schedule's critical path ends among them).
//! - `main_meshes window=N mesh3d= modified= added=`: `Mesh3d` entities at
//!   the window's end, and mesh asset events per frame (a `Modified` mesh
//!   marks every entity that shows it changed, `bevy_mesh`'s
//!   `mark_3d_meshes_as_changed_if_their_assets_changed`).
//! - `main_mesh_source window=N rank= modified= entities= name=`: the
//!   meshes modified most often in the window, with the count of entities
//!   that show each and the first one's name path (its own name and its
//!   ancestors', `?` for a missing name).
//!
//! Release builds have no system names (Bevy's `debug` feature). A build of
//! the same revision with names (`--features names` or `profile`) run with
//! `GRID_MAIN_SYSTEM_NAMES=1` prints the index to name table and exits;
//! matching per-schedule counts in the start lines confirm the table
//! applies. Systems added to a schedule after setup (Bevy's automatic
//! `ApplyDeferred` sync points among them) are not wrapped. Independently
//! authored diagnostics; the simulation is unchanged.
//!
//! `GRID_RENDER_SYSTEMS=<frames>` does the same for the render world's
//! `Render` schedule, in the order the systems start (`main_systems/render.rs`).
use bevy::app::{FixedMain, FixedMainScheduleOrder, Main, MainScheduleOrder};
use bevy::ecs::change_detection::{CheckChangeTicks, Tick};
use bevy::ecs::query::FilteredAccessSet;
use bevy::ecs::schedule::{
    InternedScheduleLabel, InternedSystemSet, ScheduleLabel, Schedules, SystemWithAccess,
};
use bevy::ecs::system::{RunSystemError, SystemIn, SystemStateFlags};
use bevy::ecs::world::DeferredWorld;
use bevy::ecs::world::unsafe_world_cell::UnsafeWorldCell;
use bevy::prelude::*;
use bevy::utils::prelude::DebugName;
use std::any::TypeId;
use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

mod render;

/// Frames per printed window for `GRID_MAIN_SYSTEMS=1`.
const WINDOW: u64 = 600;
/// Systems printed per window without `GRID_MAIN_SYSTEMS_TOP`.
const TOP: usize = 40;
/// Systems printed per schedule in the tail lines.
const TAIL: usize = 12;
/// Schedules with tail lines.
const TAIL_SCHEDULES: [&str; 3] = ["Update", "PostUpdate", "PreUpdate"];

thread_local! {
    /// Set on the main thread when the wrappers are installed.
    static MAIN_THREAD: Cell<bool> = const { Cell::new(false) };
}

/// Frames per window from `GRID_MAIN_SYSTEMS` (`1`: `WINDOW`), `None` off.
fn window_frames() -> Option<u64> {
    frames_from("GRID_MAIN_SYSTEMS")
}

fn frames_from(name: &str) -> Option<u64> {
    let frames: u64 = crate::dev::var(name).ok()?.trim().parse().ok()?;
    match frames {
        0 => None,
        1 => Some(WINDOW),
        n => Some(n),
    }
}

/// Systems printed per window: `GRID_MAIN_SYSTEMS_TOP`, else [`TOP`].
fn top() -> usize {
    static LISTED: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *LISTED.get_or_init(|| crate::dev::var("GRID_MAIN_SYSTEMS_TOP").ok().and_then(|n| n.trim().parse().ok()).unwrap_or(TOP))
}

/// Wrap the systems when setup ends: `GRID_MAIN_SYSTEMS` the main and fixed
/// schedules, `GRID_RENDER_SYSTEMS` the render schedule.
pub fn install(app: &mut App, revision: &'static str) {
    if window_frames().is_some() {
        app.add_plugins(MainSystemsPlugin { revision });
    }
    if let Some(window) = frames_from("GRID_RENDER_SYSTEMS") {
        app.add_plugins(render::RenderSystemsPlugin { revision, window });
    }
}

/// Removals of systems that wait until [`wrap`] has run.
#[derive(Resource, Default)]
struct Removals(Vec<fn(&mut App)>);

/// Runs `remove`, which takes systems out of a main schedule. That builds the
/// schedule, and [`wrap`] reaches only the systems of one that is not built
/// yet, so in an app with the timer `remove` waits until the wrapping is done.
pub(crate) fn remove_systems(app: &mut App, remove: fn(&mut App)) {
    if app.is_plugin_added::<MainSystemsPlugin>() {
        app.world_mut().get_resource_or_init::<Removals>().0.push(remove);
    } else {
        remove(app);
    }
}

fn run_removals(app: &mut App) {
    let waiting = app.world_mut().remove_resource::<Removals>().unwrap_or_default();
    for remove in waiting.0 {
        remove(app);
    }
}

struct MainSystemsPlugin {
    revision: &'static str,
}

impl Plugin for MainSystemsPlugin {
    fn build(&self, _app: &mut App) {}

    fn cleanup(&self, app: &mut App) {
        MAIN_THREAD.with(|m| m.set(true));
        let labels = labels(app.world());
        let window = window_frames().unwrap_or(WINDOW);
        let (table, names) = wrap(app.world_mut(), self.revision, &labels, window);
        println!("{}", start_line(&table));
        // Added after the wrap, so the index of every wrapped system stays
        // that of a build without this diagnostic's own system.
        app.insert_resource(MeshCounter(table.clone()))
            .add_systems(Last, count_meshes);
        if crate::dev::var("GRID_MAIN_SYSTEM_NAMES").is_ok_and(|v| v == "1") {
            if DebugName::type_name::<Slot>().to_string().contains("Slot") {
                for (index, name) in names {
                    println!("main_system_name {index} {name}");
                }
            } else {
                println!("main_system_name unavailable: build with --features names (Bevy debug names)");
            }
            crate::log_out::exit(0);
        }
        run_removals(app);
    }
}

/// One wrapped system's time in the current window.
struct Slot {
    name: String,
    ns: AtomicU64,
    main_ns: AtomicU64,
    runs: AtomicU64,
    /// Sum over runs of the time from its main schedule's start to the end
    /// of the run.
    end_ns: AtomicU64,
    /// The same sum to the start of the run.
    start_ns: AtomicU64,
}

#[derive(Resource)]
struct MeshCounter(Arc<Table>);

/// Mesh asset events this frame and the `Mesh3d` entity count; at a
/// window's end, the meshes modified most often and who shows them.
fn count_meshes(
    counter: Res<MeshCounter>,
    mut events: MessageReader<AssetEvent<Mesh>>,
    meshes: Query<(Entity, &Mesh3d)>,
    names: Query<(Option<&Name>, Option<&ChildOf>)>,
    mut ids: Local<std::collections::HashMap<AssetId<Mesh>, u64>>,
    mut frames: Local<u64>,
) {
    let mut modified = 0;
    let mut added = 0;
    for event in events.read() {
        match event {
            AssetEvent::Modified { id } => {
                modified += 1;
                *ids.entry(*id).or_default() += 1;
            }
            AssetEvent::Added { .. } => added += 1,
            _ => {}
        }
    }
    let table = &counter.0;
    table.mesh_modified.fetch_add(modified, Ordering::Relaxed);
    table.mesh_added.fetch_add(added, Ordering::Relaxed);
    table.mesh3d.store(meshes.iter().len() as u64, Ordering::Relaxed);
    *frames += 1;
    if *frames < table.window {
        return;
    }
    *frames = 0;
    let mut top: Vec<(AssetId<Mesh>, u64)> = ids.drain().collect();
    top.sort_by_key(|t| std::cmp::Reverse(t.1));
    top.truncate(TAIL);
    let window = table.windows.load(Ordering::Relaxed);
    for (rank, (id, count)) in top.into_iter().enumerate() {
        let shown: Vec<Entity> = meshes.iter().filter(|m| m.1.id() == id).map(|m| m.0).collect();
        let mut path = Vec::new();
        let mut at = shown.first().copied();
        while let Some(entity) = at.filter(|_| path.len() < 6) {
            let (name, parent) = names.get(entity).unwrap_or((None, None));
            path.push(name.map_or("?".to_string(), |n| n.as_str().replace(' ', "_")));
            at = parent.map(ChildOf::parent);
        }
        println!(
            "main_mesh_source window={window} rank={rank} modified={count} entities={} name={}",
            shown.len(),
            path.join("<")
        );
    }
}

struct Table {
    revision: &'static str,
    /// (schedule, system count), in wrap order.
    schedules: Vec<(String, usize)>,
    slots: Vec<Slot>,
    /// The main order's schedules and their wall-time slots, in run order.
    schedule_slots: Vec<(InternedScheduleLabel, usize)>,
    window: u64,
    frames: AtomicU64,
    windows: AtomicU64,
    /// Time base of the end offsets.
    base: Instant,
    /// Start of the main schedule now running, ns since `base`.
    schedule_start: AtomicU64,
    mesh_modified: AtomicU64,
    mesh_added: AtomicU64,
    mesh3d: AtomicU64,
}

impl Table {
    fn new(
        revision: &'static str,
        schedules: Vec<(String, usize)>,
        slots: Vec<Slot>,
        schedule_slots: Vec<(InternedScheduleLabel, usize)>,
        window: u64,
    ) -> Self {
        Self {
            revision,
            schedules,
            slots,
            schedule_slots,
            window,
            frames: AtomicU64::new(0),
            windows: AtomicU64::new(0),
            base: Instant::now(),
            schedule_start: AtomicU64::new(0),
            mesh_modified: AtomicU64::new(0),
            mesh_added: AtomicU64::new(0),
            mesh3d: AtomicU64::new(0),
        }
    }

    fn since_base(&self) -> u64 {
        self.base.elapsed().as_nanos() as u64
    }
}

impl Slot {
    fn new(name: String) -> Self {
        Self {
            name,
            ns: AtomicU64::new(0),
            main_ns: AtomicU64::new(0),
            runs: AtomicU64::new(0),
            end_ns: AtomicU64::new(0),
            start_ns: AtomicU64::new(0),
        }
    }
}

fn start_line(table: &Table) -> String {
    let counts: Vec<String> = table
        .schedules
        .iter()
        .map(|(s, n)| format!("{s}:{n}"))
        .collect();
    format!(
        "main_systems wrapped={} rev={} systems={}",
        table.slots.len(),
        table.revision,
        counts.join(",")
    )
}

/// The schedules to wrap: `Main`, the main order, `FixedMain`, the fixed
/// order (labels repeated in both orders are wrapped once).
fn labels(world: &World) -> Vec<InternedScheduleLabel> {
    let mut labels: Vec<InternedScheduleLabel> = vec![Main.intern()];
    if let Some(order) = world.get_resource::<MainScheduleOrder>() {
        labels.extend(order.labels.iter().copied());
    }
    labels.push(FixedMain.intern());
    if let Some(order) = world.get_resource::<FixedMainScheduleOrder>() {
        labels.extend(order.labels.iter().copied());
    }
    let mut seen = Vec::new();
    labels.retain(|l| {
        let new = !seen.contains(l);
        seen.push(*l);
        new
    });
    labels
}

/// Wraps every not yet built system of the schedules in `labels`. Returns
/// the shared table and the (`schedule/#index`, Bevy name) pairs.
fn wrap(
    world: &mut World,
    revision: &'static str,
    labels: &[InternedScheduleLabel],
    window: u64,
) -> (Arc<Table>, Vec<(String, String)>) {
    let mut schedules_counts = Vec::new();
    let mut names = Vec::new();
    let mut targets = Vec::new();
    let mut slots = Vec::new();
    let mut schedule_slots = Vec::new();
    if let Some(order) = world.get_resource::<MainScheduleOrder>() {
        for &label in &order.labels {
            schedule_slots.push((label, slots.len()));
            slots.push(Slot::new(format!("{label:?}")));
        }
    }
    let Some(mut schedules) = world.get_resource_mut::<Schedules>() else {
        let table = Table::new(revision, schedules_counts, slots, schedule_slots, window);
        return (Arc::new(table), names);
    };
    for &schedule_label in labels {
        let Some(schedule) = schedules.get_mut(schedule_label) else {
            continue;
        };
        let frame = schedule_label == Main.intern();
        let short = format!("{schedule_label:?}");
        let mut count = 0;
        for (index, (key, system, _)) in schedule.graph().systems.iter().enumerate() {
            let name = format!("{short}/#{index}");
            let full: String = system.name().to_string().split_whitespace().collect();
            names.push((name.clone(), full));
            targets.push((schedule_label, key, frame && system.is_exclusive(), slots.len()));
            slots.push(Slot::new(name));
            count += 1;
        }
        schedules_counts.push((short, count));
    }
    let table = Arc::new(Table::new(
        revision,
        schedules_counts,
        slots,
        schedule_slots,
        window,
    ));
    for (schedule_label, key, frame, slot) in targets {
        let Some(schedule) = schedules.get_mut(schedule_label) else {
            continue;
        };
        let Some(node) = schedule.graph_mut().systems.get_mut(key) else {
            continue;
        };
        let placeholder = SystemWithAccess::new(Box::new(IntoSystem::into_system(|| {})));
        let inner = std::mem::replace(node, placeholder);
        *node = SystemWithAccess::new(Box::new(Timed {
            inner,
            slot,
            frame,
            started: false,
            table: table.clone(),
        }));
    }
    (table, names)
}

/// A system that adds its run and deferred-command time to its slot. The
/// `Main` system also counts frames and prints the window.
struct Timed {
    inner: SystemWithAccess,
    slot: usize,
    frame: bool,
    /// The `Main` system ran once (the startup schedules are done).
    started: bool,
    table: Arc<Table>,
}

impl Timed {
    fn add(&self, from: Instant, run: bool) {
        add_to(&self.table.slots[self.slot], from, run);
    }

    /// `run_main` after its first run: the main order's schedules, each
    /// timed into its slot, inside the same change-tick scope an exclusive
    /// system gets.
    fn run_main_timed(&mut self, world: &mut World) {
        let table = &self.table;
        world.last_change_tick_scope(self.inner.get_last_run(), |world| {
            world.resource_scope(|world, order: Mut<MainScheduleOrder>| {
                for &label in &order.labels {
                    table.schedule_start.store(table.since_base(), Ordering::Relaxed);
                    let from = Instant::now();
                    let _ = world.try_run_schedule(label);
                    if let Some(&(_, slot)) = table.schedule_slots.iter().find(|s| s.0 == label) {
                        add_to(&table.slots[slot], from, true);
                    }
                }
            });
            world.flush();
        });
        let tick = world.increment_change_tick();
        self.inner.set_last_run(tick);
    }
}

fn add_to(slot: &Slot, from: Instant, run: bool) {
    let ns = from.elapsed().as_nanos() as u64;
    slot.ns.fetch_add(ns, Ordering::Relaxed);
    if MAIN_THREAD.with(Cell::get) {
        slot.main_ns.fetch_add(ns, Ordering::Relaxed);
    }
    if run {
        slot.runs.fetch_add(1, Ordering::Relaxed);
    }
}

impl System for Timed {
    type In = ();
    type Out = ();

    fn name(&self) -> DebugName {
        self.inner.name()
    }

    fn system_type(&self) -> TypeId {
        self.inner.system_type()
    }

    fn flags(&self) -> SystemStateFlags {
        self.inner.flags()
    }

    unsafe fn run_unsafe(
        &mut self,
        input: SystemIn<'_, Self>,
        world: UnsafeWorldCell,
    ) -> Result<Self::Out, RunSystemError> {
        let from = Instant::now();
        let result = if self.frame && self.started {
            // SAFETY: the `Main` system is exclusive (checked when wrapped),
            // so the caller gives it the whole world.
            self.run_main_timed(unsafe { world.world_mut() });
            Ok(())
        } else {
            // SAFETY: the caller upholds `run_unsafe`'s contract for this
            // system, whose access is the inner system's.
            unsafe { self.inner.run_unsafe(input, world) }
        };
        self.add(from, true);
        if !self.frame {
            let start = self.table.schedule_start.load(Ordering::Relaxed);
            let began = from.saturating_duration_since(self.table.base).as_nanos() as u64;
            self.table.slots[self.slot].start_ns.fetch_add(began.saturating_sub(start), Ordering::Relaxed);
            let end = self.table.since_base().saturating_sub(start);
            self.table.slots[self.slot].end_ns.fetch_add(end, Ordering::Relaxed);
        }
        if self.frame {
            self.started = true;
            let frames = self.table.frames.fetch_add(1, Ordering::Relaxed) + 1;
            if frames >= self.table.window {
                print_window(&self.table, self.slot);
            }
        }
        result
    }

    fn apply_deferred(&mut self, world: &mut World) {
        let from = Instant::now();
        self.inner.apply_deferred(world);
        self.add(from, false);
    }

    fn queue_deferred(&mut self, world: DeferredWorld) {
        let from = Instant::now();
        self.inner.queue_deferred(world);
        self.add(from, false);
    }

    fn initialize(&mut self, world: &mut World) -> FilteredAccessSet {
        self.inner.initialize(world)
    }

    fn check_change_tick(&mut self, check: CheckChangeTicks) {
        self.inner.check_change_tick(check);
    }

    fn default_system_sets(&self) -> Vec<InternedSystemSet> {
        self.inner.default_system_sets()
    }

    fn get_last_run(&self) -> Tick {
        self.inner.get_last_run()
    }

    fn set_last_run(&mut self, last_run: Tick) {
        self.inner.set_last_run(last_run);
    }
}

/// Window lines, then all slots reset. `frame_slot` is `Main`'s system.
fn print_window(table: &Table, frame_slot: usize) {
    let frames = table.frames.swap(0, Ordering::Relaxed).max(1) as f64;
    let window = table.windows.fetch_add(1, Ordering::Relaxed);
    let ends: Vec<u64> = table
        .slots
        .iter()
        .map(|s| s.end_ns.swap(0, Ordering::Relaxed))
        .collect();
    let taken: Vec<(usize, u64, u64, u64)> = table
        .slots
        .iter()
        .enumerate()
        .map(|(i, s)| {
            (
                i,
                s.ns.swap(0, Ordering::Relaxed),
                s.main_ns.swap(0, Ordering::Relaxed),
                s.runs.swap(0, Ordering::Relaxed),
            )
        })
        .collect();
    let tail = tail_lines(table, window, frames, &taken, &ends);
    println!("{}{tail}", window_lines(table, window, frames, frame_slot, taken));
    println!(
        "main_meshes window={window} mesh3d={} modified={:.2} added={:.2}",
        table.mesh3d.load(Ordering::Relaxed),
        table.mesh_modified.swap(0, Ordering::Relaxed) as f64 / frames,
        table.mesh_added.swap(0, Ordering::Relaxed) as f64 / frames,
    );
}

/// The `TAIL` systems per schedule of `TAIL_SCHEDULES` by mean end offset.
fn tail_lines(
    table: &Table,
    window: u64,
    frames: f64,
    taken: &[(usize, u64, u64, u64)],
    ends: &[u64],
) -> String {
    let mut s = String::new();
    for schedule in TAIL_SCHEDULES {
        let prefix = format!("{schedule}/#");
        let mut rows: Vec<(usize, f64, u64)> = taken
            .iter()
            .filter(|t| t.3 > 0 && table.slots[t.0].name.starts_with(&prefix))
            .map(|t| (t.0, ends[t.0] as f64 / t.3 as f64 / 1e6, t.1))
            .collect();
        rows.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (rank, (i, end_ms, ns)) in rows.into_iter().take(TAIL).enumerate() {
            s += &format!(
                "\nmain_tail window={window} sched={schedule} rank={rank} name={} end_ms={end_ms:.3} ms={:.3}",
                table.slots[i].name,
                ns as f64 / 1e6 / frames
            );
        }
    }
    s
}

/// The text of one window: the header and the [`top`] slots by ns.
fn window_lines(
    table: &Table,
    window: u64,
    frames: f64,
    frame_slot: usize,
    mut taken: Vec<(usize, u64, u64, u64)>,
) -> String {
    let ms = |ns: u64| ns as f64 / 1e6 / frames;
    let main = taken.iter().find(|t| t.0 == frame_slot).map_or(0, |t| t.1);
    let mut s = format!(
        "main_systems window={window} frames={frames:.0} main_ms={:.3} rev={}\nmain_schedules window={window}",
        ms(main),
        table.revision
    );
    for &(_, slot) in &table.schedule_slots {
        let ns = taken.iter().find(|t| t.0 == slot).map_or(0, |t| t.1);
        s += &format!(" {}={:.3}", table.slots[slot].name, ms(ns));
    }
    taken.retain(|t| !table.schedule_slots.iter().any(|s| s.1 == t.0));
    taken.retain(|t| t.1 > 0);
    taken.sort_by_key(|t| std::cmp::Reverse(t.1));
    for (rank, (i, ns, main_ns, runs)) in taken.into_iter().take(top()).enumerate() {
        s += &format!(
            "\nmain_system window={window} rank={rank} name={} ms={:.3} main_thread_ms={:.3} runs={:.2}",
            table.slots[i].name,
            ms(ns),
            ms(main_ns),
            runs as f64 / frames
        );
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(names: &[&str]) -> Table {
        Table::new(
            "test",
            vec![("Update".into(), names.len())],
            names.iter().map(|n| Slot::new((*n).into())).collect(),
            Vec::new(),
            WINDOW,
        )
    }

    /// A removal that waits leaves every system to the timer; the removed one
    /// never runs.
    #[test]
    fn waiting_removals_leave_all_systems_to_the_timer() {
        #[derive(Resource, Default)]
        struct Ran(Vec<u8>);
        fn unwanted(mut ran: ResMut<Ran>) {
            ran.0.push(1);
        }
        let mut app = App::new();
        app.init_resource::<Ran>().add_systems(
            PostUpdate,
            (|mut ran: ResMut<Ran>| ran.0.push(0), unwanted, |mut ran: ResMut<Ran>| ran.0.push(2)).chain(),
        );
        app.world_mut().get_resource_or_init::<Removals>().0.push(|app| {
            let removed = app.remove_systems_in_set(
                PostUpdate,
                unwanted,
                bevy::ecs::schedule::ScheduleCleanupPolicy::RemoveSystemsOnly,
            );
            assert!(matches!(removed, Ok(1)), "{removed:?}");
        });
        let (table, _) = wrap(app.world_mut(), "test", &[PostUpdate.intern()], WINDOW);
        assert_eq!(table.slots.iter().filter(|s| s.name.starts_with("PostUpdate/#")).count(), 3);
        run_removals(&mut app);
        app.update();
        app.update();
        assert_eq!(app.world().resource::<Ran>().0, [0, 2, 0, 2]);
        let runs = |name: &str| table.slots.iter().find(|s| s.name == name).unwrap().runs.load(Ordering::Relaxed);
        assert_eq!([0, 1, 2].map(|i| runs(&format!("PostUpdate/#{i}"))), [2, 0, 2]);
    }

    #[test]
    fn tail_ranks_by_end_offset_per_schedule() {
        let t = table(&["Update/#0", "Update/#1", "PostUpdate/#0"]);
        let taken = vec![(0, 4_000_000, 0, 2), (1, 2_000_000, 0, 2), (2, 2_000_000, 0, 2)];
        let ends = [2_000_000, 6_000_000, 1_000_000];
        let s = tail_lines(&t, 1, 2., &taken, &ends);
        let lines: Vec<&str> = s.lines().filter(|l| !l.is_empty()).collect();
        assert_eq!(
            lines,
            [
                "main_tail window=1 sched=Update rank=0 name=Update/#1 end_ms=3.000 ms=1.000",
                "main_tail window=1 sched=Update rank=1 name=Update/#0 end_ms=1.000 ms=2.000",
                "main_tail window=1 sched=PostUpdate rank=0 name=PostUpdate/#0 end_ms=0.500 ms=1.000",
            ]
        );
    }

    #[test]
    fn window_ranks_by_time_per_frame() {
        let t = table(&["Main/#0", "Update/#0", "Update/#1", "Update/#2"]);
        let taken = vec![
            (0, 20_000_000, 20_000_000, 2),
            (1, 2_000_000, 0, 2),
            (2, 6_000_000, 4_000_000, 4),
            (3, 0, 0, 2),
        ];
        let s = window_lines(&t, 3, 2., 0, taken);
        let lines: Vec<&str> = s.lines().collect();
        assert_eq!(
            lines[0],
            "main_systems window=3 frames=2 main_ms=10.000 rev=test"
        );
        assert_eq!(lines[1], "main_schedules window=3");
        let lines = &lines[1..];
        assert_eq!(
            lines[2],
            "main_system window=3 rank=1 name=Update/#1 ms=3.000 main_thread_ms=2.000 runs=2.00"
        );
        assert!(lines[3].contains("name=Update/#0 ms=1.000 main_thread_ms=0.000 runs=1.00"));
        assert_eq!(lines.len(), 4, "a system that never ran is left out: {s}");
    }

    #[test]
    fn start_line_counts_schedules() {
        let t = table(&["a", "b"]);
        assert_eq!(start_line(&t), "main_systems wrapped=2 rev=test systems=Update:2");
    }

    #[test]
    fn wrapped_systems_still_run_and_are_counted() {
        #[derive(Resource, Default)]
        struct Count(u32);
        let mut app = App::new();
        app.init_resource::<Count>()
            .add_systems(Update, |mut c: ResMut<Count>| c.0 += 1);
        let labels = labels(app.world());
        let (table, names) = wrap(app.world_mut(), "test", &labels, WINDOW);
        assert!(names.iter().any(|(n, _)| n == "Update/#0"), "{names:?}");
        // The first frame runs the original `run_main`, the next two the
        // timed copy of it; each schedule is timed from the second frame.
        app.update();
        app.update();
        app.update();
        assert_eq!(app.world().resource::<Count>().0, 3);
        let update = table.slots.iter().find(|s| s.name == "Update/#0").unwrap();
        assert_eq!(update.runs.load(Ordering::Relaxed), 3);
        assert_eq!(table.frames.load(Ordering::Relaxed), 3);
        let schedule = table.slots.iter().find(|s| s.name == "Update").unwrap();
        assert_eq!(schedule.runs.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn change_detection_survives_the_timed_main() {
        #[derive(Component)]
        struct Marker;
        #[derive(Resource, Default)]
        struct Seen(Vec<usize>);
        #[derive(Resource, Default)]
        struct Frame(usize);
        let mut app = App::new();
        app.init_resource::<Seen>()
            .init_resource::<Frame>()
            .add_systems(Update, |mut commands: Commands, mut f: ResMut<Frame>| {
                f.0 += 1;
                if f.0 == 3 {
                    commands.spawn(Marker);
                }
            })
            .add_systems(
                PostUpdate,
                |added: Query<(), Added<Marker>>, f: Res<Frame>, mut seen: ResMut<Seen>| {
                    if !added.is_empty() {
                        seen.0.push(f.0);
                    }
                },
            );
        let labels = labels(app.world());
        wrap(app.world_mut(), "test", &labels, WINDOW);
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(app.world().resource::<Seen>().0, vec![3]);
    }

    /// 200 frames of random changes to meshes, materials and entities: the
    /// patched check of bevy_pbr finds the entities upstream's filter finds,
    /// and marks the mesh of every entity whose material changed.
    #[test]
    fn material_checks_find_what_bevys_filter_finds() {
        use bevy::asset::prelude::AssetChanged;
        use bevy::asset::{AssetEventSystems, RenderAssetUsages};
        use bevy::mesh::{mark_3d_meshes_as_changed_if_their_assets_changed as mark, PrimitiveTopology};
        use bevy::pbr::{check_entities_needing_specialization, EntitiesNeedingSpecialization};
        type Material = MeshMaterial3d<StandardMaterial>;
        type Upstream = (
            Or<(Changed<Mesh3d>, AssetChanged<Mesh3d>, Changed<Material>, AssetChanged<Material>)>,
            With<Material>,
        );
        type Repainted = Or<(Changed<Material>, AssetChanged<Material>)>;
        #[derive(Resource, Default)]
        struct Expected {
            found: Vec<Entity>,
            unmarked: usize,
        }
        let mut app = App::new();
        app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_resource::<EntitiesNeedingSpecialization<StandardMaterial>>()
            .init_resource::<Expected>()
            .add_systems(
                PostUpdate,
                (
                    mark,
                    check_entities_needing_specialization::<StandardMaterial>,
                    |found: Query<Entity, Upstream>,
                     repainted: Query<Ref<Mesh3d>, Repainted>,
                     mut expected: ResMut<Expected>| {
                        expected.found = found.iter().collect();
                        expected.unmarked = repainted.iter().filter(|mesh| !mesh.is_changed()).count();
                    },
                )
                    .chain()
                    .after(AssetEventSystems),
            );
        let mut state = 7u32;
        let mut random = move |n: usize| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) as usize % n
        };
        let triangle = || Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        let world = app.world_mut();
        // Half of the meshes arrive later, as loaded ones do.
        let meshes: Vec<Handle<Mesh>> = (0..40)
            .map(|i| {
                let mut assets = world.resource_mut::<Assets<Mesh>>();
                if i % 2 == 0 { assets.add(triangle()) } else { assets.reserve_handle() }
            })
            .collect();
        let materials: Vec<Handle<StandardMaterial>> =
            (0..30).map(|_| world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default())).collect();
        let mut entities: Vec<Entity> = (0..200)
            .map(|i| world.spawn((Mesh3d(meshes[i % 40].clone()), MeshMaterial3d(materials[i % 30].clone()))).id())
            .collect();
        for _ in 0..10 {
            world.spawn(Mesh3d(meshes[0].clone()));
        }
        let (mut listed, mut quiet) = (0, 0);
        for frame in 0..200 {
            let world = app.world_mut();
            for _ in 0..random(3) {
                let (mesh, material) = (&meshes[random(40)], &materials[random(30)]);
                let entity = random(entities.len());
                match random(6) {
                    0 => {
                        if let Some(mut m) = world.resource_mut::<Assets<Mesh>>().get_mut(mesh) {
                            m.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[frame as f32, 0., 0.]; 3]);
                        }
                    }
                    1 => world.resource_mut::<Assets<Mesh>>().insert(mesh, triangle()).unwrap(),
                    2 => {
                        if let Some(mut m) = world.resource_mut::<Assets<StandardMaterial>>().get_mut(material) {
                            m.metallic += 0.1;
                        }
                    }
                    3 => _ = world.entity_mut(entities[entity]).insert(Mesh3d(mesh.clone())),
                    4 => _ = world.entity_mut(entities[entity]).insert(MeshMaterial3d(material.clone())),
                    _ => {
                        world.despawn(entities[entity]);
                        entities[entity] = world.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()))).id();
                    }
                }
            }
            app.update();
            let mut found = app.world().resource::<EntitiesNeedingSpecialization<StandardMaterial>>().changed.clone();
            let expected = app.world().resource::<Expected>();
            let mut bevys = expected.found.clone();
            found.sort();
            bevys.sort();
            assert_eq!(found, bevys, "frame {frame}");
            assert_eq!(expected.unmarked, 0, "frame {frame}");
            listed += found.len();
            quiet += usize::from(found.is_empty());
        }
        assert!(listed > 500 && quiet > 30, "{listed} {quiet}");
    }
}
