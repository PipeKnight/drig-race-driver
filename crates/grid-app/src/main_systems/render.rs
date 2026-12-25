//! `GRID_RENDER_SYSTEMS=<frames>` (`1`: 600): the render thread's timeline
//! per system. Wraps every system of the render world's `Render` schedule in
//! main_systems.rs's timer and prints, per window of frames:
//! - `render_systems window=N frames= systems=`
//! - `render_system window=N name=<index> start_ms= end_ms= ms= runs= system=`
//!   for every system above `MIN_MS`, in the order they start. Start and end
//!   are means from the schedule's start; systems that overlap ran at the
//!   same time, so what a section of `frame_stats` waits for is the system
//!   that ends last in it (its markers are in the list as `frame_split::*`).
//!   `ms` includes the system's deferred commands.
//!
//! Names need a build with `--features names`. Off by default.
use super::{Slot, Table, wrap};
use bevy::ecs::schedule::ScheduleLabel;
use bevy::prelude::*;
use bevy::render::{Render, RenderApp, RenderSystems};
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// Systems below this mean time per frame are left out.
const MIN_MS: f64 = 0.01;

pub(super) struct RenderSystemsPlugin {
    pub revision: &'static str,
    pub window: u64,
}

#[derive(Resource)]
struct Timeline {
    table: Arc<Table>,
    names: Vec<(String, String)>,
}

impl Plugin for RenderSystemsPlugin {
    fn build(&self, _app: &mut App) {}

    // Not `cleanup`: pipelined rendering takes the render app away in its own.
    fn finish(&self, app: &mut App) {
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        let (table, names) = wrap(render.world_mut(), self.revision, &[Render.intern()], self.window);
        println!("render_systems wrapped={} rev={}", table.slots.len(), table.revision);
        render.insert_resource(Timeline { table, names }).add_systems(
            Render,
            (begin.before(RenderSystems::ExtractCommands), end.after(RenderSystems::PostCleanup)),
        );
    }
}

fn begin(line: Res<Timeline>) {
    line.table.schedule_start.store(line.table.since_base(), Ordering::Relaxed);
}

fn end(line: Res<Timeline>) {
    let table = &line.table;
    let frames = table.frames.fetch_add(1, Ordering::Relaxed) + 1;
    if frames >= table.window {
        table.frames.store(0, Ordering::Relaxed);
        let window = table.windows.fetch_add(1, Ordering::Relaxed);
        println!("{}", lines(&table.slots, &line.names, window, frames));
    }
}

/// One window's text; every slot is reset.
fn lines(slots: &[Slot], names: &[(String, String)], window: u64, frames: u64) -> String {
    let mut rows = Vec::new();
    for (slot, (name, full)) in slots.iter().zip(names) {
        let [ns, runs, start, end] =
            [&slot.ns, &slot.runs, &slot.start_ns, &slot.end_ns].map(|v| v.swap(0, Ordering::Relaxed) as f64);
        slot.main_ns.store(0, Ordering::Relaxed);
        let ms = ns / 1e6 / frames as f64;
        if runs > 0. && ms >= MIN_MS {
            rows.push((start / runs / 1e6, end / runs / 1e6, ms, runs / frames as f64, name, full));
        }
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut s = format!("render_systems window={window} frames={frames} systems={}", rows.len());
    for (start, end, ms, runs, name, full) in rows {
        s += &format!(
            "\nrender_system window={window} name={name} start_ms={start:.3} end_ms={end:.3} ms={ms:.3} runs={runs:.2} system={full}"
        );
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn systems_are_listed_in_the_order_they_start_and_reset() {
        let slot = |ns: u64, runs: u64, start: u64, end: u64| {
            let s = Slot::new(String::new());
            for (to, v) in [(&s.ns, ns), (&s.runs, runs), (&s.start_ns, start), (&s.end_ns, end)] {
                to.store(v, Ordering::Relaxed);
            }
            s
        };
        let slots = [
            slot(4_000_000, 2, 6_000_000, 10_000_000),
            slot(2_000_000, 2, 1_000_000, 3_000_000),
            slot(1_000, 2, 0, 1_000),
            slot(0, 0, 0, 0),
        ];
        let names: Vec<_> = (0..4).map(|i| (format!("Render/#{i}"), format!("s{i}"))).collect();
        assert_eq!(
            lines(&slots, &names, 3, 2),
            "render_systems window=3 frames=2 systems=2\n\
             render_system window=3 name=Render/#1 start_ms=0.500 end_ms=1.500 ms=1.000 runs=1.00 system=s1\n\
             render_system window=3 name=Render/#0 start_ms=3.000 end_ms=5.000 ms=2.000 runs=1.00 system=s0"
        );
        assert_eq!(lines(&slots, &names, 4, 2), "render_systems window=4 frames=2 systems=0");
    }
}
