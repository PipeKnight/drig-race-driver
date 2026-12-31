//! The start of a driven race: the player's controls, the vehicle runtime, the AI field and a Pro Touge's second run, moved out of `scene_app` in main.rs (FIDELITY_BACKLOG row 143).

use super::*;

/// The driving state of a race or test drive: the player's controls (into
/// `drive_input`, with the phone's touch and tilt in `drive_touch`), the
/// player's runtime on `route` from `player_slot`, the AI field with its
/// standings, flags and pacing, and a Pro Touge's second run (into
/// `touge_run`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn start_driving(
    root: &Path,
    route: &Route,
    player_car: &CarModel,
    opponent_cars: &Option<Vec<CarModel>>,
    opponent_names: &Option<Vec<String>>,
    input_settings: &input::Settings,
    mut driver_aids: grid_tools::source_vehicle::assists::Assists,
    ai_settings: &grid_tools::ai_pacing::Settings,
    ai_characteristics: &Option<PathBuf>,
    opponent_drivers: &[Option<i32>],
    teammate: Option<usize>,
    ai_race: grid_tools::ai_difficulty::Race,
    ai_specials: &grid_tools::ai_teams::Specials,
    ai_format: Option<&str>,
    body_events: &Option<settings::Private>,
    contacts: &Option<Vec<u8>>,
    deformation: &Option<Vec<u8>>,
    opponents: Option<usize>,
    trial_laps: Option<u32>,
    race_limit: Option<f64>,
    heat: grid_tools::heat::Options,
    demolition: bool,
    rules: &str,
    touge: Option<touge_event::Format>,
    smoke_boundary: smoke_boundary::Mode,
    player_slot: usize,
    drive_ticks: Option<u64>,
    scripted: grid_tools::source_vehicle::Controls,
    handbrake_from: Option<u64>,
    drive_input: &mut Option<input::Actions>,
    drive_touch: &mut Option<touch_controls::Setup>,
    touge_run: &mut Option<touge_event::NextRun>,
) -> Result<Driving, Box<dyn std::error::Error>> {
    input_settings.apply_class(&mut driver_aids);
    #[cfg(target_os = "android")]
    let touch_screen = android::touch_screen();
    #[cfg(not(target_os = "android"))]
    let touch_screen = false;
    let touch = input_settings.touch_active(touch_screen);
    let (actions, pad) = input::load(root, input_settings, touch)?;
    // device=auto with a DirectInput wheel bound: the wheel class.
    input_settings.apply_wheel(&mut driver_aids, actions.wheel());
    if touch {
        let steering = input_settings.steering_by_touch();
        println!(
            "drive_input {input_settings} pad_preset={pad} touch=on touch_screen={touch_screen} steering={steering:?}"
        );
        *drive_touch = Some(input_settings.touch_setup());
    } else {
        println!("drive_input {input_settings} pad_preset={pad}");
    }
    *drive_input = Some(actions);
    // One race of the event: the player's runtime and the AI field on
    // `route` from `player_slot` (built again for a Pro Touge's second
    // run, docs/TOUGE.md).
    #[allow(clippy::type_complexity)]
    let build_race = |route: &Route,
                      player_slot: usize|
     -> Result<
        (
            grid_tools::source_vehicle::Runtime,
            Option<grid_tools::body_geometry::BodyGeometry>,
            Option<Opponents>,
        ),
        Box<dyn std::error::Error>,
    > {
    let mut runtime = grid_tools::source_vehicle::Runtime::load(
        root,
        route,
        player_car,
        &format!("slot_{player_slot:02}"),
        200679,
    )?;
    println!("drive_car car={player_car} label={:?}", player_car.label());
    let player_aids = driver_aids;
    // The autopilot is an AI driver: it drives with the AI's aids, not the player's.
    let driver_aids = if drive_ticks.is_some() && crate::settings::diagnostics().autopilot {
        grid_tools::source_vehicle::assists::Assists::ai(driver_aids.damage)
    } else {
        driver_aids
    };
    runtime.set_assists(driver_aids)?;
    println!("drive_assists {driver_aids}");
    if heat.any() {
        let class = grid_tools::heat::Class::of_car(root, player_car)?;
        runtime.set_heat(heat, class);
        println!("drive_heat tyres={} brakes={} class={class:?}", heat.tyres, heat.brakes);
    }
    runtime.enable_lap_timing(root)?;
    if route.ignores_progress() {
        println!("drive_lap_timing enabled=false reason=progress-ignored");
    } else {
        println!(
            "drive_lap_timing enabled=true gates={} required_gates={} finish=0 clock=successful-simulation-ticks policy=independent-ordered-route-splits",
            runtime.lap_gate_count(),
            runtime.lap_required_gate_count()
        );
    }
    if let Some(source) = &body_events {
        let bytes = source.bytes(root, "BP01")?;
        if bytes.len() != 28 {
            return Err("invalid private body event parameter extent".into());
        }
        runtime.body_events = Some(grid_tools::body_impact_parameters::read(&bytes)?);
        println!(
            "drive_body_events enabled=true scope=static-and-car-peers notifications=empty persistent-chains=absent"
        );
    }
    let geometry = contacts.as_ref().map(|table| -> Result<_, Box<dyn std::error::Error>> {
        if table.len() != 712 {
            return Err("invalid private body sampling extent".into());
        }
        let mut geometry = runtime.prepare_body_geometry(root, table)?;
        if let Some(bytes)=&deformation {
            if bytes.len()!=252{return Err("invalid private deformation parameter extent".into());}
            let (limit,bulk)=grid_tools::deformation_parameters::read(bytes)?;
            runtime.enable_deformation(root,&mut geometry)?;
            runtime.register_deformation_callbacks(limit,bulk,1)?;
            println!("drive_deformation enabled=true scope=static-and-car-peers source=player-lod1 wheel-view=source-wheel-anchors crt_seed=00000001 body_graphics=independent-grid-projection");
        }
        println!("drive_body_geometry enabled=true pool=20 boundary=cqtc order=boundary-first-then-archive materials=shared damage=owned-rng notifications=guarded");
        runtime.enable_dynamic_props(root)?;
        println!("drive_dynamic_props enabled=true scope=constraint-free-breakables thresholds=physparams pieces=shared-world-bodies");
        Ok(geometry)
    }).transpose()?;
    let opponents = opponents
        .map(|n| -> Result<Opponents, Box<dyn std::error::Error>> {
            let table = contacts.as_deref().ok_or("missing CD01")?;
            // A Midnight Touge has civilian cars, last in the shared world.
            // They have no grid slot: they load on the first one and leave
            // the road at once.
            let traffic = if touge == Some(touge_event::Format::Midnight) {
                grid_tools::touge_traffic::CARS
            } else {
                0
            };
            let slots: Vec<String> = std::iter::once(player_slot)
                .chain((0..=n).filter(|&i| i != player_slot))
                .chain(std::iter::repeat_n(0, traffic))
                .map(|i| format!("slot_{i:02}"))
                .collect();
            let refs: Vec<&str> = slots.iter().map(String::as_str).collect();
            let parameters = deformation
                .as_ref()
                .map(|bytes| grid_tools::deformation_parameters::read(bytes))
                .transpose()?;
            // Car 0 is the player's model; opponent k cycles the list.
            let field: Vec<CarModel> = std::iter::once(player_car.clone())
                .chain((0..n).map(|i| {
                    opponent_cars.as_ref().map_or_else(
                        || player_car.clone(),
                        |list| list[i % list.len()].clone(),
                    )
                }))
                .chain(
                    (0..traffic)
                        .map(|_| CarModel::new(grid_tools::touge_traffic::MODEL))
                        .collect::<Result<Vec<_>, _>>()?,
                )
                .collect();
            let entries: Vec<(&str, &CarModel)> =
                refs.iter().copied().zip(field.iter()).collect();
            let mut multi = grid_tools::source_vehicle::multi::MultiRuntime::load_with_traffic(
                root,
                route,
                &entries,
                traffic,
                table,
                runtime.body_events,
                parameters,
            )?;
            multi.enable_dynamic_props(root)?;
            if heat.any() {
                for (car, model) in multi.cars.iter_mut().zip(&field) {
                    car.set_heat(heat, grid_tools::heat::Class::of_car(root, model)?);
                }
            }
            // Only a career head to head uses the `_h2h` catch-up configs.
            let head_to_head = ai_settings.catch_up.as_deref().is_some_and(|c| c.ends_with("_h2h"));
            multi.rival_mass = grid_world::rival_mass::Rule::of_event(demolition, touge.is_some() || head_to_head);
            use grid_tools::ai_driver::{AiData, AiDriver, Parameters};
            // Every model's own AI classes and statistics (database vehicle row).
            let mut by_model = BTreeMap::new();
            for model in &field[..=n] {
                if !by_model.contains_key(model) {
                    // A Drift Battle reads the drift_battle AI config (docs/DISCIPLINES.md).
                    let load = if ai_settings.nearest_class {
                        AiData::load_route_nearest
                    } else {
                        AiData::load_route
                    };
                    let data = load(
                        root,
                        route,
                        model,
                        ai_format,
                    )?;
                    by_model.insert(model.clone(), data);
                }
            }
            let ai = by_model[player_car].clone();
            let car_ai: Vec<AiData> = field[1..=n].iter().map(|m| by_model[m].clone()).collect();
            // The event's and each car's difficulty; the virtual results below
            // take only the star level of the plain ratio (docs/AI_DRIVER_PORT.md).
            let ratio = ai_settings.level_ratio();
            let cars: Vec<&str> = field[..=n].iter().map(|m| m.stem()).collect();
            let difficulties = grid_tools::ai_difficulty::Field::load(
                root,
                ai_race,
                ai_settings.difficulty,
                &cars,
                &player_aids,
                opponent_drivers,
                teammate,
            )?;
            let difficulty = difficulties.event;
            println!("{difficulties}");
            let parameters = Parameters::new(&ai, difficulty, |_| 1.)?;
            // Each opponent's own driver in the game's database, else row k of
            // the characteristics file (docs/AI_DRIVER_PORT.md).
            let skills = grid_tools::ai_skills::Field::load(
                root,
                opponent_drivers,
                ai_characteristics.as_deref(),
            )?
            .with_specials(ai_specials);
            // A fresh base every race; fixed in a scripted run or by the
            // override (crate::ai_seed, docs/START_FORMATION.md §4).
            let ai_seed = crate::ai_seed::RaceSeed::choose(
                crate::settings::diagnostics().ai_seed,
                drive_ticks.is_some(),
                crate::ai_seed::fresh,
            );
            ai_seed.log("race");
            let drivers = (0..n)
                .map(|i| -> Result<AiDriver, String> {
                    let p = Parameters::new(&car_ai[i], difficulties.car(i + 1), |name| skills.value(i + 1, name))?;
                    Ok(AiDriver::new(p, ai_seed.driver(i)))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let mistakes = (0..=n).map(|k| skills.value(k, "mistakes")).collect();
            if let Some(line) = skills.log_line(n) {
                println!("{line}");
            }
            println!(
                "drive_opponents enabled=true count={n} world=shared car_contacts=two-body driver=original-ai-port difficulty={difficulty} deformation={}",
                if deformation.is_some() { "per-car-static-peers" } else { "disabled" }
            );
            println!("drive_ai_pacing {ai_settings}");
            if let Some(line) = ai_specials.log_line() {
                println!("{line}");
            }
            let progress = grid_tools::lap_progress::load_route(root, route)?.progress;
            let centre = |gate: &grid_formats::progress::Gate| -> [f32; 3] {
                std::array::from_fn(|k| (gate.left[k] + gate.right[k]) * 0.5)
            };
            let start = centre(&progress.gates[0]);
            // A point-to-point run (Haruna) finishes at its last gate.
            let run_finish = (progress.kind
                == grid_formats::progress::TrackKind::PointToPoint)
                .then(|| centre(progress.gates.last().unwrap()));
            let mut positions = vec![{
                let p = runtime.pose();
                [p[12], p[13], p[14]]
            }];
            positions.extend(multi.cars[1..=n].iter().map(|c| {
                let p = c.pose();
                [p[12], p[13], p[14]]
            }));
            let standings = match run_finish {
                Some(finish) => {
                    let standings = grid_tools::race::Standings::new_run(&ai.line, start, finish, &positions);
                    if let Some(format) = touge
                        && let Some(estimator) = grid_tools::virtual_race::free_run_estimator(
                            root, route.path(), format.pool(), ratio,
                        )?
                        && let Some(line) = grid_tools::race::run_estimate_line(root, route, progress.total_distance)?
                    {
                        standings.with_run_estimator(estimator, line, &positions)
                    } else {
                        standings
                    }
                }
                None => {
                    let standings = grid_tools::race::Standings::new(
                        &ai.line,
                        trial_laps.unwrap_or(1),
                        start,
                        &positions,
                    )
                    .with_estimator(grid_tools::virtual_race::circuit_estimator(
                        root,
                        route.path(),
                        ratio,
                        demolition,
                    )?);
                    match race_limit {
                        Some(limit) => standings.with_time_limit(limit),
                        None => standings,
                    }
                }
            };
            // The race distances come from the route's progress line.
            let standings = match grid_tools::race::track_line(root, route, &progress)? {
                Some(track) => standings.with_track(&ai.line, &track, &positions),
                None => standings,
            };
            // Lap races run the marshals' rules (race_start, serious_incident,
            // end_race); point-to-point runs have no flags [I].
            let flags = match run_finish {
                Some(_) => None,
                None => Some(grid_tools::race_flags::RaceFlags::load(
                    root,
                    demolition,
                    &ai.line,
                    positions.len(),
                )?),
            };
            let pacing = grid_tools::ai_pacing::Field::new(
                grid_tools::ai_pacing::Data::load_for(root, ai_settings, rules)?,
                ai_settings.clone(),
                &ai.line,
                trial_laps.unwrap_or(1),
                start,
                &positions,
                0,
                mistakes,
                ai_seed.base,
            )
            .with_time_limit(race_limit.unwrap_or(0.))
            .with_teams(&ai.line, ai_specials.clone(), &positions)
            .with_progress(&ai.line, &progress, &positions)
            .with_classes(
                &ai.line,
                grid_tools::series::lemans_sort_orders(
                    root,
                    std::iter::once(runtime.car())
                        .chain(multi.cars[1..=n].iter().map(|c| c.car())),
                ),
                &positions,
            );
            let names = std::iter::once("You".to_string())
                .chain((1..=n).map(|i| {
                    opponent_names
                        .as_ref()
                        .and_then(|v| v.get(i - 1))
                        .filter(|s| !s.is_empty())
                        .cloned()
                        .unwrap_or_else(|| format!("AI {i}"))
                }))
                .collect();
            let autopilot = (drive_ticks.is_some()
                && crate::settings::diagnostics().autopilot)
            .then(|| AiDriver::new(parameters.clone(), 0x5eed));
            if autopilot.is_some() {
                println!("drive_autopilot enabled=true scope=scripted-validation");
            }
            let traffic = match run_finish.filter(|_| traffic > 0) {
                Some(finish) => {
                    let seed = ai_seed.traffic();
                    let mut fleet = grid_tools::touge_traffic::Fleet::load(
                        root, route, &ai.line, [start, finish], difficulty, seed,
                    )?;
                    fleet.start(&mut multi, positions[0], seed)?;
                    println!("drive_traffic version=1 event=setup cars={traffic} on_road={}", fleet.others(&multi).len());
                    Some(fleet)
                }
                None => None,
            };
            Ok(Opponents {
                throttles: vec![0.; multi.cars.len() - 1],
                multi,
                drivers,
                ai_seed,
                ai,
                standings,
                names,
                split_times: Default::default(),
                autopilot,
                after_finish: None,
                pacing,
                ai_messages: Vec::new(),
                car_ai,
                flags,
                yellow_flag: false,
                traffic,
                online: None,
            })
        })
        .transpose()?;
        Ok((runtime, geometry, opponents))
    };
    let (runtime, geometry, opponents) = build_race(route, player_slot)?;
    if smoke_boundary == smoke_boundary::Mode::GroupedLiveDerby {
        let valid_runtime = |r: &grid_tools::source_vehicle::Runtime| r.car().stem() == "stk"
            && r.route().path() == "tracks/usa/detroit/route_8" && r.route().subroute() == 0
            && r.body_events.is_some() && r.deformation_enabled && r.deformation_registration.is_some();
        if player_slot != 11 || geometry.is_none() || !valid_runtime(&runtime)
            || opponents.as_ref().is_none_or(|o| o.drivers.len() != 11
                || o.multi.cars.len() != 12 || !o.multi.cars.iter().all(valid_runtime))
        { return Err("Derby live actual 12-STK/11-driver/back-grid/damage runtime cohort differs".into()); }
        println!("smoke_boundary_derby cohort=12 all_stk=true ai_drivers=11 player_slot=11 damage=true ai_seed_base={:#x} renderer=Baseline4 full_world_state_proof=false", opponents.as_ref().map_or(crate::ai_seed::PINNED, |o| o.ai_seed.base));
    }
    // A Pro Touge's second run: the reverse subroute, each car in its own
    // slot again. [D] 0x5D7630 places a pro touge field with 0x5B60B0 (car i
    // in slot i) in both runs; the subroute-1 grid's own slot layout reverses
    // the start order (docs/TOUGE.md §7).
    if touge == Some(touge_event::Format::Pro) {
        let reverse = route.clone().with_subroute(1)?;
        let (runtime, geometry, opponents) = build_race(&reverse, player_slot)?;
        *touge_run = Some(touge_event::NextRun {
            runtime,
            geometry,
            opponents,
            reset_line: Some(grid_tools::ai_driver::Line::load_route(root, &reverse)?),
            reset_tracker: grid_tools::source_vehicle::player_reset::ResetLine::load(root, &reverse)?,
        });
        println!("drive_touge version=1 event=setup runs=2 run2=subroute_1 slots=kept");
    } else if touge == Some(touge_event::Format::Midnight) {
        println!("drive_touge version=1 event=setup runs=1 subroute={} player_slot={player_slot}", route.subroute());
    }
    // Set-up for headless replays of this log (grid-soak replay-log).
    println!(
        "drive_replay version=1 route={} opponents={} grid_position={}{}",
        route.path(),
        opponents.as_ref().map_or(0, |o| o.drivers.len()),
        player_slot + 1,
        // Only a non-default field is named, so default logs keep their form.
        match (&opponent_cars, player_car.is_default()) {
            (None, true) => String::new(),
            (list, _) => format!(
                " car={player_car} opponent_cars={}",
                list.as_ref().map_or(player_car.to_string(), |l| l
                    .iter()
                    .map(CarModel::stem)
                    .collect::<Vec<_>>()
                    .join(","))
            ),
        }
    );
    Ok(Driving {
        shown: ShownPoses::default(),
        runtime,
        geometry,
        paused: false,
        failure: None,
        notices: Vec::new(),
        scripted_ticks: drive_ticks,
        scripted,
        handbrake_from,
        last_controls: None,
        segment: 0,
        started: Instant::now(),
        opponents,
        // A derby disqualifies a flipped player instead (0x60D590).
        auto_reset: grid_tools::source_vehicle::player_reset::PlayerReset::new(demolition),
        // The Yokohama arenas have no AI line.
        reset_line: if route.ignores_progress() {
            grid_tools::ai_driver::Line::load_route(root, route).ok()
        } else {
            Some(grid_tools::ai_driver::Line::load_route(root, route)?)
        },
        // Every route has a progress line, the arenas a placeholder one.
        reset_tracker: grid_tools::source_vehicle::player_reset::ResetLine::load(root, route)?,
    })
}
