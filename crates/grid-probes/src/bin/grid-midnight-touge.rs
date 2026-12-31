//! Private headless Midnight Touge: an AI stands in for the player ahead of
//! one rival, with the civilian traffic, as grid-app races it (row 584's check
//! that a rival without brake_for_vehicle still finishes). One line per race:
//! finish times, contacts, cars lost.
//! `grid-midnight-touge ROOT CD01 BP01 ROUTE SUBROUTE FIRST_SEED SEEDS [PLAYER_THROTTLE]`,
//! with GRID_DEFORMATION_PARAMETERS=private DF01.
//! GRID_DUEL_CARS=911,911: the two cars (default sky,sky); GRID_DUEL_LEVEL: the
//! AI's difficulty; GRID_DUEL_LOSS=local/DIR: the last 25 s before every loss of
//! a car, one line a tick.
use grid_tools::{
    ai_driver::{AiData, AiDriver, Other, Parameters, RaceView, View},
    ai_pacing,
    car::Car,
    race::{Out, Standings, Status},
    route::Route,
    source_vehicle::{DELTA, multi::MultiRuntime},
    touge_traffic::{CARS, Fleet, MODEL, in_view},
};
use std::path::Path;

/// Longest race, seconds.
const LIMIT: f32 = 600.;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !(7..=8).contains(&args.len()) {
        return Err("usage: grid-midnight-touge ROOT CD01 BP01 ROUTE SUBROUTE FIRST_SEED SEEDS [PLAYER_THROTTLE]".into());
    }
    let root = Path::new(&args[0]);
    let read = |path: &str| grid_formats::game_fs::read(path);
    let table = read(&args[1])?;
    let events = grid_tools::body_impact_parameters::read(&read(&args[2])?)?;
    let deformation = match std::env::var("GRID_DEFORMATION_PARAMETERS") {
        Ok(path) => Some(grid_tools::deformation_parameters::read(&read(&path)?)?),
        Err(_) => None,
    };
    let route = Route::new(&args[3])?.with_subroute(args[4].parse()?)?;
    let (first, seeds): (u32, u32) = (args[5].parse()?, args[6].parse()?);
    let throttle: f32 = args.get(7).map_or(Ok(1.), |v| v.parse())?;

    let cars = std::env::var("GRID_DUEL_CARS").unwrap_or_else(|_| "sky,sky".into());
    let (first_car, second_car) = cars.split_once(',').ok_or("GRID_DUEL_CARS=A,B")?;
    let (racers, civilian) = ([Car::new(first_car)?, Car::new(second_car)?], Car::new(MODEL)?);
    let mut entries = vec![("slot_00", &racers[0]), ("slot_01", &racers[1])];
    entries.extend([("slot_00", &civilian); CARS]);
    let loaded = MultiRuntime::load_with_traffic(
        root, &route, &entries, CARS, &table, Some(events), deformation,
    )?;
    let own = [0, 1].map(|i| AiData::load_route(root, &route, &racers[i], Some("midnight_touge")));
    let [first_data, second_data] = own;
    let own = [first_data?, second_data?];
    let data = &own[0];
    let progress = grid_tools::lap_progress::load_route(root, &route)?.progress;
    let centre = |g: &grid_formats::progress::Gate| -> [f32; 3] {
        std::array::from_fn(|k| (g.left[k] + g.right[k]) * 0.5)
    };
    let ends = [centre(&progress.gates[0]), centre(progress.gates.last().ok_or("no gates")?)];
    let mut settings = ai_pacing::Settings::parse("catchup=touge")?;
    if let Ok(level) = std::env::var("GRID_DUEL_LEVEL") {
        settings.difficulty = level.parse()?;
    }
    let loss_folder = std::env::var("GRID_DUEL_LOSS").ok();
    if loss_folder.as_ref().is_some_and(|f| !Path::new(f).starts_with("local")) {
        return Err("GRID_DUEL_LOSS must stay under local/".into());
    }
    let positions = |m: &MultiRuntime| -> Vec<[f32; 3]> {
        m.cars[..2].iter().map(|c| c.pose()).map(|p| [p[12], p[13], p[14]]).collect()
    };
    for seed in first..first + seeds {
        let mut multi = loaded.clone();
        let mut fleet = Fleet::load(root, &route, &data.line, ends, settings.difficulty, seed)?;
        let at = positions(&multi);
        fleet.start(&mut multi, at[0], seed)?;
        let parameters = [
            Parameters::new(&own[0], settings.difficulty, |_| 1.)?,
            Parameters::new(&own[1], settings.difficulty, |_| 1.)?,
        ];
        let mut drivers: [AiDriver; 2] =
            std::array::from_fn(|i| AiDriver::new(parameters[i].clone(), 0x5eed + i as u32 + 1000 * seed));
        let mut trace: std::collections::VecDeque<String> = Default::default();
        let mut standings = Standings::new_run(&data.line, ends[0], ends[1], &at);
        if let Some(track) = grid_tools::race::track_line(root, &route, &progress)? {
            standings = standings.with_track(&data.line, &track, &at);
        }
        let mut field = ai_pacing::Field::new(
            ai_pacing::Data::load_for(root, &settings, "midnight_touge")?,
            settings.clone(), &data.line, 1, ends[0], &at, 0, vec![1.; 2], 0x5eed + 1000 * seed,
        )
        .with_progress(&data.line, &progress, &at);
        let mut lost: [Option<String>; 2] = [None, None];
        // Contact ticks and separate contacts (0.5 s apart): racers, traffic.
        let (mut ticks, mut hits, mut last) = ([0u32; 2], [0u32; 2], [-100f32; 2]);
        let mut time = 0.;
        while time < LIMIT && (0..2).any(|i| standings.status(i) == Status::Racing) {
            let racers: Vec<Other> =
                (0..2).map(|i| Other::of(i as u32 + 1, &multi.cars[i]).human(i == 0)).collect();
            let mut cars: Vec<ai_pacing::Car> = multi.cars[..2].iter().zip(&mut drivers).enumerate()
                .map(|(i, (c, driver))| {
                    let p = c.pose();
                    ai_pacing::Car {
                        position: [p[12], p[13], p[14]],
                        velocity: c.velocity(),
                        racing: standings.status(i) == Status::Racing,
                        finish: standings.finished(i),
                        damage: c.engine_damage(),
                        driver: Some(driver),
                    }
                })
                .collect();
            let outputs = field.tick(&data.line, &mut cars, DELTA);
            drop(cars);
            for (car, output) in multi.cars.iter_mut().zip(&outputs) {
                if let Some(o) = output {
                    o.apply(car);
                }
            }
            let pose = multi.cars[0].pose();
            let seen: Vec<bool> =
                multi.traffic().map(|i| in_view(&pose, &multi.cars[i].pose())).collect();
            let racing = standings.status(0) == Status::Racing;
            let civilian = fleet.tick(&mut multi, &racers, racing, |k| seen[k])?;
            let traffic = fleet.others(&multi);
            let mut controls = Vec::new();
            for (i, driver) in drivers.iter_mut().enumerate() {
                let others: Vec<Other> =
                    racers.iter().chain(&traffic).filter(|o| o.id != i as u32 + 1).copied().collect();
                driver.finished = standings.status(i) == Status::Finished;
                driver.race = RaceView {
                    place: standings.position(i).saturating_sub(1) as u32,
                    cars: 2,
                    progress: standings.laps_covered(i) as f32,
                };
                let view = View::of(&multi.cars[i], multi.obstruction(i));
                controls.push(driver.controls(&own[i], &view, &others, DELTA));
                let reverse = driver.reverse_request();
                multi.cars[i].set_ai_packet(reverse);
            }
            controls[0].throttle *= throttle;
            controls.extend(civilian);
            multi.tick(&controls)?;
            time += DELTA;
            // The trace ends with the first loss.
            if loss_folder.is_some() && lost.iter().all(Option::is_none) {
                trace.push_back(line(&multi, &drivers, &controls, time));
                if trace.len() > 1560 {
                    trace.pop_front();
                }
            }
            for (a, b) in multi.contact_pairs() {
                if a.min(b) < 2 {
                    let k = usize::from(a.max(b) >= 2);
                    ticks[k] += 1;
                    hits[k] += u32::from(time - last[k] > 0.5);
                    last[k] = time;
                }
            }
            standings.update(&data.line, &positions(&multi), f64::from(time), &[]);
            for (i, lost) in lost.iter_mut().enumerate() {
                if standings.status(i) != Status::Racing {
                    continue;
                }
                let why = if let Some(r) = multi.retirement(i) {
                    r.error.0.to_string()
                } else if multi.cars[i].terminal_wheel().is_some() {
                    "wheel".into()
                } else if drivers[i].removal_requested() {
                    "retired".into()
                } else {
                    continue;
                };
                standings.retire(i, Out::Wrecked);
                *lost = Some(format!("{why}@{time:.0}"));
            }
        }
        if let Some(folder) = loss_folder.as_ref().filter(|_| lost.iter().any(Option::is_some)) {
            std::fs::create_dir_all(folder)?;
            let name = format!("{folder}/{}-s{}-{first_car}-{second_car}-{seed}.tsv", args[3].replace('/', "_"), args[4]);
            std::fs::write(name, trace.make_contiguous().join("\n") + "\n")?;
        }
        let end = |i: usize| match (standings.finished(i), &lost[i]) {
            (Some(t), _) => format!("{t:.1}"),
            (_, Some(why)) => why.replace(' ', "_"),
            _ => format!("running:{:.2}", standings.laps_covered(i)),
        };
        println!(
            "{}\t{}\t{throttle}\t{seed}\t{}\t{}\t{}\t{}\t{}\t{}",
            args[3], args[4], end(0), end(1), hits[0], ticks[0], hits[1], ticks[1]
        );
    }
    Ok(())
}

/// One tick: the time, then per racer place, speed, direction, controls and what
/// its driver plans, then the civilian cars' places and the pairs in contact.
fn line(
    multi: &MultiRuntime,
    drivers: &[AiDriver; 2],
    controls: &[grid_tools::source_vehicle::Controls],
    time: f32,
) -> String {
    let mut out = format!("{time:.3}");
    for (i, driver) in drivers.iter().enumerate() {
        let (car, t, c) = (&multi.cars[i], &driver.telemetry, &controls[i]);
        let (p, v) = (car.pose(), car.velocity());
        out += &format!(
            "\t{:.2} {:.2} {:.2} {:.2} {:.3} {:.3} {:.2} {:.2} {:.2} {:.2} {:.2}\t{:?} o{:.2} e{:.2} lt{:.1} gt{:.1} h{:.3} c{:.4} arc{:.1} la{:.1} slip{:.2} spun{} on{} fr{} ct{} eta{:.1} rec{} rev{} mis{:?} gr{:?} w{} tw{:?} eng{:.2} dq{} mv{:.1}",
            p[12], p[13], p[14], v.iter().map(|x| x * x).sum::<f32>().sqrt(), p[8], p[10], p[5], car.angular_velocity()[1],
            c.throttle, c.brake, c.steering, t.behaviour, t.offset, t.line_error, t.line_target.min(999.), t.governor_target.min(999.),
            t.heading_error, t.curvature, t.arc, t.look_ahead, t.slip, u8::from(t.spun), u8::from(t.on_track), u8::from(t.frontal),
            t.contact, t.avoid_eta.min(99.), t.recovery_mode, u8::from(t.reverse), driver.mistake(), driver.request_grip(),
            car.wheels_in_contact().iter().filter(|&&w| w).count(), car.terminal_wheel(), car.engine_damage(),
            u8::from(car.disqualified()), multi.obstruction(i).iter().map(|x| x * x).sum::<f32>().sqrt(),
        );
    }
    for car in &multi.cars[2..] {
        let p = car.pose();
        out += &format!("\t{:.1} {:.1} {:.1}", p[12], p[13], p[14]);
    }
    out + &format!("\t{:?}", multi.contact_pairs())
}
