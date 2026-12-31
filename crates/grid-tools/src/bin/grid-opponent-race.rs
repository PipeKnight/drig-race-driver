//! Private headless race: N source cars in one shared world. Cars are driven by
//! the ported original AI driver (`ai`, default) or the authored pursuit
//! placeholder (`pursuit`). Reports laps, car-to-car contacts, failures, the
//! classification (race rules in docs/RACE_RULES_RESEARCH.md) and an optional
//! per-tick TSV of car 0's AI telemetry. `--route tracks/<region>/<track>/<route>`
//! (anywhere in the arguments) selects the circuit; Donington route_0 by default.
//! `--cars STEM[,STEM...]` (anywhere) sets the car model of each grid slot,
//! cycled over the field (`bmw,lac` alternates); all Lacetti by default.
use grid_math::SimMath;
use std::collections::HashMap;
use grid_tools::{
    ai_driver::{AiData, AiDriver, NORMAL_DIFFICULTY, Other, Parameters, View},
    car::Car,
    pursuit_driver::PursuitDriver,
    race::{Out, Status},
    route::Route,
    source_vehicle::{Controls, Runtime, multi::MultiRuntime},
};
use std::{io::Write, path::Path};

enum Driver {
    Ai(Box<AiDriver>),
    Pursuit(PursuitDriver),
}

/// A `GRID_CONTROL_REPLAY` row: the car's controls, and its torque factor and four grips.
type Replayed = (Option<Controls>, Option<(f32, [f32; 4])>);

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // GRID_MODS=DIR with GRID_GAME_ROOT: the packs of this mods folder can race.
    if let (Some(mods), Some(root)) = (std::env::var_os("GRID_MODS"), std::env::var_os("GRID_GAME_ROOT")) {
        let overlay = grid_formats::game_fs::Overlay::scan(Path::new(&root), Path::new(&mods))?;
        println!("{}", overlay.report().line());
        grid_formats::game_fs::install(overlay);
        println!("{}", grid_tools::extra_content::install(Path::new(&root), grid_tools::extra_content::Content::All));
    }
    let route = match args.iter().position(|a| a == "--route") {
        Some(i) if i + 1 < args.len() => {
            let route = Route::new(&args[i + 1])?;
            args.drain(i..i + 2);
            route
        }
        Some(_) => return Err("--route needs tracks/<region>/<track>/<route>".into()),
        None => Route::default(),
    };
    // `--demolition`: the Demolition Derby rules (grid_tools::demolition).
    let demolition = match args.iter().position(|a| a == "--demolition") {
        Some(i) => {
            args.remove(i);
            true
        }
        None => false,
    };
    // `--subroute 1`: the point-to-point route's second (reverse) direction.
    let route = match args.iter().position(|a| a == "--subroute") {
        Some(i) if i + 1 < args.len() => {
            let subroute = args[i + 1].parse()?;
            args.drain(i..i + 2);
            route.with_subroute(subroute)?
        }
        Some(_) => return Err("--subroute needs 0 or 1".into()),
        None => route,
    };
    let models = match args.iter().position(|a| a == "--cars") {
        Some(i) if i + 1 < args.len() => {
            let models = Car::list(&args[i + 1])?;
            args.drain(i..i + 2);
            models
        }
        Some(_) => return Err("--cars needs STEM[,STEM...]".into()),
        None => Vec::new(),
    };
    // `--discipline drift_battle`: the drift_battle AI config and choreographer
    // set, every car scored by the drift scorer (docs/DISCIPLINES.md).
    // `--discipline drift_grand_prix`: one car on the track (an AI drift
    // driver stands in for the player, AUTHORED) and the pool's other cars
    // as virtual rivals, estimated at the race end.
    use grid_tools::virtual_race::Format;
    let discipline = match args.iter().position(|a| a == "--discipline") {
        Some(i) => {
            let format = args
                .get(i + 1)
                .and_then(|name| Format::from_name(name))
                .filter(|f| *f != Format::DriftFreestyle)
                .ok_or("--discipline needs drift_battle or drift_grand_prix")?;
            args.drain(i..i + 2);
            Some(format)
        }
        None => None,
    };
    let drift = discipline.is_some();
    // [V] only the drift formats keep the close-drift flags (Route::with_drift_flags).
    let route = if drift { route.with_drift_flags() } else { route };
    // The drift AI config: the stand-in player's drift line and behaviour in
    // a Drift GP come from the drift_battle section (the drift_grand_prix
    // section switches every behaviour off).
    // A derby reads the single_demolition_race section [D].
    let format = if demolition {
        Some("single_demolition_race")
    } else {
        drift.then_some("drift_battle")
    };
    // GRID_AI_CLASS=CLASS: another ai_vehicle_config/ai_vehicle_track class
    // for every car (research); by default each car's own database classes.
    let class_variable = std::env::var("GRID_AI_CLASS").ok();
    if !(5..=7).contains(&args.len()) {
        return Err(
            "usage: grid-opponent-race [--route ROUTE] [--subroute N] [--cars STEM,...] [--discipline drift_battle|drift_grand_prix] [--demolition] ROOT CD01 BP01 CARS TICKS [ai|pursuit] [local/TRACE.tsv]"
                .into(),
        );
    }
    let root = Path::new(&args[0]);
    let table = grid_formats::game_fs::read(&args[1])?;
    let events = Some(grid_tools::body_impact_parameters::read(&grid_formats::game_fs::read(
        &args[2],
    )?)?);
    let cars: usize = args[3].parse()?;
    let ticks: u64 = args[4].parse()?;
    if !(1..=20).contains(&cars) || ticks > 200_000 {
        return Err("1..20 cars (the routes have 20 grid slots) and at most 200000 ticks".into());
    }
    let kind = args.get(5).map_or("ai", String::as_str);
    let mut trace = match args.get(6) {
        Some(path) => {
            if !Path::new(path).starts_with("local") {
                return Err("trace must stay under local/".into());
            }
            Some(std::io::BufWriter::new(std::fs::File::create(path)?))
        }
        None => None,
    };
    let slots: Vec<String> = (0..cars).map(|i| format!("slot_{i:02}")).collect();
    let slot_refs: Vec<&str> = slots.iter().map(String::as_str).collect();
    // GRID_DEFORMATION_PARAMETERS=private DF01: every car deforms, as in the
    // windowed race.
    let deformation = match std::env::var_os("GRID_DEFORMATION_PARAMETERS") {
        Some(path) => Some(grid_tools::deformation_parameters::read(&grid_formats::game_fs::read(
            path,
        )?)?),
        None => None,
    };
    // Without `--cars` a Drift Battle runs the free-race field of the
    // original's `drift_battle` pool, as grid-app's Drift Battle does (the
    // original never races touring cars in a drift event; F1225's soak did).
    // GRID_SERIES_SEED picks the draw (default 0, AUTHORED: the original
    // seeds it from the clock). Other runs keep the default car.
    let models = if !models.is_empty() {
        models
    } else if discipline == Some(Format::DriftBattle) {
        let seed = std::env::var("GRID_SERIES_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        let event = grid_tools::series::Event::prepare(
            root,
            "drift_battle",
            &route,
            None,
            Some(cars.saturating_sub(1)),
            true,
            seed,
        )?;
        std::iter::once(event.player.clone()).chain(event.cars()).collect()
    } else {
        vec![Car::default()]
    };
    let field: Vec<&Car> = (0..cars).map(|i| &models[i % models.len()]).collect();
    let entries: Vec<(&str, &Car)> = slot_refs
        .iter()
        .copied()
        .zip(field.iter().copied())
        .collect();
    let mut multi =
        MultiRuntime::load_deforming_on(root, &route, &entries, &table, events, deformation)?;
    // GRID_DYNAMIC_PROPS=1: breakable route props (DYNAMIC_PROPS_RESEARCH.md).
    if std::env::var_os("GRID_DYNAMIC_PROPS").is_some() {
        multi.enable_dynamic_props(root)?;
    }
    // GRID_HEAT=tyres,brakes: the heat extras for every car (docs/HEAT_MODEL.md);
    // GRID_HEAT_START=TYRE,DISC: their first temperatures (°C);
    // GRID_HEAT_TRACE=local/FILE.tsv: temperatures and factors every 25 ticks.
    // GRID_HEAT_WORK=local/FILE.bin: every tick, per car 29 f32: the speed, then per
    // wheel load, force and slip across and along, brake torque, spin.
    if let Ok(text) = std::env::var("GRID_HEAT") {
        let options = grid_tools::heat::Options::parse(&text).ok_or("GRID_HEAT needs tyres and/or brakes")?;
        for (car, model) in multi.cars.iter_mut().zip(&field) {
            car.set_heat(options, grid_tools::heat::Class::of_car(root, model)?);
            if let Ok(start) = std::env::var("GRID_HEAT_START") {
                let (tyre, disc) = start.split_once(',').ok_or("GRID_HEAT_START needs TYRE,DISC")?;
                car.set_temperatures(tyre.parse()?, disc.parse()?);
            }
        }
    }
    let mut heat_trace = match std::env::var("GRID_HEAT_TRACE") {
        Ok(path) if Path::new(&path).starts_with("local") => {
            Some(std::io::BufWriter::new(std::fs::File::create(path)?))
        }
        Ok(_) => return Err("GRID_HEAT_TRACE must stay under local/".into()),
        Err(_) => None,
    };
    let mut heat_work = match std::env::var("GRID_HEAT_WORK") {
        Ok(path) if Path::new(&path).starts_with("local") => {
            Some(std::io::BufWriter::new(std::fs::File::create(path)?))
        }
        Ok(_) => return Err("GRID_HEAT_WORK must stay under local/".into()),
        Err(_) => None,
    };
    // GRID_STOPS=HIGH,LOW (m/s): every car speeds up to HIGH and brakes hard to
    // LOW, over and over, steered by its AI driver (repeated stops).
    let stops: Option<(f32, f32)> = std::env::var("GRID_STOPS").ok().and_then(|v| {
        let (high, low) = v.split_once(',')?;
        Some((high.parse().ok()?, low.parse().ok()?))
    });
    // GRID_FLICK=SPEED (m/s): every car speeds up to SPEED, then turns the wheel
    // fully for one second, to the left and right in turn (grip at the limit).
    let flick: Option<f32> = std::env::var("GRID_FLICK").ok().and_then(|v| v.parse().ok());
    // Per car: pose and tick at the turn, the velocities since; how many are done.
    type Flick = ([f32; 16], u64, Vec<[f32; 3]>);
    let mut turning: Vec<(Option<Flick>, u32)> = vec![(None, 0); cars];
    // Per car: where a running stop began, its tick; and how many are done.
    let mut stopping: Vec<Option<([f32; 16], u64)>> = vec![None; cars];
    let mut stops_done = vec![0u32; cars];
    // Each car's own AI classes and statistics (brake tables).
    let mut by_model = std::collections::BTreeMap::new();
    for model in &models {
        let data = match &class_variable {
            Some(class) => AiData::load_named(
                root,
                route.path(),
                route.ai_track(),
                (class, class),
                model.stem(),
                format,
            )?,
            // GRID_AI_NEAREST=1: the Custom Race's rule for unlisted classes.
            None if std::env::var_os("GRID_AI_NEAREST").is_some() => {
                AiData::load_route_nearest(root, &route, model, format)?
            }
            None => AiData::load_route(root, &route, model, format)?,
        };
        by_model.insert(model.clone(), data);
    }
    let car_data: Vec<&AiData> = field.iter().map(|m| &by_model[*m]).collect();
    let data = car_data[0];
    let progress = grid_tools::lap_progress::load_route(root, &route)?.progress;
    // GRID_AI_CHARACTERISTICS=private TSV: per-driver characteristics (row k = car k).
    let characteristics = match std::env::var_os("GRID_AI_CHARACTERISTICS") {
        Some(path) => grid_tools::ai_driver::read_characteristics(&grid_formats::game_fs::read_to_string(path)?)?,
        None => Vec::new(),
    };
    let characteristic = |car: usize, name: &str| {
        characteristics
            .get(car % characteristics.len().max(1))
            .and_then(|row| row.get(name).copied())
            .unwrap_or(1.)
    };
    // GRID_REFERENCE_CAR=k: car k stands in for the human player (it still
    // drives with the AI and its grips, and is never paced); the race manager paces the
    // others with GRID_AI_SETTINGS (grid_tools::ai_pacing::Settings).
    // Without it nothing is paced, as before.
    let reference: Option<usize> = std::env::var("GRID_REFERENCE_CAR")
        .ok()
        .map(|v| v.parse())
        .transpose()?
        .filter(|&k| k < cars);
    multi.player = reference.unwrap_or(0);
    let settings = match std::env::var("GRID_AI_SETTINGS") {
        Ok(spec) => grid_tools::ai_pacing::Settings::parse(&spec)?,
        Err(_) => grid_tools::ai_pacing::Settings::default(),
    };
    let difficulty = if reference.is_some() {
        settings.difficulty
    } else {
        NORMAL_DIFFICULTY
    };
    // GRID_AI_SEED_OFFSET=k shifts every AI driver's seed and the race
    // manager's by 1000·k (noise band of the first-corner measurements,
    // docs/AI_OVERTAKING_RESEARCH.md §8.5).
    let seed_offset: u32 = std::env::var("GRID_AI_SEED_OFFSET")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut drivers: Vec<Driver> = (0..cars)
        .map(|i| -> Result<Driver, Box<dyn std::error::Error>> {
            Ok(match kind {
                "ai" => Driver::Ai(Box::new(AiDriver::new(
                    Parameters::new(car_data[i], difficulty, |name| {
                        characteristics
                            .get(i % characteristics.len().max(1))
                            .and_then(|row| row.get(name).copied())
                            .unwrap_or(1.)
                    })?,
                    0x5eed + i as u32 + 1000 * seed_offset,
                ))),
                "pursuit" => Driver::Pursuit(PursuitDriver::new(&progress, 18. + i as f64 * 0.5)),
                _ => return Err("driver must be ai or pursuit".into()),
            })
        })
        .collect::<Result<_, _>>()?;
    println!(
        "route={}{} driver={kind} maximum_steering_angle={} line_length={}",
        route.path(),
        // Absent for the default field, so its output stays byte-identical.
        if models == [Car::default()] {
            String::new()
        } else {
            let stems: Vec<&str> = field.iter().map(|c| c.stem()).collect();
            format!(" cars={}", stems.join(","))
        },
        multi.cars[0].maximum_steering_angle(),
        data.line.length
    );
    if let Some(t) = &mut trace {
        writeln!(
            t,
            "tick\tspeed\tthrottle\tbrake\tsteering\tarc\tlook_ahead\tcurvature\theading_error\tline_distance\tline_target\toffset\tline_error\tslip\treverse_gear\tbehaviour"
        )?;
    }
    let positions_of = |multi: &MultiRuntime| -> Vec<[f32; 3]> {
        multi
            .cars
            .iter()
            .map(|c| {
                let p = c.pose();
                [p[12], p[13], p[14]]
            })
            .collect()
    };
    let start = {
        let gate = &progress.gates[0];
        std::array::from_fn(|k| (gate.left[k] + gate.right[k]) * 0.5)
    };
    // GRID_RACE_LAPS=n (default 2).
    let race_laps: u32 = std::env::var("GRID_RACE_LAPS")
        .ok()
        .map(|v| v.parse())
        .transpose()?
        .unwrap_or(2);
    // A point-to-point run is one run from the start gate to the finish gate.
    let open = progress.kind == grid_formats::progress::TrackKind::PointToPoint;
    multi.rival_mass = grid_world::rival_mass::Rule::of_event(demolition, open);
    let mut standings = if open {
        let gate = progress.gates.last().unwrap();
        let finish = std::array::from_fn(|k| (gate.left[k] + gate.right[k]) * 0.5);
        println!(
            "point_to_point subroute={} run_length={:.2}",
            route.subroute(),
            progress.total_distance
        );
        grid_tools::race::Standings::new_run(&data.line, start, finish, &positions_of(&multi))
    } else {
        // Cars still racing at the tick limit are estimated as the game
        // estimates them (0x67FFB0; docs/RACE_RULES_RESEARCH.md section 1).
        grid_tools::race::Standings::new(&data.line, race_laps, start, &positions_of(&multi))
            .with_estimator(grid_tools::virtual_race::circuit_estimator(
                root,
                route.path(),
                difficulty,
                demolition,
            )?)
    };
    if let Some(track) = grid_tools::race::track_line(root, &route, &progress)? {
        standings = standings.with_track(&data.line, &track, &positions_of(&multi));
    }
    let race_laps = if open { 1 } else { race_laps };
    // Marshal flags of a lap race (grid_tools::race_flags): every raised flag
    // is printed; the race starts at tick 0 here.
    let mut flags = if open {
        None
    } else {
        Some(grid_tools::race_flags::RaceFlags::load(root, demolition, &data.line, cars)?)
    };
    // Cars with lap timing finish on their line crossings (0x912170), the
    // rest on the racing-line distance.
    let timed_cars: Vec<usize> = (0..multi.cars.len())
        .filter(|&i| multi.cars[i].lap.is_some())
        .collect();
    let names: Vec<String> = (0..cars).map(|i| format!("car{i}")).collect();
    let mut field = match reference {
        Some(k) => {
            println!("pacing reference=car{k} settings={settings} laps={race_laps}");
            Some(grid_tools::ai_pacing::Field::new(
                grid_tools::ai_pacing::Data::load_for(
                    root,
                    &settings,
                    grid_tools::ai_pacing::rules_name(Default::default(), format),
                )?,
                settings.clone(),
                &data.line,
                race_laps,
                start,
                &positions_of(&multi),
                k,
                (0..cars).map(|i| characteristic(i, "mistakes")).collect(),
                0x5eed + 1000 * seed_offset,
            )
            .with_progress(&data.line, &progress, &positions_of(&multi))
            .with_classes(
                &data.line,
                grid_tools::series::lemans_sort_orders(root, multi.cars.iter().map(|c| c.car())),
                &positions_of(&multi),
            ))
        }
        None => None,
    };
    if let Some(f) = &field {
        // Race distance in progress-track metres, as the original measures it.
        let metric = if f.uses_progress() { "progress" } else { "line" };
        println!("pacing_distance={metric}");
    }
    // GRID_BLOW_TYRE=car:tick[:wheel] (with GRID_REFERENCE_CAR): fail a wheel.
    let blow_tyre: Option<(usize, u64, usize)> = match std::env::var("GRID_BLOW_TYRE") {
        Ok(v) => {
            let parts: Vec<&str> = v.split(':').collect();
            if field.is_none() || !(2..=3).contains(&parts.len()) {
                return Err("GRID_BLOW_TYRE=car:tick[:wheel] needs GRID_REFERENCE_CAR".into());
            }
            Some((
                parts[0].parse()?,
                parts[1].parse()?,
                parts.get(2).map_or(Ok(0), |w| w.parse())?,
            ))
        }
        Err(_) => None,
    };
    // GRID_LOSE_WHEEL=car:tick[:wheel] (default 2, front left): that car loses
    // the wheel after the tick, as the loose-part rule would; the wheel
    // becomes a debris body of the shared world (F353).
    let lose_wheel: Option<(usize, u64, usize)> = match std::env::var("GRID_LOSE_WHEEL") {
        Ok(v) => {
            let parts: Vec<&str> = v.split(':').collect();
            if !(2..=3).contains(&parts.len()) {
                return Err("GRID_LOSE_WHEEL=car:tick[:wheel]".into());
            }
            Some((
                parts[0].parse()?,
                parts[1].parse()?,
                parts.get(2).map_or(Ok(2), |w| w.parse())?,
            ))
        }
        Err(_) => None,
    };
    // GRID_PART_TRACE=tick:local/X.tsv: every car's hinged body parts come
    // loose at the tick; from then on each hanging part's turn (rotation
    // vector, degrees) and its centre's shift (m) against its place on the
    // car, in car axes, every tick. GRID_PART_ONLY=part,...: only these.
    let mut part_trace = match std::env::var("GRID_PART_TRACE") {
        Ok(v) => {
            let (tick, path) = v.split_once(':').ok_or("GRID_PART_TRACE=tick:file")?;
            let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
            std::io::Write::write_all(&mut out, b"tick\tcar\tpart\tspeed\trx\try\trz\tx\ty\tz\n")?;
            Some((tick.parse::<u64>()?, out))
        }
        Err(_) => None,
    };
    // GRID_PACING_TRACE=local/X.tsv: per tick and AI car the race-manager state.
    let mut pacing_trace = match std::env::var("GRID_PACING_TRACE") {
        Ok(path) => {
            if !Path::new(&path).starts_with("local") {
                return Err("trace must stay under local/".into());
            }
            let mut t = std::io::BufWriter::new(std::fs::File::create(path)?);
            writeln!(
                t,
                "tick\tcar\tlaps\tplace\tspeed\ta\tb\tbackwards\ttorque\tgrip_rl\tgrip_fl\tarmed\tactive\tbehaviour"
            )?;
            Some(t)
        }
        Err(_) => None,
    };
    // GRID_REFERENCE_GAP=m keeps the reference car at least m metres behind the
    // rival in front of it by easing its throttle: a player who follows the
    // field. The race manager triggers its mistakes by the distance to the
    // reference, so a reference that races inside the field gets more of them,
    // and closer to other cars (docs/AI_LIVE_ROWS_2026_12.md §7).
    let reference_gap: Option<f64> = std::env::var("GRID_REFERENCE_GAP")
        .ok()
        .map(|v| v.parse())
        .transpose()?;
    // GRID_SLOW_CAR0=f scales car 0's throttle (slowed-leader overtaking check).
    let slow: f32 = std::env::var("GRID_SLOW_CAR0")
        .ok()
        .map(|v| v.parse())
        .transpose()?
        .unwrap_or(1.);
    let tick_variable = |name: &str| -> Result<Option<u64>, Box<dyn std::error::Error>> {
        Ok(std::env::var(name).ok().map(|v| v.parse()).transpose()?)
    };
    let stop_car0 = tick_variable("GRID_STOP_CAR0")?;
    // GRID_PARKED_CAR=k: car k holds the brake from the start, as the idle
    // player at the back of the grid in a live field capture of the original.
    let parked_car: Option<usize> = std::env::var("GRID_PARKED_CAR")
        .ok()
        .map(|v| v.parse())
        .transpose()?
        .filter(|&k| k < cars);
    // GRID_GRID_HOLD=idle,full (seconds): before the AI drives, every car is
    // held on the handbrake, first at throttle 0, then at full throttle (the
    // start states 1 and 0 of a live field capture of the original).
    let grid_hold: Option<(u64, u64)> = match std::env::var("GRID_GRID_HOLD") {
        Ok(v) => {
            let (idle, full) = v.split_once(',').ok_or("GRID_GRID_HOLD=idle,full")?;
            let ticks = |s: &str| -> Result<u64, Box<dyn std::error::Error>> {
                Ok(
                    (s.parse::<f64>()? / f64::from(grid_tools::source_vehicle::DELTA)).round()
                        as u64,
                )
            };
            Some((ticks(idle)?, ticks(full)?))
        }
        Err(_) => None,
    };
    // GRID_FIELD_TRACE=local/X.tsv: per tick every car's position, speed,
    // controls and behaviour, and the car pairs in contact.
    // GRID_FIELD_DETAIL=1: the behaviour column also carries the planned
    // offset, line error, line and governor targets, heading error, contact
    // type, arc, alongside slots, body slip (degrees), yaw rate, gear and wheels in contact
    // (Behaviour/o../e../lt../gt../h../c../arc../L../R../b../w../g../a..).
    let field_detail = std::env::var_os("GRID_FIELD_DETAIL").is_some();
    let mut field_trace = match std::env::var("GRID_FIELD_TRACE") {
        Ok(path) => {
            if !Path::new(&path).starts_with("local") {
                return Err("trace must stay under local/".into());
            }
            let mut t = std::io::BufWriter::new(std::fs::File::create(path)?);
            write!(t, "tick")?;
            for i in 0..cars {
                write!(
                    t,
                    "\tc{i}_x\tc{i}_y\tc{i}_z\tc{i}_v\tc{i}_thr\tc{i}_brk\tc{i}_steer\tc{i}_beh"
                )?;
            }
            writeln!(t, "\tpairs")?;
            Some(t)
        }
        Err(_) => None,
    };
    // GRID_FIELD_EXTRA="17a0:120,1990:540" (hex vehicle offset:length pairs,
    // with GRID_FIELD_TRACE): also writes TRACE.extra.tsv, per tick and car the
    // little-endian hex of each range, in the layout tools/capture_grid_field.py
    // writes for the original, so one decoder reads both.
    let mut field_extra = match (std::env::var("GRID_FIELD_EXTRA"), std::env::var("GRID_FIELD_TRACE")) {
        (Ok(ranges), Ok(path)) => {
            let ranges = ranges
                .split(',')
                .filter(|r| !r.is_empty())
                .map(|r| {
                    let (o, n) = r.split_once(':').ok_or("GRID_FIELD_EXTRA=offset:length,...")?;
                    Ok((usize::from_str_radix(o, 16)?, usize::from_str_radix(n, 16)?))
                })
                .collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()?;
            if ranges.iter().any(|&(o, n)| o % 4 != 0 || n % 4 != 0 || n == 0) {
                return Err("GRID_FIELD_EXTRA ranges must be word aligned".into());
            }
            let mut t = std::io::BufWriter::new(std::fs::File::create(format!("{path}.extra.tsv"))?);
            let list: Vec<String> = ranges.iter().map(|(o, n)| format!("{o:x}:{n:x}")).collect();
            writeln!(t, "#FX01	{}", list.join(","))?;
            Some((t, ranges))
        }
        _ => None,
    };
    // GRID_PROP_TRACE=local/X.tsv: every solved car-against-prop-box contact
    // of every tick (box index, template, point, normal, impulse), and the
    // car's speed, to find the boxes a field hits.
    let mut prop_trace = match std::env::var("GRID_PROP_TRACE") {
        Ok(path) => {
            if !Path::new(&path).starts_with("local") {
                return Err("trace must stay under local/".into());
            }
            let mut t = std::io::BufWriter::new(std::fs::File::create(path)?);
            writeln!(t, "tick\tcar\tspeed\tbox\ttemplate\tx\ty\tz\tnx\tny\tnz\timpulse")?;
            Some(t)
        }
        Err(_) => None,
    };
    // GRID_ENGINE_AUDIO_TRACE=local/X.tsv: per tick, car 0's engine-audio
    // inputs as grid-app publishes them after the tick (`Control::vehicle`
    // with the applied throttle, vehicle +0xE1C), the driver's throttle and
    // the gear whine (`engine_audio_whine`, run per tick as grid-app does),
    // for offline renders.
    let mut engine_trace = match std::env::var("GRID_ENGINE_AUDIO_TRACE") {
        Ok(path) => {
            if !Path::new(&path).starts_with("local") {
                return Err("trace must stay under local/".into());
            }
            let mut t = std::io::BufWriter::new(std::fs::File::create(path)?);
            writeln!(t, "tick	normalized_rpm	applied_throttle	gear	driver_throttle	whine	handbrake")?;
            let settings = grid_tools::engine_audio_whine::Settings::load(root, &models[0])?;
            Some((t, grid_tools::engine_audio_whine::Whine::new(settings, 0x5eed)))
        }
        Err(_) => None,
    };
    // GRID_COLLISION_AUDIO_TRACE=local/X.tsv: per tick, what the collision
    // sound listener (`collision_audio`) starts for each car and each car's
    // scrape level, as grid-app would play them (presentation only).
    let mut collision_trace = match std::env::var("GRID_COLLISION_AUDIO_TRACE") {
        Ok(path) => {
            if !Path::new(&path).starts_with("local") {
                return Err("trace must stay under local/".into());
            }
            let bank = grid_tools::collision_audio::Bank::load(root)?;
            let heights = entries
                .iter()
                .map(|(_, m)| grid_tools::collision_audio::Heights::of(root, m))
                .collect::<Result<Vec<_>, _>>()?;
            let mut t = std::io::BufWriter::new(std::fs::File::create(path)?);
            writeln!(t, "tick\tcar\tkind\tvariety\tvolume_db\tpitch\tgroup\tcontacts\tspeed")?;
            let table = grid_tools::prop_audio::Table::load(root)?;
            Some((t, grid_tools::collision_audio::Listener::new(bank), heights, table))
        }
        Err(_) => None,
    };
    let mut prop_sound_time = std::time::Duration::ZERO;
    // GRID_RETIRE_CAR=car:tick: that car's controls fail at that tick, so the
    // shared world retires and holds it (F323) in front of the field.
    let retire_car = match std::env::var("GRID_RETIRE_CAR") {
        Ok(v) => {
            let (car, tick) = v.split_once(':').ok_or("GRID_RETIRE_CAR=car:tick")?;
            Some((car.parse::<usize>()?, tick.parse::<u64>()?))
        }
        Err(_) => None,
    };
    // GRID_BREAK_PROPS=PREFIX:PIECES (with GRID_DYNAMIC_PROPS): before the
    // first tick, breakable props whose template starts with PREFIX break in
    // catalog order until at least PIECES loose pieces lie on the track.
    if let Ok(v) = std::env::var("GRID_BREAK_PROPS") {
        let (prefix, pieces) = v.rsplit_once(':').ok_or("GRID_BREAK_PROPS=PREFIX:PIECES")?;
        eprintln!("GRID_BREAK_PROPS: {} pieces", multi.break_props(prefix, pieces.parse()?));
    }
    // GRID_WORLD_HASH=N: every N ticks a hash of all bodies (cars and loose
    // pieces) and of the cars' whole records (their dents among them) over all
    // ticks so far, to compare two programs.
    let hash_every: Option<u64> = std::env::var("GRID_WORLD_HASH").ok().map(|v| v.parse()).transpose()?;
    let mut world_hash = std::hash::DefaultHasher::new();
    // GRID_PROP_TARGET=TEMPLATE:INDEX (with GRID_DYNAMIC_PROPS): car 0 runs the
    // authored validation drive into that breakable while the field races.
    let mut prop_target = match (std::env::var("GRID_PROP_TARGET"), multi.dynamic_props()) {
        (Ok(target), Some(props)) => Some(grid_tools::dynamic_props::PropPursuit::new(
            root,
            &route,
            &props.catalog,
            &target,
            15.,
        )?),
        (Ok(_), None) => return Err("GRID_PROP_TARGET needs GRID_DYNAMIC_PROPS".into()),
        _ => None,
    };
    // GRID_SPIN_CAR0=tick[:ticks] (default 60 ticks).
    // GRID_STATE_INJECT=FILE:TICK: at that tick every car listed in FILE
    // (rows `car`, 16 pose words, linear xyzw, angular xyzw) is moved to
    // that pose and velocity, keeping its wheels and suspension
    // (FIRST_CORNER_LIVE §18: a captured field state injected mid-run).
    // Without `:TICK` each row starts with its own tick, so a car can be held
    // on a recorded path and then let go.
    let state_inject = match std::env::var("GRID_STATE_INJECT") {
        Ok(v) => {
            let (path, tick) = match v.rsplit_once(':') {
                Some((path, tick)) if tick.parse::<u64>().is_ok() => (path, tick.parse().ok()),
                _ => (v.as_str(), None),
            };
            let mut rows: HashMap<u64, Vec<_>> = HashMap::new();
            for line in grid_formats::game_fs::read_to_string(path)?.lines().filter(|l| !l.starts_with('#')) {
                let mut words = line.split_whitespace();
                let at: u64 = match tick {
                    Some(tick) => tick,
                    None => words.next().ok_or("GRID_STATE_INJECT: empty row")?.parse()?,
                };
                let f: Vec<f32> = words.map(str::parse).collect::<Result<_, _>>()?;
                if f.len() != 25 {
                    return Err("GRID_STATE_INJECT row: [tick,] car, 16 pose, 4 linear, 4 angular".into());
                }
                let pose: [f32; 16] = f[1..17].try_into()?;
                let linear: [f32; 4] = f[17..21].try_into()?;
                let angular: [f32; 4] = f[21..25].try_into()?;
                rows.entry(at).or_default().push((f[0] as usize, pose, linear, angular));
            }
            rows
        }
        Err(_) => HashMap::new(),
    };
    // GRID_CONTROL_REPLAY=FILE: rows `tick car throttle brake steering`
    // replace those cars' controls on those ticks. Five more columns, torque
    // factor and grip RL RR FL FR, also replace the race manager's outputs.
    // `-` as the throttle keeps the driver's own controls on that tick. Rows
    // without the five columns are a player's: the car then gets no AI packet.
    let control_replay: HashMap<(u64, usize), Replayed> =
        match std::env::var("GRID_CONTROL_REPLAY") {
            Ok(path) => {
                let mut replay = std::collections::HashMap::new();
                for line in grid_formats::game_fs::read_to_string(path)?.lines().filter(|l| !l.starts_with('#')) {
                    let f: Vec<&str> = line.split_whitespace().collect();
                    let pacing = match f.len() {
                        5 => None,
                        10 => Some((f[5].parse()?, [f[6].parse()?, f[7].parse()?, f[8].parse()?, f[9].parse()?])),
                        _ => return Err("GRID_CONTROL_REPLAY row: tick car throttle brake steering [torque, 4 grips]".into()),
                    };
                    replay.insert(
                        (f[0].parse()?, f[1].parse()?),
                        (
                            if f[2] == "-" {
                                None
                            } else {
                                Some(Controls {
                                    throttle: f[2].parse()?,
                                    brake: f[3].parse()?,
                                    steering: f[4].parse()?,
                                    handbrake: false,
                                })
                            },
                            pacing,
                        ),
                    );
                }
                replay
            }
            Err(_) => Default::default(),
        };
    let spin_car0 = match std::env::var("GRID_SPIN_CAR0") {
        Ok(v) => {
            let (start, length) = v.split_once(':').unwrap_or((&v, "60"));
            Some((start.parse::<u64>()?, length.parse::<u64>()?))
        }
        Err(_) => None,
    };
    // GRID_DAMAGE_CAR0=realistic|normal|off: the player damage option
    // (FUN_00654C20) on car 0; AI cars keep the constructor's gain 1.0.
    if let Ok(v) = std::env::var("GRID_DAMAGE_CAR0") {
        let damage =
            grid_tools::source_vehicle::assists::Assists::parse(&format!("damage={v}"))?.damage;
        let owner = &mut multi.cars[0].state.car;
        damage.apply(&mut owner.owner.vehicle);
        damage.apply(&mut owner.frame.body);
        println!("damage car0 option={v} mode={}", damage.mode());
    }
    // GRID_CRASH_CAR0=TICK:IMPULSE:COUNT: before that tick, COUNT frontal hits
    // of solved impulse IMPULSE at the bumper centre (local 0, 0.3, 2.2) go
    // through the original 9E6660 dispatcher with the single-player impact
    // scale 1.0 (global E4FC30), as the body handler 9EF360 would pass them.
    let crash_car0 = match std::env::var("GRID_CRASH_CAR0") {
        Ok(v) => {
            let parts: Vec<&str> = v.split(':').collect();
            if parts.len() != 3 {
                return Err("GRID_CRASH_CAR0 needs TICK:IMPULSE:COUNT".into());
            }
            Some((
                parts[0].parse::<u64>()?,
                parts[1].parse::<f32>()?,
                parts[2].parse::<u32>()?,
            ))
        }
        Err(_) => None,
    };
    // Drift events: drift.xml, the route's close-drift flags and one entry
    // per car (all AI cars at the difficulty's DifficultyBias level); the
    // battle multiplier only in a Drift Battle (0x5F4E60). The virtual race
    // of the route's free-race pool row estimates zero scores at the end.
    let mut drift_event = match discipline {
        Some(format) => {
            let settings = grid_tools::drift::Settings::load(root)?;
            let flags = grid_tools::drift::close_drift_flags(root, &route)?;
            let level = grid_tools::drift::ai_level(difficulty);
            let pool = grid_tools::virtual_race::drift_pool(format, route.path());
            if format == Format::DriftGrandPrix && cars != 1 {
                return Err("drift_grand_prix runs one car on the track".into());
            }
            let rivals = match format {
                Format::DriftGrandPrix => std::env::var("GRID_DRIFT_RIVALS")
                    .ok()
                    .map(|v| v.parse::<usize>())
                    .transpose()?
                    .unwrap_or(pool.map_or(1, |p| p.max_cars as usize - 1)),
                _ => 0,
            };
            let race = grid_tools::virtual_race::VirtualRace::new(
                pool,
                grid_tools::virtual_race::difficulty(2, level),
                0x5eed,
            );
            println!(
                "{} close_drift_flags={} ai_level={level} base_result={:?} rivals={rivals}",
                format.name(),
                flags.len(),
                pool.map(|p| p.base_result)
            );
            let battle = format == Format::DriftBattle;
            let entries = (0..cars + rivals)
                .map(|_| grid_tools::drift::Entry::new(battle, Some(level), false))
                .collect::<Vec<_>>();
            Some((settings, flags, entries, multi.close_drift_flag_boxes(), race))
        }
        None => None,
    };
    // Per car: drift-behaviour ticks, drift-mode ticks, ticks the drift test
    // fired, and the largest slip angle (degrees).
    let mut drift_counts = vec![(0u64, 0u64, 0u64, 0f32); cars];
    // Drift quality (research measure, AUTHORED): spins (body slip above 90°
    // until it falls below 45°), barrier hits (a static or prop contact above
    // collisionThreshold with a mostly horizontal normal, new after 1 s
    // without one) and stalled seconds (below 1 m/s while racing).
    let mut quality = vec![Quality::default(); cars];
    let mut behaviours = vec![(grid_tools::ai_driver::Behaviour::Race, 0u8, 0u8, false); cars];
    let mut pair_contacts = vec![vec![0usize; cars]; cars];
    let mut car_contacts = 0;
    let mut laps: Vec<Vec<f64>> = vec![Vec::new(); cars];
    let mut derby = if demolition {
        let s = grid_tools::demolition::Settings::load(root)?;
        println!("demolition {s:?}");
        Some((s, vec![grid_tools::demolition::NotMoving::default(); cars]))
    } else {
        None
    };
    let trace_laps = std::env::var_os("GRID_TRACE_LAPS").is_some();
    // GRID_SERIAL_TWIN=1 (F568): every tick also runs on a serial clone of
    // the world, and every body and car record must match the parallel tick.
    let serial_twin = std::env::var_os("GRID_SERIAL_TWIN").is_some();
    let mut twin_checked = (0u64, 0usize);
    // GRID_BODY_HASH=1: a digest over every body word (cars, loose pieces, lost
    // parts) of every tick on stderr, to compare two builds.
    let mut body_hash = std::env::var_os("GRID_BODY_HASH").map(|_| 0xcbf2_9ce4_8422_2325u64);
    let mut maximum_speed = 0f32;
    for _ in 0..ticks {
        // The parked and reference cars stand in for the human player
        // (record state 0).
        let positions: Vec<Other> = multi
            .cars
            .iter()
            .enumerate()
            .map(|(i, c)| {
                Other::of(i as u32 + 1, c)
                    .human(parked_car == Some(i) || reference == Some(i))
            })
            .collect();
        // The race place (drift test, line choice 0x794870); in drift events
        // without a race manager the AI request grips of the last update
        // reach the wheels here, as the grip application 0x408710 does.
        for (i, driver) in drivers.iter_mut().enumerate() {
            if let Driver::Ai(ai) = driver {
                // The car's own finish starts the post-finish racing states.
                ai.finished = standings.status(i) == Status::Finished;
                ai.race = grid_tools::ai_driver::RaceView {
                    place: standings.position(i).saturating_sub(1) as u32,
                    cars: cars as u32,
                    progress: standings.laps_covered(i) as f32,
                };
                if drift && field.is_none() {
                    multi.cars[i].set_ai_grip(ai.request_grip());
                    multi.cars[i].set_ai_inertia(ai.request_inertia());
                }
            }
        }
        // Race manager before the AI update (0x4095C0). It waits for the go:
        // 0x4093B0 returns while the race time is 0.
        let held = grid_hold.is_some_and(|(idle, full)| multi.ticks < idle + full);
        if let Some(field) = field.as_mut().filter(|_| !held) {
            if let Some((car, _, wheel)) = blow_tyre.filter(|b| b.1 == multi.ticks) {
                field.blow_tyre(car, wheel);
                println!(
                    "pacing tick={} forced blow_tyre car={car} wheel={wheel}",
                    multi.ticks
                );
            }
            let mut field_cars: Vec<grid_tools::ai_pacing::Car> = multi
                .cars
                .iter()
                .zip(&mut drivers)
                .enumerate()
                .map(|(i, (c, d))| {
                    let p = c.pose();
                    grid_tools::ai_pacing::Car {
                        position: [p[12], p[13], p[14]],
                        velocity: c.velocity(),
                        racing: standings.status(i) == Status::Racing,
                        finish: (standings.status(i) == Status::Finished)
                            .then(|| standings.finished(i))
                            .flatten(),
                        damage: c.engine_damage(),
                        driver: match d {
                            Driver::Ai(ai) => Some(&mut **ai),
                            Driver::Pursuit(_) => None,
                        },
                    }
                })
                .collect();
            let outputs = field.tick(
                &data.line,
                &mut field_cars,
                grid_tools::source_vehicle::DELTA,
            );
            drop(field_cars);
            field.carry_out_removals(&mut multi);
            for line in &field.log {
                println!("pacing tick={} {line}", multi.ticks);
            }
            for (i, output) in outputs.iter().enumerate() {
                if let Some(o) = output {
                    o.apply(&mut multi.cars[i]);
                }
            }
            if let Some(t) = &mut pacing_trace {
                let order = standings.order();
                for (i, (o, d)) in outputs.iter().zip(&drivers).enumerate() {
                    if let (Some(o), Driver::Ai(ai)) = (o, d) {
                        let (armed, active) = ai.mistake();
                        let v = multi.cars[i].velocity();
                        writeln!(
                            t,
                            "{}\t{i}\t{:.4}\t{}\t{:.2}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}",
                            multi.ticks,
                            standings.laps_covered(i),
                            order.iter().position(|&c| c == i).unwrap_or(0),
                            (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt(),
                            ai.pace.a,
                            ai.pace.b,
                            u8::from(ai.pace.backwards),
                            o.torque,
                            o.grip[0],
                            o.grip[2],
                            armed.map_or(-1, i16::from),
                            active.map_or(-1, i16::from),
                            ai.telemetry.behaviour
                        )?;
                    }
                }
            }
        }
        for &(car, pose, linear, angular) in state_inject.get(&multi.ticks).into_iter().flatten() {
            multi.set_moving_state(car, pose, linear, angular)?;
        }
        let mut controls: Vec<Controls> = Vec::with_capacity(cars);
        for (i, (car, driver)) in multi.cars.iter().zip(&mut drivers).enumerate() {
            controls.push(match driver {
                // A wreck taken off the track drives no more.
                _ if multi.hidden(i) => Controls::default(),
                Driver::Ai(ai) => {
                    let others: Vec<Other> = positions
                        .iter()
                        .enumerate()
                        .filter(|&(j, _)| j != i && !multi.hidden(j))
                        .map(|(_, p)| *p)
                        .collect();
                    let view = View::of(car, multi.obstruction(i));
                    ai.controls(
                        car_data[i],
                        &view,
                        &others,
                        grid_tools::source_vehicle::DELTA,
                    )
                }
                Driver::Pursuit(p) => p.controls(car.pose(), car.velocity()),
            });
        }
        let tick = multi.ticks;
        for (i, (car, driver)) in multi.cars.iter_mut().zip(&drivers).enumerate() {
            // Pedals replayed without the race manager's columns are a
            // player's: no reverse request and no AI gearbox or steering.
            let player = matches!(control_replay.get(&(tick, i)), Some((Some(_), None)));
            if let Driver::Ai(ai) = driver
                && !player
            {
                car.set_ai_packet(ai.reverse_request());
            }
        }
        controls[0].throttle *= slow;
        if let (Some(k), Some(want)) = (reference, reference_gap) {
            let speed = |i: usize| {
                let v = multi.cars[i].velocity();
                (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
            };
            let nearest = (0..cars)
                .filter(|&i| i != k)
                .map(|i| (standings.distance(i) - standings.distance(k), i))
                .filter(|(gap, _)| *gap > 0.)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            // The gap a few seconds ahead counts: at the start, when every gap
            // is small and opening, a player does not lift.
            if let Some((ahead, i)) = nearest {
                let soon = ahead + REFERENCE_FORESIGHT * f64::from(speed(i) - speed(k));
                if soon < want {
                    controls[k].throttle *= (soon.max(0.) / want).sim_powf(1.5).clamp(0.2, 1.) as f32;
                }
            }
        }
        if let Some(pursuit) = &mut prop_target {
            let broken_at = multi
                .dynamic_props()
                .and_then(|p| p.events.first())
                .map(|e| e.tick);
            controls[0] = pursuit.controls(
                multi.cars[0].pose(),
                multi.cars[0].velocity(),
                broken_at,
                multi.ticks,
            );
        }
        if let Some((high, low)) = stops {
            for i in 0..cars {
                let car = &multi.cars[i];
                let v = car.velocity();
                let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                if stopping[i].is_none() && speed >= high {
                    stopping[i] = Some((car.pose(), multi.ticks));
                } else if let Some((from, tick)) = stopping[i].filter(|_| speed <= low) {
                    let p = car.pose();
                    let way = (0..3).map(|k| (p[12 + k] - from[12 + k]).powi(2)).sum::<f32>().sqrt();
                    let discs = car.heat().map(|h| h.wheels.map(|w| w.disc.round()));
                    stops_done[i] += 1;
                    println!(
                        "stop car{i} n={} metres={way:.1} seconds={:.2} discs={discs:?}",
                        stops_done[i],
                        (multi.ticks - tick) as f32 * grid_tools::source_vehicle::DELTA
                    );
                    stopping[i] = None;
                }
                controls[i] = Controls {
                    throttle: if stopping[i].is_some() { 0. } else { 1. },
                    brake: if stopping[i].is_some() { 1. } else { 0. },
                    ..controls[i]
                };
            }
        }
        if let Some(high) = flick {
            for (i, (turn, done)) in turning.iter_mut().enumerate() {
                let car = &multi.cars[i];
                let v = car.velocity();
                let speed = (v[0] * v[0] + v[2] * v[2]).sqrt();
                if turn.is_none() && speed >= high {
                    *turn = Some((car.pose(), multi.ticks, Vec::new()));
                }
                let Some((from, tick, path)) = turn else {
                    controls[i] = Controls { throttle: 1., brake: 0., ..controls[i] };
                    continue;
                };
                path.push([v[0], v[1], v[2]]);
                let time = (multi.ticks - *tick) as f32 * grid_tools::source_vehicle::DELTA;
                if time < 1. {
                    let steering = if *done % 2 == 0 { 1. } else { -1. };
                    controls[i] = Controls { throttle: 0.3, brake: 0., steering, ..controls[i] };
                    continue;
                }
                // Sideways: the change of velocity across the first direction of travel.
                let first = path[0];
                let length = (first[0] * first[0] + first[2] * first[2]).sqrt();
                let across = |a: [f32; 3]| (a[2] * first[0] - a[0] * first[2]) / length;
                let p = car.pose();
                let way = across(std::array::from_fn(|k| p[12 + k] - from[12 + k])).abs();
                // Over 0.16 s each, against the direction of travel at that moment.
                let peak = path.windows(11).map(|w| {
                    let (a, b) = (w[0], w[10]);
                    let l = (a[0] * a[0] + a[2] * a[2]).sqrt();
                    ((b[2] * a[0] - b[0] * a[2]) / l).abs() / (10. * grid_tools::source_vehicle::DELTA)
                });
                *done += 1;
                println!("flick car{i} n={done} metres={way:.2} peak={:.2}", peak.fold(0f32, f32::max));
                *turn = None;
            }
        }
        // GRID_STOP_CAR0=tick: car 0 brakes to a stop and stays there (avoid check).
        if stop_car0.is_some_and(|t| multi.ticks >= t) {
            controls[0] = Controls {
                brake: 1.,
                ..Default::default()
            };
        }
        if let Some((idle, full)) = grid_hold
            && multi.ticks < idle + full
        {
            for c in &mut controls {
                *c = Controls {
                    throttle: if multi.ticks < idle { 0. } else { 1. },
                    handbrake: true,
                    ..Default::default()
                };
            }
        }
        if let Some(k) = parked_car {
            controls[k] = Controls {
                brake: 1.,
                ..Default::default()
            };
        }
        for (i, c) in controls.iter_mut().enumerate() {
            if let Some((r, pacing)) = control_replay.get(&(multi.ticks, i)) {
                if let Some(r) = r {
                    *c = *r;
                }
                if let Some((torque, grip)) = *pacing {
                    multi.cars[i].set_ai_pacing(torque, grip);
                }
            }
        }
        // GRID_SPIN_CAR0: car 0 gets full lock with the handbrake (spin and
        // recovery check).
        if spin_car0.is_some_and(|(t, n)| (t..t + n).contains(&multi.ticks)) {
            controls[0] = Controls {
                throttle: 1.,
                steering: 1.,
                handbrake: true,
                ..Default::default()
            };
        }
        if let Some((car, _)) = retire_car.filter(|&(c, t)| c < cars && multi.ticks + 1 == t) {
            controls[car].throttle = f32::NAN;
        }
        for (i, driver) in drivers.iter().enumerate() {
            if let Driver::Ai(ai) = driver {
                let m = ai.telemetry;
                let now = (m.behaviour, m.overtake_state, m.recovery_mode, m.reverse);
                if now != behaviours[i] {
                    if std::env::var_os("GRID_TRACE_BEHAVIOUR").is_some() {
                        let v = multi.cars[i].velocity();
                        println!(
                            "behaviour tick={} car{i} {:?} state={} recovery={} reverse={} octant={} spun={} on_track={} obstruction={}/{} contact={} avoid_side={} eta={:.2} speed={:.2}",
                            multi.ticks,
                            now.0,
                            now.1,
                            now.2,
                            now.3,
                            m.octant,
                            m.spun,
                            m.on_track,
                            m.obstruction,
                            m.frontal,
                            m.contact,
                            m.avoid_side,
                            m.avoid_eta.min(99.),
                            (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
                        );
                    }
                    behaviours[i] = now;
                }
            }
        }
        if let Some((tick, impulse, count)) = crash_car0
            && multi.ticks == tick
        {
            crash(&mut multi.cars[0], impulse, count)?;
        }
        let mut twin = serial_twin.then(|| {
            let mut twin = multi.clone();
            twin.parallel = false;
            twin
        });
        if let Err(error) = multi.tick(&controls) {
            println!("failure tick={} error={error}", multi.ticks + 1);
            break;
        }
        if let Some(hash) = &mut body_hash {
            for &word in multi.bodies().iter().flatten() {
                *hash = (*hash ^ u64::from(word)).wrapping_mul(0x100_0000_01b3);
            }
        }
        if let Some(twin) = &mut twin {
            twin.tick(&controls)?;
            let words = |m: &MultiRuntime| -> Vec<u32> {
                let mut all: Vec<u32> = m.bodies().iter().flatten().copied().collect();
                for car in &m.cars {
                    all.extend(&car.state.car.owner.vehicle);
                    all.extend(car.state.car.owner.physical);
                    all.extend(&car.state.car.frame.body);
                }

                all.push(m.dynamic_props().map_or(0, |p| p.events.len()) as u32);
                all
            };
            if words(twin) != words(&multi) {
                return Err(format!("serial twin differs at tick {}", multi.ticks).into());
            }
            twin_checked.0 += 1;
            twin_checked.1 = twin_checked.1.max(multi.bodies().len());
        }
        if let Some((car, _, wheel)) = lose_wheel.filter(|l| l.1 == multi.ticks) {
            let lost = multi.force_wheel_loss(car, wheel)?;
            println!(
                "forced lose_wheel tick={} car={car} wheel={wheel} lost={lost}",
                multi.ticks
            );
        }
        if let Some((tick, out)) = &mut part_trace {
            use grid_tools::loose_parts::{PARTS, State};
            if multi.ticks == *tick {
                // Not the wipers (never loose) and not the parts a loose one takes off.
                for car in 0..multi.cars.len() {
                    let only = std::env::var("GRID_PART_ONLY").ok();
                    let wanted = |p: &str| only.as_ref().is_none_or(|o| o.split(',').any(|x| x == p));
                    for part in PARTS.iter().filter(|p| !p.starts_with("wiper") && wanted(p)) {
                        multi.force_part(car, part, State::Loose)?;
                    }
                }
            }
            for w in multi.dynamic_props().iter().flat_map(|p| &p.wheels).filter(|w| w.hinge.is_some()) {
                let (Some(part), Some(frame)) = (w.panel, w.frame(multi.bodies())) else { continue };
                let pose = multi.cars[w.car].pose();
                let axis = |k: usize| [pose[k * 4], pose[k * 4 + 1], pose[k * 4 + 2]];
                let dot = |a: [f32; 4], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
                // rel[r][c]: the part's axis r in car axes.
                let rel: [[f32; 3]; 3] = std::array::from_fn(|r| std::array::from_fn(|c| dot(frame[r], axis(c))));
                let cos = ((rel[0][0] + rel[1][1] + rel[2][2] - 1.) * 0.5).clamp(-1., 1.);
                let angle = cos.sim_acos().to_degrees();
                let v = [rel[1][2] - rel[2][1], rel[2][0] - rel[0][2], rel[0][1] - rel[1][0]];
                let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
                let from = [frame[3][0] - pose[12], frame[3][1] - pose[13], frame[3][2] - pose[14], 0.];
                let shift: [f32; 3] = std::array::from_fn(|c| {
                    dot(from, axis(c)) + (0..3).map(|k| w.local[k] * rel[k][c]).sum::<f32>() - w.local[c]
                });
                let v = v.map(|x| x / n * angle);
                std::io::Write::write_fmt(out, format_args!(
                    "{}\t{}\t{part}\t{:.2}\t{:.3}\t{:.3}\t{:.3}\t{:.4}\t{:.4}\t{:.4}\n",
                    multi.ticks, w.car, f32::from_bits(multi.cars[w.car].state.car.owner.vehicle[0x1648 / 4]),
                    v[0], v[1], v[2], shift[0], shift[1], shift[2],
                ))?;
            }
        }
        if let Some(out) = &mut heat_work {
            for car in &multi.cars {
                out.write_all(&car.state.car.owner.vehicle[0x1648 / 4].to_le_bytes())?;
                for w in car.wheel_work() {
                    let [across, along] = w.force;
                    for v in [w.load, across, along, w.slip[0], w.slip[1], w.brake, w.spin] {
                        out.write_all(&v.to_le_bytes())?;
                    }
                }
            }
        }
        if let Some(out) = &mut heat_trace
            && multi.ticks.is_multiple_of(25)
        {
            for (i, car) in multi.cars.iter().enumerate() {
                let Some(h) = car.heat() else { continue };
                write!(out, "{}\t{i}\t{:.1}", multi.ticks, f32::from_bits(car.state.car.owner.vehicle[0x1648 / 4]))?;
                for (k, w) in h.wheels.iter().enumerate() {
                    write!(out, "\t{:.1}\t{:.1}\t{:.1}\t{:.3}\t{:.3}", w.surface, w.bulk, w.disc, h.grip(k), h.brake(k))?;
                }
                writeln!(out)?;
            }
        }
        // GRID_HANG_CHECK=N: every N ticks, bodies asleep or parked without
        // support and held cars (MultiRuntime::unsupported, 120 ticks ahead).
        if let Some(every) = std::env::var("GRID_HANG_CHECK").ok().and_then(|v| v.parse::<u64>().ok())
            && every > 0
            && multi.ticks.is_multiple_of(every)
        {
            let bodies = multi.bodies().len();
            let asleep = (multi.bodies().iter())
                .filter(|b| b[0x400 / 4] == grid_world::contact_groups::ASLEEP)
                .count();
            let found = multi.unsupported(120)?;
            println!(
                "hang_check tick={} bodies={bodies} asleep={asleep} unsupported={}",
                multi.ticks,
                found.iter().filter(|u| !u.held).count()
            );
            for u in found {
                println!("hang tick={} {u:?}", multi.ticks);
            }
        }
        // GRID_SINK_TRACE=body:from:to: that body's pose, velocity and contacts each tick.
        if let Some((body, from, to)) = std::env::var("GRID_SINK_TRACE").ok().and_then(|v| {
            let p: Vec<u64> = v.split(':').filter_map(|x| x.parse().ok()).collect();
            (p.len() == 3).then(|| (p[0] as usize, p[1], p[2]))
        }) && (from..=to).contains(&multi.ticks)
            && let Some(b) = multi.bodies().get(body)
        {
            let f = |o: usize| f32::from_bits(b[o / 4]);
            let depth = multi
                .dynamic_props()
                .map(|p| p.road_depths(multi.cars[0].track(), multi.bodies()))
                .and_then(|d| d.into_iter().find(|d| d.body == body))
                .map_or(f32::NAN, |d| d.depth);
            let mut line = format!(
                "trace tick={} body={body} y={:.3} depth={depth:.3} v={:.2},{:.2},{:.2} up={:.2},{:.2},{:.2} state={:x}",
                multi.ticks, f(0x1c4), f(0x220), f(0x224), f(0x228), f(0x1e0), f(0x1e4), f(0x1e8), b[0x400 / 4]
            );
            if let Some(m) = multi.hull_pose(body) {
                line += &format!(" hull={m:?}");
            }
            for (a, o, n, p, pen, force, tokens) in multi.contacts_with(body) {
                line += &format!(
                    " | {a}-{} n={:.2},{:.2},{:.2} p={:.2},{:.2},{:.2} pen={pen:.3} f={force:.0} t={}",
                    o.map_or("s".into(), |o| o.to_string()),
                    n[0], n[1], n[2], p[0], p[1], p[2],
                    if o.is_none() {
                        multi.cars[0].track().shape_name(tokens[1].wrapping_sub(1)).unwrap_or("?").to_string()
                    } else {
                        format!("{}/{}", tokens[0], tokens[1])
                    }
                );
            }
            println!("{line}");
        }
        // GRID_HOLD_TRACE=body:from:to:every: what holds that body: it and every
        // body reached through contacts from it, with name, mass, sleep, speed,
        // joints and the solved contacts.
        if let Some((body, from, to, every)) = std::env::var("GRID_HOLD_TRACE").ok().and_then(|v| {
            let p: Vec<u64> = v.split(':').filter_map(|x| x.parse().ok()).collect();
            (p.len() == 4 && p[3] > 0).then(|| (p[0] as usize, p[1], p[2], p[3]))
        }) && (from..=to).contains(&multi.ticks)
            && (multi.ticks - from).is_multiple_of(every)
        {
            print!("{}", hold_report(&multi, body));
        }
        // GRID_SINK_CHECK=D: every tick, pieces whose hull bottom is more than
        // D m below the road (PropWorld::road_depths).
        if let Some(limit) = std::env::var("GRID_SINK_CHECK").ok().and_then(|v| v.parse::<f32>().ok())
            && let Some(props) = multi.dynamic_props()
        {
            let sunk: Vec<String> = (props.road_depths(multi.cars[0].track(), multi.bodies()).iter())
                .filter(|d| d.depth > limit)
                .map(|d| {
                    format!(
                        "{}:{:.3}{}@{:.2},{:.2},{:.2}",
                        d.body,
                        d.depth,
                        if d.asleep { "z" } else { "" },
                        d.centre[0],
                        d.centre[1],
                        d.centre[2]
                    )
                })
                .collect();
            if !sunk.is_empty() {
                println!("sink tick={} n={} {}", multi.ticks, sunk.len(), sunk.join(" "));
            }
        }
        // GRID_PANEL_CHECK=N: every N ticks, how each detached panel lies.
        if let Some(every) = std::env::var("GRID_PANEL_CHECK")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            && every > 0
            && multi.ticks.is_multiple_of(every)
        {
            for p in multi.panels() {
                println!(
                    "panel tick={} car={} part={} body={} asleep={} parked={} speed={:.3} spin={:.3} face={:.4} low={:.3} fourth={:.3} w={:.3?} size={:.3?}",
                    multi.ticks,
                    p.car,
                    p.part,
                    p.body,
                    p.asleep,
                    p.parked,
                    p.speed,
                    p.spin,
                    p.face,
                    p.low,
                    p.fourth,
                    p.angular,
                    p.size
                );
            }
        }
        if crash_car0.is_some() && multi.ticks.is_multiple_of(500) {
            report_damage(&multi.cars[0], multi.ticks);
        }
        car_contacts += multi.last_car_contacts;
        for &i in multi.newly_retired() {
            standings.retire(i, Out::Retired);
            println!(
                "retire tick={} car{i} reason={}",
                multi.ticks,
                multi.retirement(i).map_or("", |r| r.error.0)
            );
        }
        let pairs = multi.contact_pairs();
        if let Some(every) = hash_every {
            std::hash::Hash::hash(multi.bodies(), &mut world_hash);
            for car in &multi.cars {
                std::hash::Hash::hash(&car.state.car.owner.vehicle[..], &mut world_hash);
            }
            if multi.ticks % every.max(1) == 0 {
                let hash = std::hash::Hasher::finish(&world_hash);
                println!("world_hash tick={} bodies={} {hash:016x}", multi.ticks, multi.bodies().len());
            }
        }
        if let Some((t, whine)) = &mut engine_trace {
            let car = &multi.cars[0];
            let words = &car.state.car.owner.vehicle;
            let applied = grid_tools::engine_audio::Control::applied_throttle(words);
            let throttle = if car.wrecked() { 0. } else { applied };
            let c = grid_tools::engine_audio::Control::vehicle(words, throttle, true, 0);
            let voice = whine.frame(0.016, grid_tools::engine_audio_whine::Input::vehicle(words));
            writeln!(
                t,
                "{}	{}	{}	{}	{}	{:x}	{}",
                multi.ticks,
                c.normalized_rpm,
                c.throttle,
                c.gear,
                controls[0].throttle,
                grid_tools::engine_audio_whine::Voice::pack(voice),
                u8::from(words[0xe38 / 4] & 255 != 0)
            )?;
        }
        if let Some(t) = &mut prop_trace {
            let props = multi.cars[0].track().props();
            for (k, car) in multi.cars.iter().enumerate() {
                let v = car.velocity();
                let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                for (impact, contacted) in multi.contact_impacts(k) {
                    let grid_tools::source_vehicle::multi::Contacted::Prop(b) = contacted else {
                        continue;
                    };
                    let template = props.and_then(|p| p.boxes.get(b)).map_or("-", |p| p.template.as_str());
                    let [x, y, z] = impact.point;
                    let [nx, ny, nz] = impact.normal;
                    writeln!(
                        t,
                        "{}\t{k}\t{speed:.2}\t{b}\t{template}\t{x:.3}\t{y:.3}\t{z:.3}\t{nx:.3}\t{ny:.3}\t{nz:.3}\t{:.1}",
                        multi.ticks, impact.impact
                    )?;
                }
            }
        }
        if let Some((t, ranges)) = &mut field_extra {
            write!(t, "{}", multi.ticks)?;
            for car in &multi.cars {
                let words = &car.state.car.owner.vehicle;
                write!(t, "	")?;
                for &(o, n) in ranges.iter() {
                    for w in (o / 4..(o + n) / 4).map(|k| words.get(k).copied().unwrap_or(0)) {
                        for b in w.to_le_bytes() {
                            write!(t, "{b:02x}")?;
                        }
                    }
                }
            }
            writeln!(t)?;
        }
        if let Some(t) = &mut field_trace {
            write!(t, "{}", multi.ticks)?;
            for (i, (car, c)) in multi.cars.iter().zip(&controls).enumerate() {
                let p = car.pose();
                let v = car.velocity();
                let slot = |(gap, strict, id): (f32, bool, u32)| {
                    if id == u32::MAX {
                        format!("-{}", if gap < 1e30 { format!("g{gap:.1}") } else { String::new() })
                    } else {
                        format!("{id}{}g{gap:.1}", if strict { "s" } else { "" })
                    }
                };
                let behaviour = match &drivers[i] {
                    Driver::Ai(ai) if Some(i) != parked_car && field_detail => {
                        let m = &ai.telemetry;
                        // Body slip (degrees, velocity against the forward axis, pose
                        // row 2) and yaw rate, as FIRST_CORNER_LIVE §16 reads them
                        // from the original's capture.
                        let slip = (p[8] * v[2] - p[10] * v[0])
                            .sim_atan2(p[8] * v[0] + p[10] * v[2])
                            .to_degrees();
                        format!(
                            "{:?}/o{:.2}/e{:.2}/lt{:.1}/gt{:.1}/h{:.3}/c{}/arc{:.1}/L{}/R{}/b{slip:.1}/w{:.2}/g{}/a{}/s{}/f{}/d{}{}/k{:.4}/la{:.1}/u{:.2}",
                            m.behaviour,
                            m.offset,
                            m.line_error,
                            m.line_target,
                            m.governor_target.min(999.),
                            m.heading_error,
                            m.contact,
                            m.arc,
                            slot(m.alongside[0]),
                            slot(m.alongside[1]),
                            car.angular_velocity()[1],
                            car.gear(),
                            car.wheels_in_contact().iter().filter(|&&c| c).count(),
                            m.overtake_state,
                            u8::from(m.following),
                            u8::from(m.drift_fired),
                            m.drift_state,
                            m.curvature,
                            m.look_ahead,
                            p[5]
                        )
                    }
                    Driver::Ai(ai) if Some(i) != parked_car => {
                        format!("{:?}", ai.telemetry.behaviour)
                    }
                    _ => "-".into(),
                };
                write!(
                    t,
                    "\t{:.3}\t{:.3}\t{:.3}\t{:.3}\t{:.3}\t{:.3}\t{:.3}\t{behaviour}",
                    p[12],
                    p[13],
                    p[14],
                    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt(),
                    c.throttle,
                    c.brake,
                    c.steering
                )?;
            }
            writeln!(t, "\t{pairs:?}")?;
        }
        if let Some((t, listener, heights, table)) = &mut collision_trace {
            listener.tick(grid_tools::source_vehicle::DELTA);
            for (k, runtime) in multi.cars.iter().enumerate() {
                let impacts = multi.contact_impacts(k);
                let solved: Vec<_> = impacts.iter().map(|(x, _)| *x).collect();
                let car = grid_tools::collision_audio::Car::of(runtime, heights[k], k == 0, &solved);
                let speed = car.velocity.iter().map(|v| v * v).sum::<f32>().sqrt();
                let mut plays = Vec::new();
                if !impacts.is_empty() {
                    let contacts = grid_tools::collision_audio::contacts_of(runtime, &car, &impacts);
                    listener.contacts(k, &car, &contacts, &mut plays);
                }
                let airborne = grid_tools::collision_audio::airborne(runtime);
                listener.landing(k, &car, airborne, grid_tools::source_vehicle::DELTA, &mut || false, &mut plays);
                if k == 0 {
                    listener.displacement(&car, grid_tools::collision_audio::angular_velocity(runtime), &mut plays);
                }
                for p in plays {
                    writeln!(
                        t,
                        "{}\t{k}\tshot\t{}\t{:.2}\t{:.3}\t{}\t{}\t{speed:.2}",
                        multi.ticks,
                        p.variety,
                        p.volume_db,
                        p.pitch,
                        p.group,
                        impacts.len()
                    )?;
                }
                if let Some(v) = listener.scrape_frame(k, &car)
                    && v.volume_db > -48.
                {
                    writeln!(
                        t,
                        "{}\t{k}\tscrape\t{}\t{:.2}\t{:.3}\t{}\t{}\t{speed:.2}",
                        multi.ticks,
                        v.variety,
                        v.volume_db,
                        v.pitch,
                        v.group,
                        impacts.len()
                    )?;
                }
            }
            // The track props' sounds, after the cars' as in grid-app.
            if let Some(props) = multi.dynamic_props() {
                let mut plays = Vec::new();
                let clock = std::time::Instant::now();
                grid_tools::prop_audio::step(table, listener, props, multi.cars[0].track().props(), multi.bodies(), &mut plays);
                let own = plays.len();
                grid_tools::prop_audio::landings(table, listener, props, multi.bodies(), &mut plays);
                prop_sound_time += clock.elapsed();
                for (n, (k, p)) in plays.into_iter().enumerate() {
                    let kind = if n < own { "prop" } else { "land" };
                    writeln!(
                        t,
                        "{}\t{k}\t{kind}\t{}\t{:.2}\t{:.3}\t{}\t{}\t0.00",
                        multi.ticks,
                        p.variety,
                        p.volume_db,
                        p.pitch,
                        p.group,
                        props.hits.len()
                    )?;
                }
            }
        }
        if !pairs.is_empty() && std::env::var_os("GRID_TRACE_BEHAVIOUR").is_some() {
            println!("contact tick={} pairs={pairs:?}", multi.ticks);
        }
        for c in pairs {
            pair_contacts[c.0][c.1] += 1;
        }
        standings.update(
            &data.line,
            &positions_of(&multi),
            multi.ticks as f64 * f64::from(grid_tools::source_vehicle::DELTA),
            &timed_cars,
        );
        if let Some((settings, not_moving)) = &mut derby {
            // Every car here is AI: a stopped car is disqualified (0x630CF0).
            for (i, n) in not_moving.iter_mut().enumerate() {
                if standings.status(i) != Status::Racing {
                    continue;
                }
                let v = multi.cars[i].velocity();
                let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                if n.tick(settings, speed, f64::from(grid_tools::source_vehicle::DELTA))
                    && multi.cars[i].disqualify()
                {
                    standings.retire(i, Out::Disqualified);
                    let p = multi.cars[i].pose();
                    let behaviour = match &drivers[i] {
                        Driver::Ai(ai) => format!("{:?}", ai.telemetry.behaviour),
                        Driver::Pursuit(_) => "pursuit".into(),
                    };
                    println!(
                        "disqualified tick={} car{i} reason=not-moving pos=({:.1},{:.1},{:.1}) behaviour={behaviour} up_y={:.2}",
                        multi.ticks, p[12], p[13], p[14], p[5]
                    );
                }
            }
        }
        if let Some((settings, flags, entries, flag_boxes, race)) = &mut drift_event {
            for (i, car) in multi.cars.iter().enumerate() {
                let contacts: Vec<_> = multi
                    .contact_impacts(i)
                    .iter()
                    .map(|(x, other)| (x.impact, *other))
                    .collect();
                let (impact, touched) = grid_tools::drift::split_contacts(&contacts, flag_boxes);
                let touched = touched || multi.touched_post(i);
                if std::env::var_os("GRID_TRACE_DRIFT_CONTACTS").is_some() {
                    for (x, prop) in multi.contact_impacts(i) {
                        if x.impact > 100. {
                            println!(
                                "drift_contact tick={} car{i} impact={:.0} point={:?} normal={:?} prop={prop:?}",
                                multi.ticks, x.impact, x.point, x.normal
                            );
                        }
                    }
                }
                let sample = grid_tools::drift::Sample::of(
                    car,
                    standings.laps_covered(i) as f32,
                    standings.position(i).saturating_sub(1),
                    cars,
                    impact,
                );
                if touched {
                    entries[i].detector.touch_flag();
                }
                entries[i].update(settings, flags, &sample, grid_tools::source_vehicle::DELTA);
                if standings.status(i) == Status::Racing && standings.laps_covered(i) > 0. {
                    let barrier = multi.contact_impacts(i).iter().any(|(x, other)| {
                        !matches!(
                            other,
                            grid_tools::source_vehicle::multi::Contacted::Car(_)
                                | grid_tools::source_vehicle::multi::Contacted::Track
                        )
                            && x.impact > settings.collision_threshold
                            && x.normal[1].abs() < 0.7
                    });
                    quality[i].tick(
                        entries[i].detector.angle,
                        entries[i].detector.speed,
                        barrier,
                        multi.ticks,
                    );
                }
                if matches!(standings.status(i), Status::Finished | Status::Out(_)) {
                    let v = car.velocity();
                    let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                    entries[i].finish_race(
                        settings,
                        (true, speed, race_laps),
                        race,
                        characteristic(i, "virtual_performance"),
                    );
                }
                if let Driver::Ai(ai) = &drivers[i] {
                    let m = ai.telemetry;
                    let c = &mut drift_counts[i];
                    c.0 += u64::from(m.behaviour == grid_tools::ai_driver::Behaviour::Drift);
                    c.1 += u64::from(m.drift_mode);
                    c.2 += u64::from(m.drift_fired);
                    c.3 = c.3.max(m.slip.to_degrees());
                }
            }
        }
        // A car stopped by its retire drive is out: its removal request sets
        // the vehicle's race state 3 (0x4047E0), which 0x90E870 copies into
        // the race entry; clock and progress stop there [V]. Terminal
        // damage stops an AI car on the spot first (0x79C6E0); a pursuit
        // car has no retire drive and is out at once.
        for (i, (driver, car)) in drivers.iter().zip(&multi.cars).enumerate() {
            let removed = match driver {
                Driver::Ai(ai) => ai.removal_requested(),
                Driver::Pursuit(_) => car.wrecked(),
            };
            if !removed || standings.status(i) != Status::Racing {
                continue;
            }
            if car.disqualified() {
                // A final boundary (0x5EBC90): the AI stops through its
                // retire drive, the car-state byte +0xE3 being
                // "status != 7" (0x401080) [V].
                standings.retire(i, Out::Disqualified);
                println!("retire tick={} car{i} reason=disqualified", multi.ticks);
                continue;
            }
            standings.retire(i, Out::Wrecked);
            if let Some(wheel) = car.terminal_wheel() {
                // A lost wheel (status 4) names the wheel; the earlier wheel
                // damage terminal (status 3) keeps its line unchanged.
                if car.lost_wheel() {
                    println!(
                        "retire tick={} car{i} reason=lost-wheel wheel={wheel}",
                        multi.ticks
                    );
                } else {
                    println!("retire tick={} car{i} reason=terminal-damage", multi.ticks);
                }
            } else if car.engine_failed() {
                println!("retire tick={} car{i} reason=engine", multi.ticks);
            } else {
                println!("retire tick={} car{i} reason=ai-failure", multi.ticks);
            }
        }
        if multi.ticks.is_multiple_of(1500) {
            let order: Vec<usize> = standings.order();
            println!("standings tick={} order={order:?}", multi.ticks);
        }
        let v = multi.cars[0].velocity();
        let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        maximum_speed = maximum_speed.max(speed);
        if let (Some(t), Driver::Ai(ai)) = (&mut trace, &drivers[0]) {
            let c = controls[0];
            let m = ai.telemetry;
            writeln!(
                t,
                "{}\t{speed:.3}\t{:.3}\t{:.3}\t{:.3}\t{:.2}\t{:.2}\t{:.5}\t{:.4}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{:.3}\t{}\t{:?}",
                multi.ticks,
                c.throttle,
                c.brake,
                c.steering,
                m.arc,
                m.look_ahead,
                m.curvature,
                m.heading_error,
                m.line_distance,
                m.line_target,
                m.offset,
                m.line_error,
                m.slip,
                u8::from(multi.cars[0].reverse_gear()),
                m.behaviour
            )?;
            if drift {
                // Drift runs append: test fired, state, drift mode, drift
                // line, request grips rear/front, scorer total and display.
                let g = ai.request_grip();
                let s = drift_event.as_ref().map(|e| &e.2[0].scorer);
                writeln!(
                    t,
                    "#drift\t{}\t{}\t{}\t{}\t{}\t{:.2}\t{:.2}\t{:.0}\t{:.0}\t{:.0}\t{}\t{:.2}\t{:.2}",
                    multi.ticks,
                    u8::from(m.drift_fired),
                    m.drift_state,
                    u8::from(m.drift_mode),
                    u8::from(m.drift_line),
                    g[0],
                    g[2],
                    s.map_or(0., |s| s.total),
                    s.map_or(0., |s| s.display),
                    multi.impacts(0).iter().map(|x| x.impact).fold(0., f32::max),
                    drift_event.as_ref().map_or(0, |e| u8::from(e.2[0].detector.drifting)),
                    m.drift_room[0],
                    m.drift_room[1],
                )?;
            }
        }
        for (i, car) in multi.cars.iter().enumerate() {
            use grid_tools::lap_progress::Event;
            for event in &car.lap_events {
                // GRID_TRACE_LAPS=1: every lap-timing event per car.
                if trace_laps {
                    println!("lap_event car{i} tick={} {event:?}", multi.ticks);
                }
                if let Event::Finished(completed) = event {
                    laps[i].push(completed.seconds);
                    standings.line_crossing(
                        i,
                        completed.number,
                        multi.ticks as f64 * f64::from(grid_tools::source_vehicle::DELTA),
                    );
                }
            }
        }
        if let Some(flags) = &mut flags {
            let poses: Vec<_> = multi.cars.iter().map(|c| (c.pose(), c.velocity())).collect();
            let raised = flags.step(
                grid_tools::source_vehicle::DELTA,
                true,
                &data.line,
                &standings,
                &poses,
            );
            for flag in raised {
                println!(
                    "flag {} tick={} car={} position={:.1}",
                    flag.flag,
                    multi.ticks,
                    flag.car.map_or_else(|| "none".into(), |c| format!("car{c}")),
                    flag.position
                );
            }
        }
        if standings.over() {
            break;
        }
    }
    if !standings.over() {
        // Tick limit: end the race as the original's finalisation does
        // (no human car here, so stopped cars are retired).
        let speeds: Vec<f64> = multi
            .cars
            .iter()
            .map(|c| {
                let v = c.velocity();
                f64::from((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
            })
            .collect();
        standings.finalize(
            &speeds,
            multi.ticks as f64 * f64::from(grid_tools::source_vehicle::DELTA),
            &[],
        );
        println!("race finalized tick={} reason=tick-limit", multi.ticks);
    }
    if let Some((settings, _, entries, _, race)) = &mut drift_event {
        // The race end banks the rest (0x64D940); virtual rivals never
        // move, so they are estimated.
        for (i, entry) in entries.iter_mut().enumerate() {
            let (finished, speed) = match multi.cars.get(i) {
                Some(car) => {
                    let v = car.velocity();
                    (
                        matches!(standings.status(i), Status::Finished | Status::Out(_)),
                        (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt(),
                    )
                }
                None => (false, 0.),
            };
            entry.finish_race(
                settings,
                (finished, speed, race_laps),
                race,
                characteristic(i, "virtual_performance"),
            );
            let s = &entry.scorer;
            let (behaviour, mode, fired, slip) = drift_counts.get(i).copied().unwrap_or_default();
            if let Some(q) = quality.get(i) {
                println!(
                    "drift_quality car{i} laps_covered={:.3} spins={} barrier_hits={} stalled_s={:.1}",
                    standings.laps_covered(i),
                    q.spins,
                    q.hits,
                    q.stalled as f32 * grid_tools::source_vehicle::DELTA
                );
            }
            println!(
                "drift car{i} score={} estimated={} drifts={} longest={:.2} largest_angle={:.1} fastest_mph={:.1} best_combo={:.0} ai_drift_ticks={behaviour} drift_mode_ticks={mode} test_fired_ticks={fired} max_slip={slip:.1}",
                entry.score(),
                entry.estimated,
                s.ratings.iter().map(|r| r.count).sum::<i32>(),
                s.longest_drift,
                s.largest_angle,
                s.fastest_drift,
                s.best_combo,
            );
        }
        let mut race_order = standings.order();
        race_order.extend(multi.cars.len()..entries.len());
        let order = grid_tools::drift::classification(entries, &race_order);
        println!("drift_results order={order:?}");
    }
    // On stderr: the identity check hashes standard output.
    if let Some(hash) = body_hash {
        eprintln!("body_hash ticks={} bodies={} hash={hash:016x}", multi.ticks, multi.bodies().len());
    }
    if serial_twin {
        eprintln!(
            "serial_twin ticks={} max_bodies={} threads={}",
            twin_checked.0,
            twin_checked.1,
            grid_tools::parallel::threads()
        );
    }
    for (i, car) in multi.cars.iter().enumerate() {
        let lap = car.lap.as_ref().unwrap();
        let p = Runtime::pose(car);
        println!(
            "car{i} valid_laps={} attempts={} laps_covered={:.3} lap_times={:?} pos=({:.1},{:.1}) terminal={:?}",
            lap.valid_laps,
            lap.attempts,
            standings.laps_covered(i),
            laps[i],
            p[12],
            p[14],
            car.terminal_wheel()
        );
    }
    // Final per-car state digest (FNV-1a over vehicle and physical words) for
    // bit-identity checks.
    for (i, car) in multi.cars.iter().enumerate() {
        let owner = &car.state.car.owner;
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for &word in owner.vehicle.iter().chain(&owner.physical) {
            hash = (hash ^ u64::from(word)).wrapping_mul(0x100_0000_01b3);
        }
        let deformation = car
            .deformation_registration
            .as_ref()
            .map(|r| (r.bulk_calls, r.records));
        println!("state car{i} hash={hash:016x} deformation={deformation:?}");
    }
    for (i, row) in pair_contacts.iter().enumerate() {
        if row.iter().any(|&n| n > 0) {
            println!("contacts car{i} with {row:?}");
        }
    }
    for line in standings.classification(&names) {
        println!("classification {line}");
    }
    if let Some(props) = multi.dynamic_props() {
        for (car, wheel, start, now) in props.wheel_poses(multi.bodies()) {
            let moved: f32 = (0..3)
                .map(|j| (now[3][j] - start[3][j]).powi(2))
                .sum::<f32>()
                .sqrt();
            println!(
                "wheel_body car={car} wheel={wheel} at=({:.2},{:.2},{:.2}) moved={moved:.2}",
                now[3][0], now[3][1], now[3][2]
            );
        }
    }
    println!(
        "race ticks={} car_contacts={car_contacts} car0_max_speed={maximum_speed:.2}",
        multi.ticks
    );
    println!(
        "contact_pool peak={} ticks_grown={} islands_over_limit={}",
        multi.pool.peak, multi.pool.ticks_grown, multi.pool.islands_over_limit
    );
    if collision_trace.is_some() {
        println!("prop_sounds mean_us={:.3}", prop_sound_time.as_secs_f64() * 1e6 / multi.ticks.max(1) as f64);
    }
    if let Some(props) = multi.dynamic_props() {
        println!(
            "dynamic_props breaks={} pieces={} events={:?}",
            props.events.len(),
            props.pieces.len(),
            props.events
        );
    }
    Ok(())
}

/// Mutable component levels and effects of one car (MECHANICAL_DAMAGE.md).
fn report_damage(car: &Runtime, tick: u64) {
    let b = &car.state.car.owner.vehicle;
    let m = |o: usize| f32::from_bits(b[(0xcdf0 + o) / 4]);
    let v = car.velocity();
    println!(
        "damage tick={tick} speed={:.3} radiator={:.4} engine={:.4} gearbox={:.4} suspension={:?} wheels={:?} power={:.4} cutout={:.4} gearbox_effect={:.4}",
        (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt(),
        m(8),
        m(0xc),
        m(0x14),
        (0..4).map(|i| m(0x28 + 4 * i)).collect::<Vec<_>>(),
        (0..4).map(|i| m(0x18 + 4 * i)).collect::<Vec<_>>(),
        m(0x3a4),
        m(0x3b8),
        m(0x3c0)
    );
}

fn crash(car: &mut Runtime, impulse: f32, count: u32) -> Result<(), Box<dyn std::error::Error>> {
    let p = car.pose();
    let local = [0f32, 0.3, 2.2];
    let point = std::array::from_fn(|j| {
        if j == 3 {
            1.
        } else {
            p[12 + j] + local[0] * p[j] + local[1] * p[4 + j] + local[2] * p[8 + j]
        }
    });
    for _ in 0..count {
        let owner = &mut car.state.car.owner;
        let random = owner
            .damage_random_state
            .ok_or("crash needs the owned damage RNG")?;
        let out = grid_world::collision_damage::calculate(owner, point, impulse, false, random)?;
        *owner = out.state;
        owner.damage_random_state = Some(out.random_state);
        println!(
            "crash car0 applied={} rng={:08x}",
            out.applied, out.random_state
        );
    }
    report_damage(car, car.ticks);
    Ok(())
}

/// Seconds of closing speed the following reference car (GRID_REFERENCE_GAP)
/// looks ahead.
const REFERENCE_FORESIGHT: f64 = 4.;

/// GRID_HOLD_TRACE: `body` and every body reached through contacts from it.
fn hold_report(multi: &MultiRuntime, body: usize) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let mut seen = vec![body];
    let mut next = 0;
    while next < seen.len() && next < 60 {
        let i = seen[next];
        next += 1;
        let Some(b) = multi.bodies().get(i) else { continue };
        let f = |o: usize| f32::from_bits(b[o / 4]);
        let speed = (f(0x220).powi(2) + f(0x224).powi(2) + f(0x228).powi(2)).sqrt();
        let props = multi.dynamic_props();
        let name = props
            .and_then(|p| {
                let piece = p.pieces.iter().find(|q| q.body == i)?;
                let b = &p.catalog.breakables[piece.breakable];
                Some(format!("{}/{}", b.template, b.pieces[piece.spec].renderable))
            })
            .unwrap_or_else(|| if i < multi.cars.len() { "car".into() } else { "other".into() });
        let joints = props.map_or(0, |p| {
            p.joints.iter().filter(|j| !j.broken && (j.a == i || j.b == Some(i))).count()
        });
        let _ = write!(
            out,
            "hold tick={} body={i} {} mass={:.0} asleep={} v={speed:.3} at={:.2},{:.2},{:.2} up={:.2} joints={joints}",
            multi.ticks,
            name.replace(' ', "_"),
            f(0x3f0),
            b[0x400 / 4] == grid_world::contact_groups::ASLEEP,
            f(0x1c0),
            f(0x1c4),
            f(0x1c8),
            f(0x1e4),
        );
        for (a, o, n, p, pen, force, tokens) in multi.contacts_with(i) {
            let other = if a == i { o } else { Some(a) };
            let sign = if a == i { 1. } else { -1. };
            if let Some(o) = other
                && !seen.contains(&o)
            {
                seen.push(o);
            }
            let _ = write!(
                out,
                " | {} n={:.2},{:.2},{:.2} p={:.2},{:.2},{:.2} pen={pen:.3} f={force:.1}",
                other.map_or_else(
                    || format!("s:{}", multi.cars[0].track().shape_name(tokens[1].wrapping_sub(1)).unwrap_or("?")),
                    |o| o.to_string()
                ),
                sign * n[0],
                sign * n[1],
                sign * n[2],
                p[0],
                p[1],
                p[2],
            );
        }
        out.push('\n');
    }
    out
}

fn main() {
    let result = std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| run().map_err(|e| e.to_string()))
        .expect("race worker")
        .join()
        .expect("race worker panic");
    if grid_tools::perf::enabled() {
        eprintln!("{}", grid_tools::perf::report());
    }
    if let Err(error) = result {
        eprintln!("grid-opponent-race: {error}");
        std::process::exit(1);
    }
}

/// Drift quality counters of one car (see `quality` in `main`).
#[derive(Clone, Copy, Default)]
struct Quality {
    spins: u32,
    spinning: bool,
    hits: u32,
    last_hit: Option<u64>,
    stalled: u64,
}

impl Quality {
    fn tick(&mut self, angle: f32, speed: f32, barrier: bool, tick: u64) {
        if !self.spinning && angle > 90. {
            self.spinning = true;
            self.spins += 1;
        } else if self.spinning && angle < 45. {
            self.spinning = false;
        }
        if barrier {
            if self.last_hit.is_none_or(|t| tick > t + 100) {
                self.hits += 1;
            }
            self.last_hit = Some(tick);
        }
        if speed < 1. {
            self.stalled += 1;
        }
    }
}
