//! DRIG patch (row 469): per-frame command census for the render thread.
//!
//! `GRID_WGPU_CMD_STATS=1` counts, per pass label, the passes, draws, indirect draws,
//! pipeline and bind group changes and buffer bindings that each encoded pass recorded,
//! plus copies and compute dispatches. Every `GRID_WGPU_CMD_STATS_FRAMES` presents (default
//! 600) it prints the per-frame means to stderr as `wgpu_cmd_stats` lines and resets.
//! Labels have their digits replaced by `#`, so numbered spans fold into one row. Off by
//! default: the hooks then cost one relaxed load.

use alloc::{string::String, vec::Vec};
use core::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::{collections::HashMap, sync::Mutex};

#[derive(Default, Clone, Copy)]
pub(crate) struct PassCounts {
    pub passes: u64,
    pub draws: u64,
    pub indirect_calls: u64,
    pub indirect_max_draws: u64,
    pub pipelines: u64,
    pub bind_groups: u64,
    pub buffers: u64,
    pub dispatches: u64,
}

impl PassCounts {
    fn add(&mut self, o: &PassCounts) {
        self.passes += o.passes;
        self.draws += o.draws;
        self.indirect_calls += o.indirect_calls;
        self.indirect_max_draws += o.indirect_max_draws;
        self.pipelines += o.pipelines;
        self.bind_groups += o.bind_groups;
        self.buffers += o.buffers;
        self.dispatches += o.dispatches;
    }
}

static STATE: AtomicU8 = AtomicU8::new(0);
static FRAMES: AtomicU64 = AtomicU64::new(0);
static COPIES: AtomicU64 = AtomicU64::new(0);
static TABLE: Mutex<Option<HashMap<(bool, String), PassCounts>>> = Mutex::new(None);

#[inline]
pub(crate) fn on() -> bool {
    match STATE.load(Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ => {
            let enabled = std::env::var("GRID_WGPU_CMD_STATS").is_ok_and(|v| v == "1");
            STATE.store(if enabled { 2 } else { 1 }, Ordering::Relaxed);
            enabled
        }
    }
}

fn fold(label: Option<&str>) -> String {
    label
        .unwrap_or("<unlabelled>")
        .chars()
        .map(|c| if c.is_ascii_digit() { '#' } else { c })
        .collect()
}

/// Adds one encoded pass. `compute` separates compute passes from render passes.
pub(crate) fn record_pass(compute: bool, label: Option<&str>, counts: &PassCounts) {
    let mut table = TABLE.lock().unwrap();
    table
        .get_or_insert_with(HashMap::new)
        .entry((compute, fold(label)))
        .or_default()
        .add(counts);
}

pub(crate) fn record_copy() {
    if on() {
        COPIES.fetch_add(1, Ordering::Relaxed);
    }
}

/// Called once per surface present; prints and resets every N frames.
pub(crate) fn on_present() {
    if !on() {
        return;
    }
    let frames = FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
    let every = std::env::var("GRID_WGPU_CMD_STATS_FRAMES")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(600);
    if frames < every {
        return;
    }
    FRAMES.store(0, Ordering::Relaxed);
    let copies = COPIES.swap(0, Ordering::Relaxed);
    let rows: Vec<((bool, String), PassCounts)> = TABLE
        .lock()
        .unwrap()
        .take()
        .map(|t| t.into_iter().collect())
        .unwrap_or_default();
    let f = frames as f64;
    let mut total = PassCounts::default();
    let mut compute_passes = 0;
    for ((compute, _), c) in &rows {
        total.add(c);
        if *compute {
            compute_passes += c.passes;
        }
    }
    std::eprintln!(
        "wgpu_cmd_stats frames={frames} per_frame: render_passes={:.1} compute_passes={:.1} draws={:.1} indirect_calls={:.1} indirect_max_draws={:.1} pipelines={:.1} bind_groups={:.1} buffers={:.1} dispatches={:.1} copies={:.1} labels={}",
        (total.passes - compute_passes) as f64 / f,
        compute_passes as f64 / f,
        total.draws as f64 / f,
        total.indirect_calls as f64 / f,
        total.indirect_max_draws as f64 / f,
        total.pipelines as f64 / f,
        total.bind_groups as f64 / f,
        total.buffers as f64 / f,
        total.dispatches as f64 / f,
        copies as f64 / f,
        rows.len(),
    );
    let mut rows = rows;
    rows.sort_by_key(|(_, c)| core::cmp::Reverse(c.draws + c.indirect_calls + c.bind_groups + c.pipelines + c.dispatches));
    for ((compute, label), c) in rows.iter().take(40) {
        std::eprintln!(
            "wgpu_cmd_stats_pass kind={} passes={:.2} draws={:.1} indirect_calls={:.1} indirect_max_draws={:.1} pipelines={:.1} bind_groups={:.1} buffers={:.1} dispatches={:.1} label={label}",
            if *compute { "compute" } else { "render" },
            c.passes as f64 / f,
            c.draws as f64 / f,
            c.indirect_calls as f64 / f,
            c.indirect_max_draws as f64 / f,
            c.pipelines as f64 / f,
            c.bind_groups as f64 / f,
            c.buffers as f64 / f,
            c.dispatches as f64 / f,
        );
    }
}
