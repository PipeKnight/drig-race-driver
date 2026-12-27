//! Private headless Midnight Touge: an AI stands in for the player ahead of
//! one rival, with the civilian traffic, as grid-app races it (row 584's check
//! that a rival without brake_for_vehicle still finishes). One line per race:
//! finish times, contacts, cars lost.
//! `grid-midnight-touge ROOT CD01 BP01 ROUTE SUBROUTE FIRST_SEED SEEDS [PLAYER_THROTTLE]`,
//! with GRID_DEFORMATION_PARAMETERS=private DF01.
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

    let (racer, civilian) = (Car::new("sky")?, Car::new(MODEL)?);
    let mut entries = vec![("slot_00", &racer), ("slot_01", &racer)];
    entries.extend([("slot_00", &civilian); CARS]);
    let loaded = MultiRuntime::load_with_traffic(
        root, &route, &entries, CARS, &table, Some(events), deformation,
    )?;
    let data = AiData::load_route(root, &route, &racer, Some("midnight_touge"))?;
    let progress = grid_tools::lap_progress::load_route(root, &route)?.progress;
    let centre = |g: &grid_formats::progress::Gate| -> [f32; 3] {
        std::array::from_fn(|k| (g.left[k] + g.right[k]) * 0.5)
    };
    let ends = [centre(&progress.gates[0]), centre(progress.gates.last().ok_or("no gates")?)];
    let settings = ai_pacing::Settings::parse("catchup=touge")?;
    let positions = |m: &MultiRuntime| -> Vec<[f32; 3]> {
        m.cars[..2].iter().map(|c| c.pose()).map(|p| [p[12], p[13], p[14]]).collect()
    };
    for seed in first..first + seeds {
        let mut multi = loaded.clone();
        let mut fleet = Fleet::load(root, &route, &data.line, ends, settings.difficulty, seed)?;
        let at = positions(&multi);
        fleet.start(&mut multi, at[0], seed)?;
        let parameters = Parameters::new(&data, settings.difficulty, |_| 1.)?;
        let mut drivers: [AiDriver; 2] =
            std::array::from_fn(|i| AiDriver::new(parameters.clone(), 0x5eed + i as u32 + 1000 * seed));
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
                controls.push(driver.controls(&data, &view, &others, DELTA));
                let reverse = driver.reverse_request();
                multi.cars[i].set_ai_packet(reverse);
            }
            controls[0].throttle *= throttle;
            controls.extend(civilian);
            multi.tick(&controls)?;
            time += DELTA;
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
