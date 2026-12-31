//! One of two programs that drive one race together over UDP (row 871,
//! docs/ONLINE_RACE_PLAN.md): the AI drives this side's car, the other car
//! follows the states that arrive. Without a window, in real time. Only
//! loopback addresses are taken: another machine is reached through a tunnel.
//!
//! usage: grid-net-race ROOT CD01 BP01 host=127.0.0.1:PORT|join=127.0.0.1:PORT [KEY=VALUE...]
//!   laps=1 route=... models=... seed=1
//!   rate=20 states=3   messages with the car per second, states in each
//!   contact=plain|fresh|soft   how the other car follows after a contact
//!   line=0,0,0     a worse line for what this side sends (grid_tools::net_line)
//!   limit=600 wait=300         longest race and longest wait for the other side, s
//!   trace=local/FILE.tsv       both cars after every tick, for tools/net_race_compare.py
use grid_tools::{
    ai_driver::{AiData, AiDriver, NORMAL_DIFFICULTY, Other, Parameters, View},
    car::Car,
    net_line::Line,
    net_link::{Link, Pace, Stage},
    net_message::{Event, STATES, Terms},
    net_session::{Side, Wire, checksum},
    remote_car::{AfterContact, Followed, Gains, Remote, State, clear_ghost},
    route::Route,
    source_vehicle::{Controls, DELTA, multi::MultiRuntime},
};
use std::{
    collections::{HashMap, VecDeque},
    io::Write,
    path::Path,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Options(HashMap<String, String>);

impl Options {
    fn take<T: std::str::FromStr>(&mut self, key: &str, default: T) -> Result<T> {
        match self.0.remove(key) {
            Some(v) => v.parse().map_err(|_| format!("bad value of {key}: {v}").into()),
            None => Ok(default),
        }
    }
}

/// One side's race.
struct Race {
    data: AiData,
    world: MultiRuntime,
    drivers: Vec<AiDriver>,
    own: usize,
    remote: Remote,
    after: AfterContact,
    placed: u32,
    lost: u32,
    touched: u32,
    /// Age of the newest state when it was needed, s.
    ages: Vec<f64>,
}

impl Race {
    /// One tick; what the own car was told to do.
    fn tick(&mut self) -> Result<State> {
        let now = self.world.ticks as f64 * f64::from(DELTA);
        let other = 1 - self.own;
        let seen: Vec<Other> =
            self.world.cars.iter().enumerate().map(|(i, c)| Other::of(i as u32 + 1, c)).collect();
        let mut controls = [Controls::default(); 2];
        let mut reverse = false;
        for i in 0..2 {
            if self.world.retirement(i).is_some() {
                continue;
            }
            // The AI follows the race for the other car too, so that it can
            // take over when nothing arrives.
            let view = View::of(&self.world.cars[i], self.world.obstruction(i));
            controls[i] = self.drivers[i].controls(&self.data, &view, &[seen[1 - i]], DELTA);
            let wish = self.drivers[i].reverse_request();
            self.world.cars[i].set_ai_packet(wish);
            if i == self.own {
                reverse = wish;
            }
        }
        let mut placed = false;
        if self.world.retirement(other).is_none() {
            if let Some(newest) = self.remote.history.newest() {
                self.ages.push(now - newest);
            }
            match self.remote.target(now, self.after) {
                Some(target) => {
                    controls[other] = target.controls;
                    if target.direct {
                        self.world.cars[other].set_ai_packet(target.reverse);
                    }
                    let followed =
                        self.remote.follow(&mut self.world, other, &target, &Gains::ORIGINAL, self.after, DELTA)?;
                    placed = matches!(followed, Followed::Placed(_));
                    self.placed += u32::from(placed);
                }
                None => self.lost += 1,
            }
        }
        self.world.tick(&controls)?;
        if !self.world.contact_pairs().is_empty() {
            self.touched += 1;
            self.remote.touch(self.world.ticks as f64 * f64::from(DELTA));
        }
        if !placed {
            clear_ghost(&mut self.world, other)?;
        }
        Ok(State { direct: true, reverse, ..State::of(&self.world.cars[self.own], controls[self.own]) })
    }

    /// The lap car `i` completed in the last tick.
    fn lap(&self, i: usize) -> Option<u32> {
        self.world.cars[i].lap_events.iter().find_map(|e| match e {
            grid_world::lap_timing::Event::Finished(done) => Some(done.number),
            _ => None,
        })
    }
}

/// Median, 95 %, largest, in ms.
fn spread(values: &mut [f64]) -> String {
    values.sort_by(f64::total_cmp);
    let at = |share: f64| values.get(((values.len().max(1) - 1) as f64 * share).round() as usize).map_or(0., |v| v * 1e3);
    format!("{:.1}/{:.1}/{:.1}", at(0.5), at(0.95), at(1.))
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 4 {
        return Err("usage: grid-net-race ROOT CD01 BP01 host=127.0.0.1:PORT|join=127.0.0.1:PORT [KEY=VALUE...]".into());
    }
    let mut options = Options(HashMap::new());
    for a in &args[3..] {
        let (k, v) = a.split_once('=').ok_or("options are KEY=VALUE")?;
        options.0.insert(k.into(), v.into());
    }
    let side = match (options.0.remove("host"), options.0.remove("join")) {
        (Some(here), None) => Side::parse(true, &here)?,
        (None, Some(there)) => Side::parse(false, &there)?,
        _ => return Err("either host= or join=".into()),
    };
    let own = usize::from(!side.is_host());
    let route = match options.0.remove("route") {
        Some(r) => Route::new(&r)?,
        None => Route::default(),
    };
    let model = match options.0.remove("models") {
        Some(m) => Car::list(&m)?.remove(0),
        None => Car::default(),
    };
    let laps: u8 = options.take("laps", 1)?;
    let seed: u32 = options.take("seed", 1)?;
    let rate: f64 = options.take("rate", 20.)?;
    let states: usize = options.take("states", 3)?;
    let (limit, wait): (f64, f64) = (options.take("limit", 600.)?, options.take("wait", 300.)?);
    if laps == 0 || !(1. ..=62.5).contains(&rate) || !(1..=STATES).contains(&states) {
        return Err("laps, rate or states out of range".into());
    }
    let after = match options.take("contact", "plain".to_string())?.as_str() {
        "plain" => AfterContact::Plain,
        "fresh" => AfterContact::Fresh,
        "soft" => AfterContact::Soft,
        "turning" => AfterContact::Turning,
        other => return Err(format!("contact={other}").into()),
    };
    let mut trace = match options.0.remove("trace") {
        Some(path) if Path::new(&path).starts_with("local") => {
            let mut t = std::io::BufWriter::new(std::fs::File::create(path)?);
            writeln!(t, "tick\tcar\towned\tx\ty\tz\tfx\tfy\tfz\tvx\tvy\tvz\ttouched")?;
            Some(t)
        }
        Some(_) => return Err("trace must stay under local/".into()),
        None => None,
    };
    let line = Line::parse(&options.take("line", "0,0,0".to_string())?, u64::from(2 * seed) + own as u64)?;
    let mut wire = Wire::open(side, line)?;
    if let Some(key) = options.0.keys().next() {
        return Err(format!("unknown option {key}").into());
    }

    let root = Path::new(&args[0]);
    let table = grid_formats::game_fs::read(&args[1])?;
    let parameters = grid_formats::game_fs::read(&args[2])?;
    let events = Some(grid_tools::body_impact_parameters::read(&parameters)?);
    let entries = [("slot_00", &model), ("slot_01", &model)];
    let mut world = MultiRuntime::load_deforming_on(root, &route, &entries, &table, events, None)?;
    world.player = own;
    world.rival_mass = grid_world::rival_mass::ONLINE;
    let data = AiData::load_route(root, &route, &model, None)?;
    let drivers = (0..2)
        .map(|i| -> Result<AiDriver> {
            Ok(AiDriver::new(Parameters::new(&data, NORMAL_DIFFICULTY, |_| 1.)?, 0x5eed + 16 * seed + i))
        })
        .collect::<Result<Vec<_>>>()?;
    let terms = Terms {
        program: env!("CARGO_PKG_VERSION").into(),
        route: route.path().into(),
        car: model.stem().into(),
        laps,
        files: checksum(root, &route, &model, &[&table, &parameters])?,
        damage: false,
        share: false,
        heat: Default::default(),
        aids: String::new(),
        name: String::new(),
        look: String::new(),
    };
    println!("side={own} system={} loaded files={:016x}", std::env::consts::OS, terms.files);
    let mut race = Race {
        data,
        world,
        drivers,
        own,
        remote: Remote::default(),
        after,
        placed: 0,
        lost: 0,
        touched: 0,
        ages: Vec::new(),
    };
    let mut link = if own == 0 {
        Link::host(terms)
    } else {
        let number = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
        Link::join(terms, number.subsec_nanos() ^ std::process::id())
    };
    link.set_loaded();

    let begin = Instant::now();
    let clock = || begin.elapsed().as_secs_f64();
    let mut met = false;
    let mut pace = Pace::default();
    let mut slow = false;
    let mut recent: VecDeque<(u32, State)> = VecDeque::new();
    let mut next = 0f64;
    let mut late = Vec::new();
    let mut spent = Vec::new();
    // Tick of the finish; as this side saw the other car cross; out of the race.
    let mut finish = [None::<u32>; 2];
    let mut crossed = None::<u32>;
    let mut out = [false; 2];
    let mut over = None::<f64>;
    let reason = loop {
        let now = clock();
        wire.receive(&mut link, now);
        link.update(now);
        for (tick, state) in std::mem::take(&mut link.states) {
            race.remote.history.add(f64::from(tick) * f64::from(DELTA), state);
        }
        for event in std::mem::take(&mut link.events) {
            match event {
                Event::Finished { seconds } => {
                    finish[1 - own] = Some((seconds / f64::from(DELTA)).round() as u32);
                }
                Event::Out(_) | Event::Left => out[1 - own] = true,
            }
        }
        if let Stage::Over(why) = link.stage() {
            return Err(format!("no race: {why}").into());
        }
        if !met && *link.stage() == Stage::Met {
            met = true;
            println!("met");
        }
        match link.race_time(now) {
            None if now > wait => return Err("no race: nobody answered".into()),
            None => {}
            Some(time) => {
                if time > 0. && link.silence(now) > 10. {
                    out[1 - own] = true;
                }
                // Behind, the race catches up a few ticks at a time and
                // listens in between.
                for _ in 0..4 {
                    let due = race.world.ticks as f64 * f64::from(DELTA);
                    if time < due {
                        break;
                    }
                    late.push(time - due);
                    let started = Instant::now();
                    let state = race.tick()?;
                    spent.push(started.elapsed().as_secs_f64());
                    let tick = race.world.ticks as u32;
                    if due >= next {
                        next = (next + 1. / rate).max(due - f64::from(DELTA));
                        recent.push_front((tick, state));
                        recent.truncate(states);
                        link.send_car(recent.iter().copied().collect());
                    }
                    for i in 0..2 {
                        if race.lap(i).is_some_and(|n| n >= u32::from(laps)) {
                            if i != own {
                                crossed = crossed.or(Some(tick));
                            } else if finish[own].is_none() && !out[own] {
                                finish[own] = Some(tick);
                                link.send_event(Event::Finished { seconds: f64::from(tick) * f64::from(DELTA) });
                            }
                        }
                    }
                    if !out[own] && race.world.retirement(own).is_some() {
                        out[own] = true;
                        link.send_event(Event::Out(grid_tools::race::Out::Retired));
                    }
                    if let Some(t) = &mut trace {
                        for i in 0..2 {
                            let s = State::of(&race.world.cars[i], Controls::default());
                            write!(t, "{tick}\t{i}\t{}", u8::from(i == own))?;
                            for v in s.position().iter().chain(&s.pose[2][..3]).chain(&s.linear) {
                                write!(t, "\t{v:.4}")?;
                            }
                            writeln!(t, "\t{}", u8::from(!race.world.contact_pairs().is_empty()))?;
                        }
                    }
                }
                if pace.too_slow(time - race.world.ticks as f64 * f64::from(DELTA), now) && over.is_none() {
                    slow = true;
                    out[own] = true;
                }
                let done = (0..2).all(|i| finish[i].is_some() || out[i]);
                if over.is_none() && (done || slow || time > limit) {
                    over = Some(now);
                    link.send_event(Event::Left);
                }
            }
        }
        wire.send(&mut link, now);
        // Stay until the other side has everything, and answer it meanwhile.
        if let Some(since) = over {
            if now - since > 2. && link.confirmed() {
                break if slow { "this computer is too slow for the race" } else { "complete" };
            }
            if now - since > 8. {
                break "the other side did not confirm the end";
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    if let Some(t) = &mut trace {
        t.flush()?;
    }

    let trip = link.clock.trip().unwrap_or_default().map(|t| t * 1e3);
    println!(
        "line trip_ms={:.1}/{:.1} (shortest/middle) state_age_ms={} sent={}/{} received={}/{} (messages/bytes)",
        trip[0], trip[1], spread(&mut race.ages), wire.sent[0], wire.sent[1], wire.received[0], wire.received[1]
    );
    println!(
        "pace ticks={} late_ms={} tick_ms={} placed={} ai_took_over={} touched={} hash={:016x}",
        race.world.ticks,
        spread(&mut late),
        spread(&mut spent),
        race.placed,
        race.lost,
        race.touched,
        race.world.bodies().iter().flatten().fold(0xcbf2_9ce4_8422_2325u64, |h, w| {
            (h ^ u64::from(*w)).wrapping_mul(0x100_0000_01b3)
        })
    );
    println!("here the other car crossed in tick {crossed:?}, its owner says {:?}", finish[1 - own]);
    let mut order: Vec<usize> = (0..2).collect();
    order.sort_by_key(|&i| (finish[i].unwrap_or(u32::MAX), i));
    let results: Vec<String> = order
        .iter()
        .map(|&i| match finish[i] {
            Some(tick) => format!("car{i} tick={tick} time={:.3}", f64::from(tick) * f64::from(DELTA)),
            None => format!("car{i} did not finish"),
        })
        .collect();
    println!("result {}", results.join(", "));
    println!("end: {reason}");
    Ok(())
}

fn main() {
    let result = std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(|| run().map_err(|e| e.to_string()))
        .expect("worker")
        .join()
        .expect("worker panic");
    if let Err(error) = result {
        eprintln!("grid-net-race: {error}");
        std::process::exit(1);
    }
}
