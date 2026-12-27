//! Change ticks read as whole columns (`Query::contiguous_iter`). Asking
//! thousands of entities one by one whether they changed costs far more than
//! comparing their ticks, which lie side by side in a table.
use bevy::ecs::change_detection::ContiguousRef;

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
