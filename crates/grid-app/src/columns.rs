//! Change ticks read as whole columns (`Query::contiguous_iter`). Asking
//! thousands of entities one by one whether they changed costs far more than
//! comparing their ticks, which lie side by side in a table.
use bevy::ecs::change_detection::ContiguousRef;
use bevy::tasks::ComputeTaskPool;
use bevy::utils::Parallel;
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Rows of one job of [`each_block`]: a table is cut into blocks of this many.
pub(crate) const BLOCK: usize = 1024;

/// Cuts tables, given by their numbers of rows, into blocks: the table and
/// its rows.
pub(crate) fn blocks(tables: impl Iterator<Item = usize>) -> Vec<(usize, Range<usize>)> {
    let cut = |(table, rows): (usize, usize)| {
        (0..rows).step_by(BLOCK).map(move |from| (table, from..(from + BLOCK).min(rows)))
    };
    tables.enumerate().flat_map(cut).collect()
}

/// Visits all `blocks` on the calling thread and the compute pool together.
/// Each thread keeps its results in its own `S`, which `start` prepares.
pub(crate) fn each_block<S: Default + Send>(
    blocks: &[(usize, Range<usize>)],
    results: &Parallel<S>,
    start: impl Fn(&mut S) + Sync,
    visit: impl Fn(&mut S, usize, Range<usize>) + Sync,
) {
    let next = AtomicUsize::new(0);
    let work = &|| {
        let mut result = results.borrow_local_mut();
        start(&mut result);
        while let Some((table, rows)) = blocks.get(next.fetch_add(1, Ordering::Relaxed)) {
            visit(&mut result, *table, rows.clone());
        }
    };
    let pool = ComputeTaskPool::get();
    pool.scope(|scope| {
        for _ in 1..blocks.len().min(pool.thread_num() + 1) {
            scope.spawn(async move { work() });
        }
        work();
    });
}

/// Sets `changed` for each row of `column` that changed since the system's
/// last run (`Ref::is_changed`).
pub(crate) fn mark_changed<T>(changed: &mut [bool], column: &ContiguousRef<T>) {
    let (last, this) = (column.last_run_tick(), column.this_run_tick());
    for (changed, tick) in changed.iter_mut().zip(column.changed_ticks_slice()) {
        *changed |= tick.is_newer_than(last, this);
    }
}

pub(crate) fn any_changed<T>(column: &ContiguousRef<T>) -> bool {
    let (last, this) = (column.last_run_tick(), column.this_run_tick());
    // Without an early end, so that the comparison runs on many ticks at once.
    column.changed_ticks_slice().iter().fold(false, |any, tick| any | tick.is_newer_than(last, this))
}

pub(crate) fn any_added<T>(column: &ContiguousRef<T>) -> bool {
    let (last, this) = (column.last_run_tick(), column.this_run_tick());
    column.added_ticks_slice().iter().fold(false, |any, tick| any | tick.is_newer_than(last, this))
}

/// Sets `added` for each row of `column` that was added since the system's
/// last run (`Ref::is_added`).
pub(crate) fn mark_added<T>(added: &mut [bool], column: &ContiguousRef<T>) {
    let (last, this) = (column.last_run_tick(), column.this_run_tick());
    for (added, tick) in added.iter_mut().zip(column.added_ticks_slice()) {
        *added |= tick.is_newer_than(last, this);
    }
}
