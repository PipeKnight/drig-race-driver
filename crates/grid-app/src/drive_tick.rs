//! Fixed-tick driving systems moved out of main.rs (FIDELITY_BACKLOG row 143): the drive tick, driver actions, resets and restarts, derby endpoint and exit logs.

use super::*;

/// The race is frozen and `drive_tick` ticks no car: a single-car event at
/// the player's finish or retirement, a field race once every car finished or is out. A
/// field race freezes without the player's finish too: a wreck or Retire from
/// Race finalises the standings, and so does F. The sounds stop on the same
/// rule (`engine_sound::Listening::stopped`, backlog row 95).
pub(crate) fn race_frozen(trial: Option<&time_trial::Trial>, driving: &Driving) -> bool {
    trial.is_some_and(|t| frozen(t.finished() || t.solo_retired, driving.opponents.as_ref().map(|o| o.standings.over())))
}

/// The driving script's last tick ran (`--drive-ticks`, the front end's auto
/// races): `drive_tick` ticks no car from here on, as at a pause. The sounds
/// stop on it too (`engine_sound::Listening::stopped`, backlog row 273).
pub(crate) fn script_ended(driving: &Driving) -> bool {
    driving.scripted_ticks.is_some_and(|n| driving.runtime.ticks >= n)
}

/// [`race_frozen`] from the solo attempt's end and, in a field race, whether
/// the standings are over.
pub(crate) fn frozen(solo_over: bool, over: Option<bool>) -> bool {
    over.unwrap_or(solo_over)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn drive_tick(
    mut driving: ResMut<Driving>,
    actions: Res<input::Actions>,
    mut shifts: ResMut<input::ShiftQueue>,
    mut trial: Option<ResMut<time_trial::Trial>>,
    mut prop_script: Option<ResMut<dynamic_props::PropScript>>,
    // Last `drive_input` record (segment, controls, hold) for `grid-soak replay-log`.
    mut recorded: Local<Option<(u64, grid_tools::source_vehicle::Controls, bool)>>,
    // The player's inputs for Flashback (logged, or given back when ticks run again).
    mut inputs: Option<ResMut<flashback::Inputs>>,
    cine: Option<Res<cine::Cine>>,
    // Window runs: the race starts once the pipeline warm-up is done.
    mut start_hold: Option<ResMut<pipeline_warmup::StartHold>>,
    warmup: Option<Res<pipeline_warmup::Warmup>>,
    grid_presentation: Option<Res<race_start::Presentation>>,
    mut solo: Option<ResMut<SoloPilot>>,
    post: Option<Res<crate::post_race::PostRace>>,
) {
    let _tick_timer = grid_tools::perf::Timer::start(grid_tools::perf::Stage::DriveTick);
    let _lap = frame_split::Lap::new(frame_split::lap::DRIVE_TICK);
    driving.keep_previous_poses();
    // One queued gear edge per fixed tick, dropped when the tick does not run.
    let before_lights = grid_presentation.as_ref().is_some_and(|p| !p.lights());
    let shift = shifts.pop().filter(|_| !before_lights);
    // An online race goes on behind the menu (`crate::online`).
    let online = driving.opponents.as_ref().is_some_and(|o| o.online.is_some());
    let menu = driving.paused;
    if (menu && !online) || driving.failure.is_some() || script_ended(&driving) {
        return;
    }
    if start_hold
        .as_mut()
        .is_some_and(|h| h.hold(driving.runtime.ticks == 0, warmup.as_ref().is_none_or(|w| w.ready())))
    {
        return;
    }
    if online
        && driving.runtime.ticks == 0
        && let Some(Opponents { online: Some(online), multi, .. }) = &mut driving.opponents
        && online.waits(multi)
    {
        return;
    }
    // Diagnostics tick_delay_ms: a forced slow tick (docs/FRAME_STEPPING.md).
    if let Some(ms) = settings::diagnostics().tick_delay_ms.filter(|ms| *ms > 0.) {
        std::thread::sleep(Duration::from_secs_f64(ms / 1000.));
    }
    // During the countdown the engine keeps running and the player may rev.
    // Grid hold: the original publishes handbrake +E38 = 1 from the restart
    // to GO and passes throttle through (row 332 capture,
    // docs/LAUNCH_AND_GRID_START.md). The reconstructed controls engage the
    // clutch with the handbrake (1640 -> E34), so the car stays put and
    // releasing it at GO launches with wheelspin.
    // Race over (every car finished or out, or ended with F): frozen result.
    if race_frozen(trial.as_deref(), &driving) {
        return;
    }
    // After the player's finish the opponents race on until every car has
    // finished [V: a single-player lap race ends when all cars complete the
    // laps, docs/RACE_RULES_RESEARCH.md].
    let cooldown = trial.as_ref().is_some_and(|t| t.finished()) && driving.opponents.is_some();
    let held = trial.as_ref().is_some_and(|t| !t.driving()) && !cooldown;
    if let Some(trial) = trial.as_mut()
        && held
    {
        if trial.finished() {
            return;
        }
        if !before_lights {
            trial.countdown();
            if grid_presentation.is_some() && trial.driving() {
                log_line!("race_start_presentation segment={} phase=Go tick={}", driving.segment, driving.runtime.ticks);
            }
        }
    }
    let driving = &mut *driving;
    // The first tick after GO: every first lap counts from here.
    if !held && trial.as_ref().is_some_and(|t| t.driving() && t.race_time(driving.runtime.ticks).is_none()) {
        let go = driving.runtime.ticks as f64 * f64::from(grid_tools::source_vehicle::DELTA);
        let field = driving.opponents.iter_mut().flat_map(|o| &mut o.multi.cars[1..]);
        for lap in std::iter::once(&mut driving.runtime).chain(field).filter_map(|car| car.lap.as_mut()) {
            lap.release(go);
        }
    }
    let autopilot = if !held
        && let Some(opponents) = &mut driving.opponents
        && let Some(pilot) = match &mut opponents.autopilot {
            Some(pilot) => Some(pilot),
            None if cooldown => Some(opponents.after_finish.get_or_insert_with(|| {
                let mut pilot = opponents.drivers[0].clone();
                pilot.reset();
                pilot
            })),
            None => None,
        } {
        use grid_tools::ai_driver::{Other, View};
        let car = &driving.runtime;
        let others: Vec<Other> = opponents
            .multi
            .cars
            .iter()
            .enumerate()
            .take(opponents.standings.len())
            .skip(1)
            .map(|(i, c)| Other::of(i as u32 + 1, c))
            .chain(opponents.traffic.iter().flat_map(|t| t.others(&opponents.multi)))
            .collect();
        let view = View::of(car, opponents.multi.obstruction(0));
        // The car's own finish (race status +2) starts the post-finish
        // racing states: cruise after the line.
        pilot.finished =
            opponents.standings.status(0) == grid_tools::race::Status::Finished;
        pilot.race = grid_tools::ai_driver::RaceView {
            place: opponents.standings.position(0).saturating_sub(1) as u32,
            cars: opponents.standings.len() as u32,
            progress: opponents.standings.laps_covered(0) as f32,
        };
        let controls = pilot.controls(
            &opponents.ai,
            &view,
            &others,
            grid_tools::source_vehicle::DELTA,
        );
        driving.runtime.set_ai_packet(pilot.reverse_request());
        let other = opponents.multi.cars.get(1);
        Some(other.map_or(controls, |other| pair_pilot::staged(controls, &driving.runtime, other)))
    } else if !held
        && driving.opponents.is_none()
        && let Some(solo) = solo.as_mut()
    {
        let SoloPilot { ai, pilot } = &mut **solo;
        let view = grid_tools::ai_driver::View::of(&driving.runtime, [0.; 3]);
        let controls = pilot.controls(ai, &view, &[], grid_tools::source_vehicle::DELTA);
        driving.runtime.set_ai_packet(pilot.reverse_request());
        Some(controls)
    } else {
        None
    };
    let mut applied = None;
    let by_ai = autopilot.is_some();
    let mut controls = if let Some(controls) = autopilot {
        forced_controls(controls, driving.runtime.ticks + 1)
    } else if let Some(controls) = cine.as_ref().and_then(|c| c.controls(driving.runtime.ticks + 1)) {
        controls
    } else if driving.scripted_ticks.is_some()
        && let Some(script) = prop_script.as_mut()
    {
        let broken_at = driving
            .opponents
            .as_ref()
            .map_or(driving.runtime.dynamic_props(), |o| o.multi.dynamic_props())
            .and_then(|p| p.events.first())
            .map(|e| e.tick);
        script.0.controls(
            driving.runtime.pose(),
            driving.runtime.velocity(),
            broken_at,
            driving.runtime.ticks,
        )
    } else if driving.scripted_ticks.is_some() {
        grid_tools::source_vehicle::Controls {
            handbrake: driving
                .handbrake_from
                .is_some_and(|t| driving.runtime.ticks >= t),
            ..driving.scripted
        }
    } else {
        let (controls, shift) = flashback::player(
            inputs.as_deref_mut(),
            driving.runtime.ticks + 1,
            actions.controls(),
            shift,
        );
        // The request reaches the car only with a manual gearbox; it is
        // recorded for grid-soak replay-log.
        if driving.runtime.assists.transmission
            == grid_tools::source_vehicle::assists::Transmission::Manual
        {
            applied = shift;
        }
        assists::request_shift(shift, &mut driving.runtime);
        controls
    };
    if held {
        controls = grid_tools::source_vehicle::Controls {
            throttle: controls.throttle,
            handbrake: true,
            ..Default::default()
        };
    }
    if menu {
        // Only online: nobody steers while the menu is open.
        controls = Default::default();
    }
    // A reset job ignores the car's input from the fade start until the
    // placement (0x606990), whoever drives it.
    controls = driving.auto_reset.controls(controls);
    // Player input record: every change, gear request and segment start.
    let now = (driving.segment, controls, held);
    if *recorded != Some(now) || applied.is_some() {
        log_line!(
            "drive_input version=1 segment={} tick={} throttle={} brake={} steering={} handbrake={} shift={} hold={}",
            driving.segment,
            driving.runtime.ticks + 1,
            controls.throttle,
            controls.brake,
            controls.steering,
            controls.handbrake,
            grid_tools::soak::shift_name(applied),
            u8::from(held)
        );
        *recorded = Some(now);
    }
    let driving = &mut *driving;
    let was_wrecked = driving.runtime.wrecked();
    let result = if let Some(opponents) = &mut driving.opponents {
        // One common shared-world tick: the player runtime occupies car slot 0.
        use grid_tools::ai_driver::{Other, View};
        let mut all = vec![controls];
        // Car 0 of the shared world is the player runtime, held outside it here.
        let cars: Vec<Other> = std::iter::once(&driving.runtime)
            .chain(opponents.multi.cars.iter().skip(1))
            .take(opponents.standings.len())
            .enumerate()
            .map(|(i, c)| Other::of(i as u32 + 1, c).human(i == 0))
            .collect();
        let ai_timer = grid_tools::perf::Timer::start(grid_tools::perf::Stage::AiDrivers);
        // Race manager (catch-up, choreographer) before the AI update.
        if !held && !online {
            use grid_tools::race::Status;
            let racing: Vec<bool> = (0..opponents.standings.len())
                .map(|i| {
                    opponents.standings.status(i) == Status::Racing
                        && opponents.multi.retirement(i).is_none()
                })
                .collect();
            let finishes: Vec<Option<f64>> = (0..opponents.standings.len())
                .map(|i| {
                    (opponents.standings.status(i) == Status::Finished)
                        .then(|| opponents.standings.finished(i))
                        .flatten()
                })
                .collect();
            opponents.pacing.tick_with_player(
                &opponents.ai.line,
                &mut driving.runtime,
                opponents.autopilot.as_mut(),
                &mut opponents.multi,
                &mut opponents.drivers,
                &racing,
                &finishes,
                grid_tools::source_vehicle::DELTA,
            );
            let tick = driving.runtime.ticks + 1;
            opponents.ai_messages.retain(|&(segment, t, _)| segment == driving.segment && t + 60 > tick);
            opponents
                .ai_messages
                .extend(opponents.pacing.messages.iter().map(|&m| (driving.segment, tick, m)));
            for line in &opponents.pacing.log {
                log_line!(
                    "drive_ai_event version=1 segment={} tick={} {line}",
                    driving.segment,
                    driving.runtime.ticks + 1
                );
            }
        }
        // Civilian cars come, go and drive; they stand until GO.
        let civilian = drive_traffic(&mut driving.runtime, opponents, &cars, held, driving.segment);
        let traffic = opponents.traffic.as_ref().map_or_else(Vec::new, |t| t.others(&opponents.multi));
        for (i, driver) in opponents.drivers.iter_mut().enumerate() {
            let car = &opponents.multi.cars[i + 1];
            all.push(if opponents.multi.hidden(i + 1) {
                // A wreck taken off the track drives no more.
                grid_tools::source_vehicle::Controls::default()
            } else if held {
                // The start controller's S for this car: the intro and pan
                // cameras hold or rev the field, the lights give S = 0.
                let state = grid_presentation
                    .as_ref()
                    .map_or(grid_tools::ai_driver::START_STATE_AT_LIGHTS, |p| p.start_state(i + 1));
                grid_tools::source_vehicle::Controls {
                    throttle: driver.held_throttle(state, grid_tools::source_vehicle::DELTA),
                    handbrake: true,
                    ..Default::default()
                }
            } else {
                let others: Vec<Other> = cars
                    .iter()
                    .enumerate()
                    .filter(|&(j, _)| j != i + 1 && !opponents.multi.hidden(j))
                    .map(|(_, o)| *o)
                    .chain(traffic.iter().copied())
                    .collect();
                let view = View::of(car, opponents.multi.obstruction(i + 1));
                // Race place for the drift test (read only in drift events).
                driver.finished = opponents.standings.status(i + 1)
                    == grid_tools::race::Status::Finished;
                driver.race = grid_tools::ai_driver::RaceView {
                    place: opponents.standings.position(i + 1).saturating_sub(1) as u32,
                    cars: opponents.standings.len() as u32,
                    progress: opponents.standings.laps_covered(i + 1) as f32,
                };
                driver.controls(
                    &opponents.car_ai[i],
                    &view,
                    &others,
                    grid_tools::source_vehicle::DELTA,
                )
            });
        }
        if !held {
            for (car, driver) in opponents.multi.cars[1..].iter_mut().zip(&opponents.drivers) {
                car.set_ai_packet(driver.reverse_request());
            }
        }
        all.extend(civilian);
        drop(ai_timer);
        std::mem::swap(&mut driving.runtime, &mut opponents.multi.cars[0]);
        if let Some(other) = &mut opponents.online {
            let ticks = opponents.multi.cars[0].ticks;
            all[1] = other.drive(&mut opponents.multi, ticks, all[1]);
        }
        let multi_lap = frame_split::Lap::new(frame_split::lap::MULTI);
        let staged = cine.as_ref().map_or(Ok(()), |c| c.stage(&mut opponents.multi, &mut all));
        let mut result = staged.and_then(|()| opponents.multi.tick(&all));
        drop(multi_lap);
        if let Some(other) = opponents.online.as_mut().filter(|_| result.is_ok()) {
            let pilot = opponents.autopilot.as_ref().or(opponents.after_finish.as_ref());
            let packet = pilot.filter(|_| by_ai).map(|p| p.reverse_request());
            other.ticked(&mut opponents.multi, controls, packet);
        }
        if result.is_ok()
            && let Some(wheel) = forced_wheel_loss(opponents.multi.cars[0].ticks)
        {
            let tick = opponents.multi.cars[0].ticks;
            result = opponents.multi.force_wheel_loss(0, wheel).map(|lost| {
                log_line!("drive_forced_wheel_loss version=1 tick={tick} wheel={wheel} lost={lost}");
            });
        }
        let tick = opponents.multi.cars[0].ticks;
        for (part, state) in forced_parts(settings::diagnostics().part_state.as_deref(), tick) {
            result = result.and_then(|()| {
                let done = opponents.multi.force_part(0, part, state)?;
                log_line!("drive_forced_part version=1 tick={tick} part={part} state={state:?} done={done}");
                Ok(())
            });
        }
        for damage in forced_damage(settings::diagnostics().part_state.as_deref(), tick) {
            log_line!("drive_forced_damage version=1 tick={tick} damage={damage:?}");
            let car = &mut opponents.multi.cars[0];
            match damage {
                ForcedDamage::Flat(wheel) => car.blow_tyre(wheel),
                ForcedDamage::Engine(level) => car.raise_engine_damage(level, level),
            }
        }
        std::mem::swap(&mut driving.runtime, &mut opponents.multi.cars[0]);
        if result.is_ok() {
            // The player's own records: the report follows the player's
            // contacts, not every contact in the field.
            driving.runtime.last_body_contacts = opponents.multi.body_contacts_of(0);
            // A car whose own stage failed is held and out of the race; the
            // rest of the field races on (S3, docs/RUNTIME_LIMITS_AUDIT.md).
            // A failed shared step ran again without the bodies it came from.
            if let Some(contained) = opponents.multi.contained() {
                log_line!(
                    "drive_step_contained version=1 segment={} tick={} error={:?} left_out={:?}",
                    driving.segment,
                    contained.tick,
                    contained.error.0,
                    contained.left_out
                );
            }
            if let Some((pairs, error)) = grid_world::unanswered::take() {
                log_line!("drive_pair_dropped version=1 segment={} pairs={pairs} error={:?}", driving.segment, error.0);
            }
            for &i in opponents.multi.newly_retired() {
                let Some(retirement) = opponents.multi.retirement(i) else {
                    continue;
                };
                let name = opponents.names.get(i).map_or("car", String::as_str);
                log_line!(
                    "drive_car_retired version=1 segment={} tick={} car={i} name={name:?} error={:?}",
                    driving.segment,
                    retirement.tick,
                    retirement.error.0
                );
                // The other player's result comes from its owner.
                if i >= opponents.race_cars() || (online && i > 0) {
                    continue;
                }
                opponents
                    .standings
                    .retire(i, grid_tools::race::Out::Retired);
                driving.notices.push(if i == 0 {
                    format!("Your car retired: {}{}", retirement.error, if online { "" } else { ". R restarts" })
                } else {
                    format!("{name} retired: {}", retirement.error)
                });
            }
        }
        opponents.throttles = all[1..]
            .iter()
            .enumerate()
            .map(|(k, c)| {
                if opponents.multi.retirement(k + 1).is_some() {
                    0.
                } else {
                    c.throttle
                }
            })
            .collect();
        result
    } else if let Some(geometry) = &mut driving.geometry {
        if driving.runtime.deformation_enabled {
            driving
                .runtime
                .tick_with_deforming_body_geometry(controls, geometry)
        } else {
            driving.runtime.tick_with_body_geometry(controls, geometry)
        }
    } else {
        driving.runtime.tick(controls)
    };
    let _race_timer = grid_tools::perf::Timer::start(grid_tools::perf::Stage::RaceUpdate);
    // A refused solo tick (practice, time trial) places the car back on the
    // reset line at once instead of pausing (S3, docs/RUNTIME_LIMITS_AUDIT.md);
    // the shared world retires the failing car inside `MultiRuntime::tick`.
    let result = match result {
        Err(error) if driving.opponents.is_none() => {
            let tick = driving.runtime.ticks + 1;
            match driving.auto_reset.recover(
                &mut driving.runtime,
                driving.reset_tracker.as_ref(),
                tick,
            ) {
                Ok(placed) => {
                    log_line!(
                        "drive_recovered version=1 segment={} tick={tick} error={:?} point={:?} distance={}",
                        driving.segment,
                        error.0,
                        placed.point,
                        placed.distance
                    );
                    driving.report("recovered", controls);
                    driving
                        .notices
                        .push(format!("Car reset after a simulation error: {error}"));
                    if let Some(trial) = trial.as_mut()
                        && !trial.invalidate(driving.runtime.ticks, &driving.runtime.lap_events)
                        && let Some(lap) = &mut driving.runtime.lap
                        && lap.elapsed().is_some()
                    {
                        lap.current_valid = false;
                    }
                    return;
                }
                Err(refused) => {
                    log_line!(
                        "drive_recovered version=1 segment={} tick={tick} error={:?} refused={:?}",
                        driving.segment,
                        error.0,
                        refused.0
                    );
                    Err(error)
                }
            }
        }
        other => other,
    };
    if let Err(error) = result {
        let text = format!("tick {}: {error}; R resets", driving.runtime.ticks + 1);
        error!("driving paused: {text}");
        driving.failure = Some(text);
        driving.report("failure", controls);
    } else {
        // The reset job: the auto trigger (nearly still on the side or roof
        // for 2 s) or the pause menu's request, the fade, the placement and
        // the ghost tail. A failed placement is logged, the job ends and the
        // car drives on where it is.
        let clock = trial
            .as_ref()
            .and_then(|t| t.race_time(driving.runtime.ticks))
            .map_or(
                driving.runtime.ticks as f32 * grid_tools::source_vehicle::DELTA,
                |t| t as f32,
            );
        let player = &mut driving.runtime;
        let shared = driving.opponents.as_mut().map(|o| &mut o.multi);
        let line = driving.reset_tracker.as_ref();
        match driving.auto_reset.update(player, shared, line, clock) {
            Ok(Some(event)) => log_reset(driving.segment, driving.runtime.ticks, &event),
            Ok(None) => {}
            Err(error) => {
                driving.auto_reset.job = None;
                if let Some(o) = &mut driving.opponents {
                    o.multi.set_ghost(0, false);
                }
                log_line!(
                    "drive_reset version=2 segment={} tick={} error={:?}",
                    driving.segment,
                    driving.runtime.ticks,
                    error.0
                );
            }
        }
        // Trial bookkeeping never stops physics: a refused tick invalidates
        // the lap and the trial clock runs on. A wrecked car that rolls over the
        // line finishes nothing: the original goes on to the wreck screen, and
        // both its ways out drop the run (Restart, Retire 0x585E00).
        let events: &[_] = if was_wrecked { &[] } else { &driving.runtime.lap_events };
        if !held
            && let Some(trial) = trial.as_mut()
            && trial.driving()
            && let Err(error) = trial.tick(driving.runtime.ticks, events)
        {
            log_line!(
                "drive_trial_event version=1 type=refused tick={} error={:?}",
                driving.runtime.ticks,
                error.message
            );
            if !trial.invalidate(driving.runtime.ticks, &driving.runtime.lap_events)
                && let Some(lap) = &mut driving.runtime.lap
                && lap.elapsed().is_some()
            {
                lap.current_valid = false;
            }
        }
        if !held
            && let (Some(trial), Some(opponents)) = (trial.as_ref(), driving.opponents.as_mut())
        {
            let positions = opponents.positions(&driving.runtime);
            let time = trial.race_time(driving.runtime.ticks).unwrap_or(0.);
            // The player finishes through the trial, an opponent with lap
            // timing on its own line crossing (0x912170).
            let external: Vec<usize> = std::iter::once(0)
                .chain((1..opponents.race_cars()).filter(|&k| opponents.multi.cars[k].lap.is_some()))
                .collect();
            opponents
                .standings
                .update(&opponents.ai.line, &positions, time, &external);
            for k in 0..opponents.race_cars() {
                // Car 0 of `multi` is the placeholder: the player's events.
                let events = if k == 0 { &driving.runtime.lap_events } else { &opponents.multi.cars[k].lap_events };
                for event in events {
                    use grid_world::lap_timing::Event;
                    if let Event::Finished(completed) = event
                        && k > 0
                        && !online
                    {
                        opponents.standings.line_crossing(k, completed.number, time);
                    }
                    if matches!(event, Event::Sector { .. } | Event::Finished(_)) {
                        opponents.split_times.record(k, time);
                    }
                }
            }
            if let grid_tools::time_trial::Phase::Finished(result) = trial.state.phase() {
                opponents.standings.finish(0, result.seconds);
            }
            // Terminal damage: the player's race is over. The field goes on
            // until the wreck screen opens, which ends the race (the
            // original's wrecked screen retires and finalises [V];
            // `post_race::update`). Without that screen it ends here. An opponent's
            // AI stops on the spot first (retire drive 0x79C6E0) and leaves
            // through its removal request below.
            use grid_tools::race::{Out, Status};
            if driving.runtime.wrecked()
                && opponents.standings.status(0) == Status::Racing
            {
                opponents.standings.retire(0, Out::Wrecked);
                if post.as_ref().is_some_and(|post| post.awaits_wreck()) {
                    opponents.standings.hold_end();
                } else if !online {
                    let speeds = opponents.speeds(&driving.runtime);
                    opponents.standings.finalize(&speeds, time, &[0]);
                }
            }
            // The autopilot's retire drive stopped the player's car (stuck or
            // failure, removal request req+0x38): its race ends as on
            // terminal damage (AUTHORED; the original has no AI-driven
            // player car).
            if opponents.autopilot.as_ref().is_some_and(|p| p.removal_requested())
                && opponents.standings.status(0) == Status::Racing
            {
                opponents.standings.retire(0, Out::Wrecked);
                if !online {
                    let speeds = opponents.speeds(&driving.runtime);
                    opponents.standings.finalize(&speeds, time, &[0]);
                }
                log_line!(
                    "drive_ai_event version=1 segment={} tick={} car=0 retired=removal",
                    driving.segment,
                    driving.runtime.ticks
                );
            }
            for i in 1..opponents.standings.len() {
                // Stopped by the AI's retire drive: terminal damage, stuck,
                // failure or damage. The native choreographer consumes
                // the same request and marks the vehicle out (0x4047E0).
                if !online
                    && opponents.drivers[i - 1].removal_requested()
                    && opponents.standings.status(i) == Status::Racing
                {
                    // A disqualified car (a final boundary, 0x5EBC90) stops
                    // through the same retire drive: the car-state byte
                    // +0xE3 is "status != 7" (0x401080) [V].
                    let disqualified = opponents.multi.cars[i].disqualified();
                    let out = if disqualified { Out::Disqualified } else { Out::Wrecked };
                    opponents.standings.retire(i, out);
                    log_line!(
                        "drive_ai_event version=1 segment={} tick={} car={i} retired=removal disqualified={}",
                        driving.segment,
                        driving.runtime.ticks,
                        u8::from(disqualified)
                    );
                    let what = if disqualified { "disqualified" } else { "retired" };
                    driving
                        .notices
                        .push(format!("{} {what}", opponents.names[i]));
                }
            }
            if let Some(flags) = opponents.flags.as_mut() {
                let cars: Vec<_> = std::iter::once(&driving.runtime)
                    .chain(opponents.multi.cars.iter().skip(1))
                    .take(opponents.standings.len())
                    .map(|c| (c.pose(), c.velocity()))
                    .collect();
                let raised = flags.step(
                    grid_tools::source_vehicle::DELTA,
                    trial.race_time(driving.runtime.ticks).is_some(),
                    &opponents.ai.line,
                    &opponents.standings,
                    &cars,
                );
                for flag in raised {
                    log_line!(
                        "drive_race_flag version=1 segment={} tick={} flag={} car={} position={:.1}",
                        driving.segment,
                        driving.runtime.ticks,
                        flag.flag,
                        flag.car.map_or_else(|| "none".into(), |c| c.to_string()),
                        flag.position
                    );
                }
                let p = &cars[0].0;
                opponents.yellow_flag =
                    flags.yellow(f64::from(opponents.ai.line.arc([p[12], p[13], p[14]])));
            }
            if opponents.standings.over() {
                for line in opponents.standings.classification(&opponents.names) {
                    log_line!("drive_race_result {line}");
                }
            }
        }
        for event in &driving.runtime.lap_events {
            use grid_tools::lap_progress::Event;
            let lap = driving.runtime.lap.as_ref().unwrap().lap_number();
            let segment = driving.segment;
            let tick = driving.runtime.ticks;
            match event {
                Event::Started { when } => {
                    log_line!(
                        "drive_lap_event version=1 segment={segment} tick={tick} type=start lap={lap} when={when:.9}"
                    )
                }
                Event::Checkpoint { gate, when } => log_line!(
                    "drive_lap_event version=1 segment={segment} tick={tick} type=checkpoint lap={lap} gate={gate} when={when:.9}"
                ),
                Event::Sector { sector, seconds } => log_line!(
                    "drive_lap_event version=1 segment={segment} tick={tick} type=sector lap={lap} sector={} seconds={seconds:.9}",
                    sector + 1
                ),
                Event::Finished(result) => log_line!(
                    "drive_lap_event version=1 segment={segment} tick={tick} type=finish lap={} seconds={:.9} valid={} missed_gate={} sectors={}",
                    result.number,
                    result.seconds,
                    result.valid,
                    result
                        .missed_gate
                        .map_or_else(|| "none".into(), |g| g.to_string()),
                    result
                        .sectors
                        .iter()
                        .map(|s| s.map_or_else(|| "none".into(), |s| format!("{s:.9}")))
                        .collect::<Vec<_>>()
                        .join(",")
                ),
                Event::JumpInvalidated => {
                    log_line!(
                        "drive_lap_event version=1 segment={segment} tick={tick} type=position-jump lap={lap}"
                    )
                }
            }
        }
        // Bounded reports: every 16th tick, the player's control changes (not
        // the after-finish AI's continuous ones) and contacts while still
        // racing, and the end of a script.
        let player_out = driving
            .opponents
            .as_ref()
            .is_some_and(|o| o.multi.retirement(0).is_some());
        if (!cooldown && driving.last_controls != Some(controls))
            || driving.runtime.ticks.is_multiple_of(16)
            || (!player_out && driving.runtime.last_body_contacts > 0)
            || driving.scripted_ticks == Some(driving.runtime.ticks)
        {
            driving.report("tick", controls);
        }
        driving.last_controls = Some(controls);
    }
    if driving.failure.is_none() && driving.scripted_ticks == Some(driving.runtime.ticks) {
        log_line!(
            "drive_script_complete ticks={} pose={:?} velocity={:?}",
            driving.runtime.ticks,
            driving.runtime.pose(),
            driving.runtime.velocity()
        );
    }
}

/// One tick of the civilian traffic before the shared world's: its cars'
/// controls, none without traffic. `racers` are the race cars, the player's
/// first.
fn drive_traffic(
    player: &mut grid_tools::source_vehicle::Runtime,
    opponents: &mut Opponents,
    racers: &[grid_tools::ai_driver::Other],
    held: bool,
    segment: u64,
) -> Vec<grid_tools::source_vehicle::Controls> {
    use grid_tools::source_vehicle::Controls;
    let racing = opponents.standings.status(0) == grid_tools::race::Status::Racing;
    let Opponents { traffic: Some(fleet), multi, .. } = opponents else {
        return Vec::new();
    };
    let cars = multi.traffic();
    if held {
        return vec![Controls { handbrake: true, ..Default::default() }; cars.len()];
    }
    let (tick, pose) = (player.ticks + 1, player.pose());
    let before: Vec<bool> = cars.clone().map(|i| multi.hidden(i)).collect();
    let in_view: Vec<bool> = cars
        .clone()
        .map(|i| grid_tools::touge_traffic::in_view(&pose, &multi.cars[i].pose()))
        .collect();
    std::mem::swap(player, &mut multi.cars[0]);
    let controls = fleet.tick(multi, racers, racing, |k| in_view[k]);
    std::mem::swap(player, &mut multi.cars[0]);
    for (i, was) in cars.clone().zip(before) {
        if multi.hidden(i) != was {
            let p = multi.cars[i].pose();
            log_line!(
                "drive_traffic version=1 segment={segment} tick={tick} car={i} event={} at={:?}",
                if was { "enter" } else { "leave" },
                &p[12..15]
            );
        }
    }
    controls.unwrap_or_else(|error| {
        log_line!("drive_traffic version=1 segment={segment} tick={tick} event=refused error={:?}", error.0);
        vec![Controls::default(); cars.len()]
    })
}

type DriveActionScreens<'w> = (
    Option<Res<'w, front_end::FrontEnd>>,
    Option<Res<'w, pause_menu::PauseMenu>>,
    Option<Res<'w, post_race::PostRace>>,
    Option<ResMut<'w, touge_event::TougeEvent>>,
);

pub(crate) fn drive_actions(
    mut driving: ResMut<Driving>,
    input: Res<ButtonInput<KeyCode>>,
    actions: Option<Res<input::Actions>>,
    mut exit: MessageWriter<AppExit>,
    mut trial: Option<ResMut<time_trial::Trial>>,
    replay: Option<Res<replay::Replay>>,
    (front, pause, post, mut touge): DriveActionScreens,
) {
    // A replay owns the keys while it plays, the front end before the race.
    if replay.is_some_and(|r| r.owns_input())
        || front.is_some_and(|f| f.open)
        || pause.as_ref().is_some_and(|menu| menu.retiring)
    {
        return;
    }
    // Pro Mode has no restart: the original takes it off its menus (0x54C870,
    // 0x54F3C0) and has no key for it.
    let may_restart = !pause.is_some_and(|menu| menu.pro_mode);
    if may_restart && input.just_pressed(KeyCode::KeyR) && !post.as_ref().is_some_and(|p| p.shows_touge_legs() && p.active()) {
        touge_event::restart_event(&mut driving, trial.as_deref_mut(), post.as_deref(), touge.as_deref_mut());
    }
    // F after the player's finish: "Finish Race" ends the race now; cars
    // still racing are estimated or, below 5 mph, retired [V 0x90FCD0].
    if input.just_pressed(KeyCode::KeyF)
        && let Some(trial) = trial.as_ref()
        && trial.finished()
    {
        crate::post_race::finalize_standings(&mut driving, Some(trial), None);
    }
    // Without the pause menu (no input layer) Escape still exits.
    if actions.is_none() && input.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
}

/// One `drive_reset` log line per reset job event.
pub(crate) fn log_reset(segment: u64, tick: u64, event: &grid_tools::source_vehicle::player_reset::Event) {
    use grid_tools::source_vehicle::player_reset::Event;
    match event {
        Event::Started { auto, target } => log_line!(
            "drive_reset version=2 segment={segment} tick={tick} event=start trigger={} target={target}",
            if *auto { "auto" } else { "menu" }
        ),
        Event::Placed(r) => log_line!(
            "drive_reset version=2 segment={segment} tick={tick} event=place point={:?} heading={:?} distance={} retries={}",
            r.point,
            r.heading,
            r.distance,
            r.retries
        ),
        Event::Ended => log_line!("drive_reset version=2 segment={segment} tick={tick} event=end"),
        Event::Disqualified => {
            log_line!("drive_reset version=2 segment={segment} tick={tick} event=disqualified")
        }
    }
}

/// Reset the selected run to its grid:
/// every car, the shared world with its props, damage, the AI field and
/// race manager, timing and the countdown.
pub(crate) fn restart(driving: &mut Driving, trial: Option<&mut time_trial::Trial>) {
    if driving.opponents.as_ref().is_some_and(|o| o.online.is_some()) {
        log_line!("online version=1 event=refused what=restart");
        // The menu closes, as after a restart.
        driving.paused = false;
        driving.notices.push("An online race cannot be restarted".into());
        return;
    }
    driving.report("reset", driving.last_controls.unwrap_or_default());
    driving.runtime.reset();
    driving.auto_reset.reset();
    // The field is placed again on its slots, continuing the formation
    // stream (docs/START_FORMATION.md section 8): wide slots give new
    // lateral offsets, narrow ones the same poses.
    let regrid = if let Some(opponents) = &mut driving.opponents {
        opponents.multi.reset();
        std::mem::swap(&mut driving.runtime, &mut opponents.multi.cars[0]);
        let regrid = opponents.multi.regrid();
        std::mem::swap(&mut driving.runtime, &mut opponents.multi.cars[0]);
        regrid
    } else {
        driving.runtime.regrid()
    };
    if let Some(opponents) = &mut driving.opponents {
        // A race base is drawn anew, as for a new race (crate::ai_seed).
        opponents.ai_seed = opponents.ai_seed.restarted(crate::ai_seed::fresh);
        opponents.ai_seed.log("restart");
        for (i, driver) in opponents.drivers.iter_mut().enumerate() {
            *driver = grid_tools::ai_driver::AiDriver::new(
                driver.parameters.clone(),
                opponents.ai_seed.driver(i),
            );
        }
        let positions = opponents.positions(&driving.runtime);
        opponents.standings.reset(&opponents.ai.line, &positions);
        if let Some(flags) = &mut opponents.flags {
            flags.reset();
        }
        opponents.yellow_flag = false;
        opponents.split_times.clear();
        opponents.pacing.reseed(opponents.ai_seed.base);
        opponents.pacing.reset(&opponents.ai.line, &positions);
        opponents.after_finish = None;
        if let Some(pilot) = &mut opponents.autopilot {
            pilot.reset();
        }
        opponents.throttles.iter_mut().for_each(|t| *t = 0.);
        if let Some(fleet) = &mut opponents.traffic {
            std::mem::swap(&mut driving.runtime, &mut opponents.multi.cars[0]);
            let started = fleet.start(&mut opponents.multi, positions[0], opponents.ai_seed.traffic());
            std::mem::swap(&mut driving.runtime, &mut opponents.multi.cars[0]);
            if let Err(error) = started {
                log_line!("drive_traffic version=1 segment={} event=refused error={:?}", driving.segment + 1, error.0);
            }
        }
    }
    driving.segment += 1;
    driving.last_controls = None;
    driving.failure = regrid.err().map(|e| format!("restart grid placement failed: {e:?}"));
    driving.notices.clear();
    driving.paused = false;
    if let Some(trial) = trial {
        trial.reset();
    }
}

#[derive(Resource)]
pub(crate) struct DerbyEndpointReceipt;

/// `GRID_AUTOPILOT_HOLD=FROM,TO,STEERING,THROTTLE,BRAKE[/...]`: for these ticks
/// the autopilot's own controls give way to the written ones (`-` keeps the
/// driver's), so that a test can make two cars touch.
fn forced_controls(
    mut controls: grid_tools::source_vehicle::Controls,
    tick: u64,
) -> grid_tools::source_vehicle::Controls {
    static HOLD: std::sync::OnceLock<Vec<Hold>> = std::sync::OnceLock::new();
    let holds = HOLD.get_or_init(|| {
        let text = crate::dev::var("GRID_AUTOPILOT_HOLD").unwrap_or_default();
        parse_holds(&text).unwrap_or_else(|| {
            println!("drive_autopilot hold={text:?} error=not FROM,TO,STEERING,THROTTLE,BRAKE");
            Vec::new()
        })
    });
    for (from, to, values) in holds {
        if (*from..=*to).contains(&tick) {
            let [steering, throttle, brake] = values;
            controls.steering = steering.unwrap_or(controls.steering);
            controls.throttle = throttle.unwrap_or(controls.throttle);
            controls.brake = brake.unwrap_or(controls.brake);
        }
    }
    controls
}

/// First and last tick; steering, throttle and brake, or the driver's own.
type Hold = (u64, u64, [Option<f32>; 3]);

fn parse_holds(text: &str) -> Option<Vec<Hold>> {
    let one = |part: &str| {
        let mut v = part.split(',').map(str::trim);
        let (from, to) = (v.next()?.parse().ok()?, v.next()?.parse().ok()?);
        let mut values = [None; 3];
        for value in &mut values {
            let text = v.next()?;
            if text != "-" {
                *value = Some(text.parse().ok().filter(|v: &f32| (-1. ..=1.).contains(v))?);
            }
        }
        v.next().is_none().then_some((from, to, values))
    };
    text.split('/').filter(|part| !part.trim().is_empty()).map(one).collect()
}

/// The diagnostics autopilot of a solo scripted run (a time trial, a drift
/// event, a Drift GP: no opponent field to carry it): the ported AI drives the
/// player's car on the route's racing line, so a window check reaches the
/// finish and the results (`GRID_AUTOPILOT=1` with `--drive-ticks`).
#[derive(Resource)]
pub(crate) struct SoloPilot {
    ai: grid_tools::ai_driver::AiData,
    pilot: grid_tools::ai_driver::AiDriver,
}

impl SoloPilot {
    fn load(root: &Path, route: &Route, car: &grid_tools::car::Car) -> Result<Self, Box<dyn std::error::Error>> {
        use grid_tools::ai_driver::{AiData, AiDriver, Parameters};
        let ai = AiData::load_route(root, route, car, None)?;
        let difficulty = grid_tools::ai_pacing::Settings::default().difficulty;
        let pilot = AiDriver::new(Parameters::new(&ai, difficulty, |_| 1.)?, 0x5eed);
        Ok(Self { ai, pilot })
    }

    #[cfg(not(target_os = "android"))]
    pub(crate) fn reset(&mut self) {
        self.pilot.reset();
    }
}

/// Selected public state only: not a complete simulation/AI/particle RNG digest.
pub(crate) fn report_derby_car_endpoint(
    segment: u64,
    car: usize,
    runtime: &grid_tools::source_vehicle::Runtime,
    retirement: Option<&grid_tools::source_vehicle::multi::Retirement>,
) {
    let vehicle = &runtime.state.car.owner.vehicle;
    // Same established damage/status words as Driving::report, retained as raw bits.
    let damage_words = [0, 4, 8, 0x10, 0x14, 0x28, 0x2c, 0x30, 0x34]
        .map(|offset| vehicle[(0xcdf0 + offset) / 4]);
    let deformation = runtime.deformation_registration.as_ref()
        .map(|d| (d.bulk_calls, d.records, d.random_seed, d.owner_toggle));
    let retirement = retirement.map(|r| (r.tick, &r.error.0));
    log_line!(
        "derby_endpoint version=1 segment={segment} car={car} tick={} pose_bits={:?} velocity_bits={:?} angular_bits={:?} damage_words={damage_words:?} handling_status_word={} terminal_wheel={:?} disqualified={} damage_rng={:?} deformation={deformation:?} retirement={retirement:?} complete_rng_proof=false",
        runtime.ticks,
        runtime.pose().map(f32::to_bits),
        runtime.velocity().map(f32::to_bits),
        runtime.angular_velocity().map(f32::to_bits),
        vehicle[0xd234 / 4],
        runtime.terminal_wheel(),
        runtime.disqualified(),
        runtime.state.car.owner.damage_random_state,
    );
}

pub(crate) fn drive_exit_log(
    driving: Res<Driving>,
    mut exits: MessageReader<AppExit>,
    derby: Option<Res<DerbyEndpointReceipt>>,
) {
    if exits.read().next().is_some() {
        driving.report("exit", driving.last_controls.unwrap_or_default());
        log_line!(
            "shown_corrections version=1 smoothing={} smoothed={} largest_m={:.3}",
            driving.shown.smooth,
            driving.shown.smoothed,
            driving.shown.largest
        );
        if derby.is_some() {
            // Car0 is held outside MultiRuntime between ticks; its slot is a placeholder.
            let opponents = driving.opponents.as_ref();
            let count = 1 + opponents.map_or(0, |o| o.multi.cars.len().saturating_sub(1));
            log_line!("derby_endpoint_header version=1 segment={} tick={} cars={count} expected_cars=12 scope=selected-public-state complete_world_proof=false ai_rng=unavailable particle_rng=unavailable", driving.segment, driving.runtime.ticks);
            report_derby_car_endpoint(driving.segment, 0, &driving.runtime,
                opponents.and_then(|o| o.multi.retirement(0)));
            if let Some(opponents) = opponents {
                for (car, runtime) in opponents.multi.cars.iter().enumerate().skip(1) {
                    report_derby_car_endpoint(driving.segment, car, runtime,
                        opponents.multi.retirement(car));
                }
            }
        }
    }
}


/// The driving systems of a race or test drive: the fixed tick and its
/// presentation, the car parts and batches, the cameras and the track's
/// lights and environment. `interactive`: a window on the real clock.
#[allow(clippy::too_many_arguments)]
pub(crate) fn install_driving(
    app: &mut App,
    driving: Driving,
    interactive: bool,
    root: &Path,
    route: &Route,
    field: &Field,
    profile: &settings::Settings,
    mode: grid_tools::time_of_day::Mode,
) {
    if driving.opponents.is_none() && driving.scripted_ticks.is_some() && settings::diagnostics().autopilot {
        match SoloPilot::load(root, route, driving.runtime.car()) {
            Ok(pilot) => {
                println!("drive_autopilot enabled=true scope=scripted-validation field=solo");
                app.insert_resource(pilot);
            }
            Err(error) => println!("drive_autopilot enabled=false field=solo error={error}"),
        }
    }
    if interactive {
        catch_up::cap_catch_up(app);
        // Captures step whole ticks and draw the last one as before.
        app.add_systems(RunFixedMainLoop, shown_alpha.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop));
        // A/B on the same binary. Only Metal on macOS has been measured.
        if crate::dev::var("GRID_PRESENT_SMOOTHING").map_or(cfg!(target_os = "macos"), |v| v != "0") {
            app.add_systems(
                RunFixedMainLoop,
                frame_pacing::smooth_presentation
                    .after(shown_alpha)
                    .in_set(RunFixedMainLoopSystems::AfterFixedMainLoop),
            );
        }
        frame_pacing::install(app);
    }
    crate::latency_trace::install(app);
    app.insert_resource(driving)
        .insert_resource(Time::<Fixed>::from_seconds(f64::from(
            grid_tools::source_vehicle::DELTA,
        )))
        .add_systems(FixedUpdate, drive_tick)
        .add_systems(Last, drive_exit_log)
        .init_resource::<DeformationPresentation>()
        .init_resource::<free_look::FreeLook>()
        .add_systems(
            PostUpdate,
            driving_overlay_visibility.after(replay::present).before(TransformSystems::Propagate),
        )
        .add_systems(
            Update,
            (
                drive_actions,
                free_look::update,
                drive_present.in_set(engine_sound::PlaceView),
                dynamic_props::present,
                dynamic_props::float_check,
            )
                .chain(),
        )
        .add_systems(Update, update_start_lights);
    damage_parts::install(app, root, &field.models, &field.car_model);
    // Hidden pieces of unbroken props skip the per-entity passes (F574).
    lean_pieces::install(app);
    // Static track parts and intact props drawn as merged meshes (F576).
    static_batch::install(app);
    // Car parts drawn as one mesh per car and material (F584), opponents
    // at the original's levels of detail (docs/CAR_LOD.md).
    car_lod::load(root, profile.graphics_options.knobs().car_lod_quality);
    car_batch::install(app);
    // The motion blur of a wheel follows its rotation at any frame rate.
    car_motion::install(app);
    camera::install(app, root, field.models[0].stem(), profile.fov());
    if profile.career_rules.is_some_and(|rules| rules.head_camera()) {
        let locked = app.world_mut().resource_mut::<camera::Cameras>().lock_head_cam();
        println!("drive_camera event=head_camera_only locked={locked}");
    }
    player_view_visibility::install(app);
    cockpit::install(app);
    track_environment::install(app, root, route);
    vehicle_lights::install(app, mode, field.car_model.len());
}

/// `[diagnostics] lose_wheel = tick[:wheel]` (AUTHORED): the wheel the
/// player, car 0 of the field while swapped in, loses after the field tick
/// `tick` (default 3, front right), with its debris body, as a heavy hit
/// would through 9EC9B0.
fn forced_wheel_loss(ticks: u64) -> Option<usize> {
    let text = settings::diagnostics().lose_wheel.as_deref()?;
    let mut fields = text.split(':').map(str::parse::<usize>);
    let tick = fields.next()?.ok()?;
    let wheel = fields.next().map_or(Some(3), Result::ok).filter(|w| *w < 4)?;
    (tick as u64 == ticks).then_some(wheel)
}

/// The parts of `[diagnostics] part_state` whose tick is `ticks`.
fn forced_parts(
    text: Option<&str>,
    ticks: u64,
) -> impl Iterator<Item = (&str, grid_tools::loose_parts::State)> {
    use grid_tools::loose_parts::State;
    text.into_iter().flat_map(|t| t.split(',')).filter_map(move |entry| {
        let (tick, change) = entry.trim().split_once(':')?;
        let (part, state) = change.split_once('=')?;
        let state = match state {
            "loose" => State::Loose,
            "detached" => State::Detached,
            _ => return None,
        };
        (tick.parse() == Ok(ticks)).then_some((part, state))
    })
}

/// Mechanical damage named in `[diagnostics] part_state`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ForcedDamage {
    /// `tyre_bl`, `tyre_br`, `tyre_fl` or `tyre_fr` = `flat`.
    Flat(usize),
    /// `engine=LEVEL`: the radiator and the engine at least at the level, 0..1.
    Engine(f32),
}

/// The mechanical damage of `[diagnostics] part_state` whose tick is `ticks`.
fn forced_damage(text: Option<&str>, ticks: u64) -> impl Iterator<Item = ForcedDamage> {
    text.into_iter().flat_map(|t| t.split(',')).filter_map(move |entry| {
        let (tick, change) = entry.trim().split_once(':')?;
        let damage = match change.split_once('=')? {
            ("engine", level) => ForcedDamage::Engine(level.parse().ok().filter(|l| (0f32..=1.).contains(l))?),
            (tyre, "flat") => ForcedDamage::Flat(["tyre_bl", "tyre_br", "tyre_fl", "tyre_fr"].iter().position(|t| *t == tyre)?),
            _ => return None,
        };
        (tick.parse() == Ok(ticks)).then_some(damage)
    })
}

#[cfg(test)]
mod frozen_tests {
    #[test]
    fn forced_damage_happens_at_its_tick() {
        use super::ForcedDamage::{Engine, Flat};
        let at = |tick| super::forced_damage(Some("60:tyre_fl=flat,60:bonnet=loose, 60:engine=0.6,90:engine=2,90:tyre_x=flat"), tick);
        assert_eq!(at(60).collect::<Vec<_>>(), [Flat(2), Engine(0.6)]);
        assert_eq!((at(61).count(), at(90).count()), (0, 0));
    }

    #[test]
    fn forced_parts_change_at_their_tick() {
        use grid_tools::loose_parts::State;
        let at = |tick| super::forced_parts(Some("60:bonnet=loose, 60:boot=detached,90:bonnet=detached,x"), tick).collect::<Vec<_>>();
        assert_eq!(at(60), [("bonnet", State::Loose), ("boot", State::Detached)]);
        assert_eq!(at(90), [("bonnet", State::Detached)]);
        assert!(at(61).is_empty());
    }

    /// Backlog row 95: a field race freezes once the standings are over,
    /// finished or not (a wreck, Retire from Race, F); a single-car event at
    /// the player's finish.
    #[test]
    fn a_field_race_freezes_when_the_standings_are_over() {
        assert!(super::frozen(false, Some(true)), "wrecked or retired player");
        assert!(super::frozen(true, Some(true)));
        assert!(!super::frozen(true, Some(false)), "the opponents race on after the finish");
        assert!(!super::frozen(false, Some(false)));
        assert!(super::frozen(true, None));
        assert!(!super::frozen(false, None));
    }
}

#[cfg(test)]
mod hold_tests {
    use super::parse_holds;

    #[test]
    fn held_controls_are_read_as_written_or_not_at_all() {
        assert_eq!(parse_holds(""), Some(vec![]));
        let two = parse_holds("600,660,-0.2,-,-/700,760,-,0,1").unwrap();
        assert_eq!(two, [(600, 660, [Some(-0.2), None, None]), (700, 760, [None, Some(0.), Some(1.)])]);
        for wrong in ["600", "600,660,0,0", "600,660,0,0,0,0", "600,660,2,-,-", "a,660,-,-,-"] {
            assert_eq!(parse_holds(wrong), None, "{wrong}");
        }
    }
}
