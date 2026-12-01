//! `--headless` runs, moved out of main.rs (FIDELITY_BACKLOG row 143): the system error handler and the exit when the race is over.

use super::*;

/// `--headless` error handler: log each distinct system error once, then skip.
pub(crate) fn headless_error(error: bevy::ecs::error::BevyError, ctx: bevy::ecs::error::ErrorContext) {
    static SEEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let text = format!("{} {error}", ctx.name());
    let mut seen = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !seen.contains(&text) {
        println!("drive_headless version=1 event=skipped_system error={:?}", text);
        seen.push(text);
    }
}

/// `--headless`: leave when the race is over (every car finished or out),
/// at a driving pause or at the scripted tick limit. A race started from the
/// menu leaves as `event_menu::leave` does, so `--career-result` is written.
pub(crate) fn headless_exit(
    driving: Res<Driving>,
    trial: Option<Res<time_trial::Trial>>,
    from_menu: Option<Res<event_menu::FromMenu>>,
    mut exit: MessageWriter<AppExit>,
    mut done: Local<bool>,
) {
    if *done {
        return;
    }
    let over = match &driving.opponents {
        Some(o) => o.standings.over(),
        None => trial.as_ref().is_some_and(|t| t.finished()),
    };
    let limit = driving
        .scripted_ticks
        .is_some_and(|n| driving.runtime.ticks >= n);
    let reason = if driving.failure.is_some() {
        "pause"
    } else if over {
        "race_over"
    } else if limit {
        "tick_limit"
    } else {
        return;
    };
    *done = true;
    println!(
        "drive_headless version=1 event=exit reason={reason} tick={}",
        driving.runtime.ticks
    );
    if reason == "pause" {
        exit.write(AppExit::from_code(2));
    } else {
        event_menu::leave(&mut exit, from_menu.is_some());
    }
}
