//! Remote cars without a network (row 870): two worlds in one process, joined
//! by a simulated line. World 0 owns car 0, world 1 every other car. Each world
//! drives its own cars with the AI, sends their states to the other one and lets
//! its copies follow (grid_tools::remote_car). Both run the same ticks, so the
//! error of a copy is its distance from its owner's car at the same tick.
//!
//! usage: grid-remote-car ROOT CD01 BP01 [KEY=VALUE...]
//!   scene=alone    the cars pass through and ignore each other (default)
//!   scene=race     the cars race with contacts, from the grid
//!   scene=rear|side|hit   staged contacts, `every` ticks along the lap
//!   cars=2 ticks=5600 rate=20 delay=100 jitter=20 loss=5 seed=1 route=... models=...
//!   pedals=original|received   the copy's pedals: 0.75 and 0.01, or the owner's
//!   steering=assisted|direct   the copy's steering class
//!   shadow=0|1     the local AI keeps thinking about a copy it does not drive
//!   contact=plain|fresh|soft|turning   after a contact begins: nothing special; no pull until
//!                  a state from after it, then only such states; a quarter of the pull for 0.3 s; as fresh for place
//!                  and speed only
//!   masses=equal|online   online: the original's mass scales for the other cars of an online
//!                  race (0x9EE3E0): 0.5 behind or beside the own car, 2 ahead, 1 beyond
//!   silence=FIRST,TICKS   nothing arrives during these ticks; in staged contacts counted from the start of each
//!   gains=LINEAR,POSITION,HEIGHT,ANGULAR,ROTATION
//!   states=1       a message repeats the states sent before it
//!   line=100,20,5;burst=...   instead of delay, jitter and loss (grid_tools::net_line)
//!   settle=3       a correction up to this many metres is drawn as a slide, not a
//!                  jump; more numbers (3,8) report `copy` again for each of them
//!   gap=2.3 drift=2   scene=side: how far aside the other car starts, m, and how fast it comes, m/s
//!   detail=TICK    the staged touch at this tick, every tick of it
//!   share=0        without the rule that a push seen by one world only counts in the other too (grid_tools::contact_share)
//!   smooth=0       the copies' front wheels are drawn as simulated
//!   wait=5         so many ticks after it began there
//!   nervous=1      the drivers jerk the wheel and stab the brake now and then
//!   trace=local/FILE.tsv
//!   wheels=local/FILE.tsv   the drawn wheels of each car in its owner's world and of its copy
//! rate is per second, delay and jitter in ms (one way, ± jitter), loss in %.
//! `jerk` is the change of a movement from one tick to the next as drawn, in cm
//! (side, height, along) and degrees: `copy` of the copy, `own` of its owner's
//! car, which any car in the own world shows, `apart` of the distance of both.
use grid_tools::{
    ai_driver::{AiData, AiDriver, NORMAL_DIFFICULTY, Other, Parameters, View},
    car::Car,
    contact_share::{Contact, Push, Shared, WAIT},
    net_line::Line,
    remote_car::{AfterContact, Followed, Gains, Remote, State, clear_ghost, wheel_figures},
    route::Route,
    source_vehicle::{Controls, DELTA, multi::MultiRuntime},
};
use grid_world::rival_mass::{ONLINE, Rule};
use std::{collections::HashMap, io::Write, path::Path};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Options(HashMap<String, String>);

impl Options {
    fn get<T: std::str::FromStr>(&self, key: &str, default: T) -> Result<T> {
        match self.0.get(key) {
            Some(v) => v.parse().map_err(|_| format!("bad value of {key}: {v}").into()),
            None => Ok(default),
        }
    }
    fn list(&self, key: &str) -> Result<Option<Vec<f64>>> {
        let Some(v) = self.0.get(key) else {
            return Ok(None);
        };
        let numbers: std::result::Result<Vec<f64>, _> = v.split(',').map(str::parse).collect();
        Ok(Some(numbers.map_err(|_| format!("bad numbers in {key}: {v}"))?))
    }
}

/// The messages of one car: its line, those on their way (arrival, the owner's
/// times and states) and the states sent last, the newest first.
struct Way {
    line: Line,
    under_way: Vec<(f64, Vec<(f64, State)>)>,
    recent: Vec<(f64, State)>,
    /// What the contacts of the owner's world did to the copy there (`share=1`).
    told: Vec<(f64, Contact)>,
}

/// One machine: its world, its drivers and what it knows of the other cars.
#[derive(Clone)]
struct Side {
    world: MultiRuntime,
    drivers: Vec<AiDriver>,
    /// `nervous`: what disturbs the driver of each car.
    nerves: Vec<Option<Nerves>>,
    remotes: Vec<Remote>,
    /// `share=1`: the contact between the own car and the other one.
    shared: Shared,
    /// Time spent predicting and pulling copies.
    following: std::time::Duration,
}

/// A driver who overdoes it: every 0.5 to 2 s it turns the wheel by up to its
/// whole way or brakes hard, for 0.1 to 0.5 s.
#[derive(Clone)]
struct Nerves {
    random: u64,
    left: f32,
    steering: f32,
    brake: bool,
    quiet: bool,
}

impl Nerves {
    fn new(seed: u64) -> Self {
        Self { random: seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1, left: 2., steering: 0., brake: false, quiet: true }
    }

    fn random(&mut self) -> f32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random >> 40) as f32 / (1u64 << 24) as f32
    }

    fn disturb(&mut self, controls: &mut Controls) {
        self.left -= DELTA;
        if self.left <= 0. {
            self.quiet = !self.quiet;
            self.left = if self.quiet { 0.5 + 1.5 * self.random() } else { 0.1 + 0.4 * self.random() };
            self.brake = self.random() < 0.3;
            self.steering = 2. * self.random() - 1.;
        }
        if self.quiet {
            return;
        }
        if self.brake {
            (controls.throttle, controls.brake) = (0., 1.);
        } else {
            controls.steering = (controls.steering + self.steering).clamp(-1., 1.);
        }
    }
}

struct Rules {
    gains: Gains,
    original_pedals: bool,
    direct_steering: bool,
    shadow: bool,
    contact: AfterContact,
    /// A push that one game saw counts in both (`contact_share`).
    share: bool,
    /// The copies' front wheels are drawn as received, not carried on.
    smooth: bool,
    ignore_others: bool,
    online_masses: bool,
    /// The cars pass through each other for the whole run.
    ghosts: bool,
}

/// What happened to the copies of one side in a tick.
#[derive(Clone, Copy, Default)]
struct Note {
    pulled: f32,
    placed: Option<f32>,
    lost: bool,
}

impl Side {
    fn tick(&mut self, data: &AiData, owned: &dyn Fn(usize) -> bool, rules: &Rules) -> Result<(Vec<Controls>, Vec<Note>)> {
        let cars = self.world.cars.len();
        let now = self.world.ticks as f64 * f64::from(DELTA);
        let others: Vec<Other> =
            self.world.cars.iter().enumerate().map(|(i, c)| Other::of(i as u32 + 1, c)).collect();
        let mut controls = vec![Controls::default(); cars];
        let mut notes = vec![Note::default(); cars];
        for i in 0..cars {
            if self.world.retirement(i).is_some() {
                continue;
            }
            // Without a usable prediction the local AI drives the copy, as the
            // original hands it over (0x703490, vehicle interface +0x14).
            let begin = std::time::Instant::now();
            let target = if owned(i) { None } else { self.remotes[i].target(now, rules.contact) };
            notes[i].lost = !owned(i) && target.is_none();
            let mut driven = None;
            if target.is_none() || rules.shadow {
                let seen: Vec<Other> = others
                    .iter()
                    .enumerate()
                    .filter(|&(j, _)| j != i && !rules.ignore_others)
                    .map(|(_, o)| *o)
                    .collect();
                let view = View::of(&self.world.cars[i], self.world.obstruction(i));
                driven = Some(self.drivers[i].controls(data, &view, &seen, DELTA));
            }
            let Some(target) = target else {
                controls[i] = driven.unwrap_or_default();
                if let Some(nerves) = self.nerves[i].as_mut().filter(|_| owned(i)) {
                    nerves.disturb(&mut controls[i]);
                }
                self.world.cars[i].set_ai_packet(self.drivers[i].reverse_request());
                continue;
            };
            controls[i] = target.controls;
            if rules.original_pedals {
                controls[i].throttle = if target.controls.throttle > 0.1 { 0.75 } else { 0. };
                controls[i].brake = if target.controls.brake > 0. { 0.01 } else { 0. };
                controls[i].handbrake = false;
            }
            match self.remotes[i].follow(&mut self.world, i, &target, &rules.gains, rules.contact, DELTA)? {
                Followed::Pulled(by) => notes[i].pulled = by,
                Followed::Placed(from) => notes[i].placed = Some(from),
            }
            if !rules.shadow {
                self.following += begin.elapsed();
            }
            if rules.direct_steering {
                self.world.cars[i].set_ai_packet(false);
            }
        }
        if rules.share && cars == 2 && owned(0) != owned(1) {
            let own = usize::from(owned(1));
            let tick = self.world.ticks as u32;
            self.shared.settle(&mut self.world, own, 1 - own, tick)?;
        }
        // One world that owns both cars has no other game to agree with.
        let own: Vec<usize> = (0..cars).filter(|&i| owned(i)).collect();
        self.world.player = own.first().copied().unwrap_or(0);
        self.world.rival_mass = if rules.online_masses && own.len() == 1 { ONLINE } else { EQUAL };
        self.world.tick(&controls)?;
        let after = self.world.ticks as f64 * f64::from(DELTA);
        for i in (0..cars).filter(|&i| rules.smooth && !owned(i)) {
            self.remotes[i].show_steering(&mut self.world.cars[i], DELTA);
        }
        if cars == 2 {
            let own = usize::from(!owned(0));
            self.shared.note(&self.world, own, 1 - own, self.world.ticks as u32);
        }
        for (a, b) in self.world.contact_pairs() {
            for i in [a, b] {
                self.remotes[i].touch(after);
            }
        }
        if !rules.ghosts {
            for (i, note) in notes.iter().enumerate() {
                if note.placed.is_none() {
                    clear_ghost(&mut self.world, i)?;
                }
            }
        }
        Ok((controls, notes))
    }

    fn hash(&self) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for word in self.world.bodies().iter().flatten() {
            hash = (hash ^ u64::from(*word)).wrapping_mul(0x100_0000_01b3);
        }
        hash
    }
}

/// Every car with its own mass.
const EQUAL: Rule = Rule { behind: 1., ahead: 1., away: 1., ..ONLINE };

fn length(v: [f32; 3]) -> f32 {
    v.iter().map(|x| x * x).sum::<f32>().sqrt()
}

/// A copy against its owner's car at the same tick.
#[derive(Clone, Copy, Default)]
struct Miss {
    distance: f32,
    along: f32,
    across: f32,
    heading: f32,
    speed: f32,
}

fn miss(owner: &State, copy: &State) -> Miss {
    let apart: [f32; 3] = std::array::from_fn(|k| copy.pose[3][k] - owner.pose[3][k]);
    let dot = |r: usize| -> f32 { (0..3).map(|k| apart[k] * owner.pose[r][k]).sum() };
    let facing: f32 = (0..3).map(|k| copy.pose[2][k] * owner.pose[2][k]).sum();
    Miss {
        distance: length(apart),
        along: dot(2).abs(),
        across: dot(0).abs(),
        heading: facing.clamp(-1., 1.).acos().to_degrees(),
        speed: length(std::array::from_fn(|k| copy.linear[k] - owner.linear[k])),
    }
}

/// Median, 95 %, largest.
fn spread(values: &mut [f32]) -> [f32; 3] {
    if values.is_empty() {
        return [0.; 3];
    }
    values.sort_by(f32::total_cmp);
    let at = |share: f64| values[((values.len() - 1) as f64 * share).round() as usize];
    [at(0.5), at(0.95), at(1.)]
}

fn report(name: &str, misses: &[Miss]) {
    let part = |f: fn(&Miss) -> f32| {
        let [a, b, c] = spread(&mut misses.iter().map(f).collect::<Vec<_>>());
        format!("{a:.3}/{b:.3}/{c:.3}")
    };
    println!(
        "{name} n={} position={} along={} across={} heading={} speed={}",
        misses.len(),
        part(|m| m.distance),
        part(|m| m.along),
        part(|m| m.across),
        part(|m| m.heading),
        part(|m| m.speed),
    );
}

struct Net {
    rate: f64,
    states: usize,
    silence: Option<(u64, u64)>,
    next: f64,
    ways: Vec<Way>,
}

impl Net {
    /// Send what is due from the owners and deliver what has arrived.
    fn exchange(&mut self, sides: &mut [Side; 2], sent: &[State]) {
        let tick = sides[0].world.ticks;
        let now = tick as f64 * f64::from(DELTA);
        if sent.len() == 2 && tick.is_multiple_of(2) {
            for (way, side) in self.ways.iter_mut().zip(sides.iter()) {
                if let Some(contact) = side.shared.tell(tick as u32) {
                    way.told.extend(way.line.arrivals(now).map(|at| (at, contact)));
                }
            }
        }
        if now >= self.next {
            self.next = (self.next + 1. / self.rate).max(now - f64::from(DELTA));
            for (way, state) in self.ways.iter_mut().zip(sent) {
                way.recent.insert(0, (now, *state));
                way.recent.truncate(self.states);
                way.under_way.extend(way.line.arrivals(now).map(|at| (at, way.recent.clone())));
            }
        }
        if self.silence.is_some_and(|(first, ticks)| (first..first + ticks).contains(&tick)) {
            // What arrives now is lost.
            for way in &mut self.ways {
                way.under_way.retain(|p| p.0 > now);
                way.told.retain(|p| p.0 > now);
            }
            return;
        }
        for (i, way) in self.ways.iter_mut().enumerate() {
            let side = &mut sides[usize::from(i == 0)];
            way.told.retain(|&(arrival, contact)| {
                if arrival <= now + 1e-9 {
                    side.shared.hear(contact);
                }
                arrival > now + 1e-9
            });
            let history = &mut side.remotes[i].history;
            way.under_way.retain(|(arrival, states)| {
                if *arrival <= now + 1e-9 {
                    states.iter().for_each(|&(time, state)| history.add(time, state));
                }
                *arrival > now + 1e-9
            });
        }
    }
}

/// Tables of every tick.
struct Traces {
    cars: Option<std::io::BufWriter<std::fs::File>>,
    wheels: Option<std::io::BufWriter<std::fs::File>>,
}

/// Everything measured in a run of both sides.
#[derive(Default)]
struct Log {
    misses: Vec<Vec<Miss>>,
    pulls: Vec<f32>,
    placed: Vec<(u64, usize, f32)>,
    lost: usize,
    /// Per tick: the sides touched each other in world 0, in world 1.
    touches: Vec<[bool; 2]>,
    /// Per car and tick: the owner's car and its copy.
    seen: Vec<Vec<[State; 2]>>,
    /// Copies that went through another car, ticks.
    through: usize,
}

/// The copy as the game draws it: a place that its velocity does not explain is
/// reached in a slide (grid-app, `driving_state::Correction`, the same numbers).
#[derive(Default)]
struct Slide {
    offset: [f32; 3],
    rate: [f32; 3],
}

impl Slide {
    fn tick(&mut self, before: &State, now: &State, limit: f32) -> [f32; 3] {
        const OMEGA: f32 = 12.;
        let decay = (-OMEGA * DELTA).exp();
        let rest: [f32; 3] = std::array::from_fn(|k| now.pose[3][k] - before.pose[3][k] - now.linear[k] * DELTA);
        for k in 0..3 {
            let lead = self.rate[k] + OMEGA * self.offset[k];
            self.offset[k] = (self.offset[k] + lead * DELTA) * decay;
            self.rate[k] = (self.rate[k] - OMEGA * lead * DELTA) * decay;
        }
        let far = length(rest);
        if far > limit {
            *self = Self::default();
        } else if far >= 0.01 {
            (0..3).for_each(|k| self.offset[k] -= rest[k]);
        }
        std::array::from_fn(|k| now.pose[3][k] + self.offset[k])
    }
}

/// Changes from one tick to the next, of the copy against its owner's car, of
/// the copy and of the owner's car: side, height, along in cm, heading in
/// degrees.
fn jerks(seen: &[[State; 2]], settle: f32, first: usize) -> [Vec<[f32; 4]>; 3] {
    let drawn = [0, 1].map(|i: usize| -> Vec<[f32; 3]> {
        let mut slide = Slide::default();
        seen.iter().enumerate().map(|(n, s)| slide.tick(&seen[n.saturating_sub(1)][i], &s[i], settle)).collect()
    });
    let facing = |s: &State| s.pose[2][0].atan2(s.pose[2][2]);
    let turned = |a: f32| (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    let mut out = [Vec::new(), Vec::new(), Vec::new()];
    for n in first.max(2)..seen.len() {
        let axes = &seen[n][0].pose;
        let on_axes = |v: [f32; 3]| [0, 1, 2].map(|r| (0..3).map(|k| v[k] * axes[r][k]).sum::<f32>() * 100.);
        let second = |at: &dyn Fn(usize, usize) -> f32| -> [f32; 3] {
            std::array::from_fn(|k| at(n, k) - 2. * at(n - 1, k) + at(n - 2, k))
        };
        let places = [
            second(&|n, k| drawn[1][n][k] - drawn[0][n][k]),
            second(&|n, k| drawn[1][n][k]),
            second(&|n, k| drawn[0][n][k]),
        ];
        let step = |n: usize, i: usize| turned(facing(&seen[n][i]) - facing(&seen[n - 1][i]));
        let turn = |i: usize| (step(n, i) - step(n - 1, i)).to_degrees();
        for ((out, place), turn) in out.iter_mut().zip(places).zip([turn(1) - turn(0), turn(1), turn(0)]) {
            let [side, height, along] = on_axes(place);
            out.push([side, height, along, turn]);
        }
    }
    out
}

/// `apart`, `copy` and `own` for the first way of drawing, `copy` for the rest.
fn report_all_jerks(seen: &[Vec<[State; 2]>], settle: &[f32], first: usize) {
    for (n, &limit) in settle.iter().enumerate() {
        let mut found = [Vec::new(), Vec::new(), Vec::new()];
        for seen in seen {
            found.iter_mut().zip(jerks(seen, limit, first)).for_each(|(all, one)| all.extend(one));
        }
        if n == 0 {
            for (name, jerks) in ["apart", "copy", "own"].iter().zip(&found) {
                report_jerks(name, jerks);
            }
        } else {
            report_jerks(&format!("copy_{limit}"), &found[1]);
        }
    }
}

fn report_jerks(name: &str, jerks: &[[f32; 4]]) {
    let part = |k: usize| {
        let mut v: Vec<f32> = jerks.iter().map(|j| j[k].abs()).collect();
        v.sort_by(f32::total_cmp);
        let at = |share: f64| v.get((v.len().saturating_sub(1) as f64 * share).round() as usize).copied().unwrap_or(0.);
        format!("{:.2}/{:.2}/{:.2}/{:.2}", at(0.5), at(0.99), at(0.999), at(1.))
    };
    // Moments, not ticks: what comes within a quarter of a second is one.
    let moments = |limit: f32| {
        let mut last = usize::MAX;
        let mut count = 0;
        for (n, j) in jerks.iter().enumerate() {
            if length([j[0], j[1], j[2]]) >= limit {
                count += usize::from(last == usize::MAX || n - last > 15);
                last = n;
            }
        }
        count
    };
    println!(
        "jerk {name} side={} height={} along={} heading={} moments_of_1_2_5_10_30_100_cm={:?} minutes={:.2}",
        part(0), part(1), part(2), part(3),
        [1., 2., 5., 10., 30., 100.].map(moments),
        jerks.len() as f32 * DELTA / 60.
    );
}

/// How the two worlds differ in what the race display and the contacts say:
/// ticks in which they disagree about who is ahead, and contacts (begun more
/// than 0.3 s after the last one) that only one world has.
fn report_worlds(log: &Log, first: usize) {
    let ahead = |a: &State, b: &State| (0..3).map(|k| (b.pose[3][k] - a.pose[3][k]) * a.pose[2][k]).sum::<f32>();
    let (mut other_order, mut near, mut gap) = (0, 0, Vec::new());
    for n in first..log.touches.len() {
        // World 0 owns car 0, world 1 car 1.
        let [a, b] = [0, 1].map(|w: usize| ahead(&log.seen[0][n][w], &log.seen[1][n][1 - w]));
        if a.abs() < 40. && b.abs() < 40. {
            near += 1;
            other_order += usize::from(a.signum() != b.signum());
            gap.push((a - b).abs());
        }
    }
    let starts = |w: usize| -> Vec<usize> {
        let mut last = None::<usize>;
        let mut out = Vec::new();
        for (n, t) in log.touches.iter().enumerate().filter(|(_, t)| t[w]) {
            let _ = t;
            if last.is_none_or(|l| n - l > 19) {
                out.push(n);
            }
            last = Some(n);
        }
        out
    };
    let alone = |w: usize| {
        starts(w).iter().filter(|&&n| !log.touches[n.saturating_sub(19)..(n + 20).min(log.touches.len())].iter().any(|t| t[1 - w])).count()
    };
    let [a, b, c] = spread(&mut gap);
    println!(
        "worlds near_ticks={near} other_order_ticks={other_order} gap_differs_m={a:.2}/{b:.2}/{c:.2} contacts={:?} in_one_world_only={:?} through_ticks={}",
        [starts(0).len(), starts(1).len()], [alone(0), alone(1)], log.through
    );
}

#[allow(clippy::too_many_arguments)]
fn run_ticks(
    sides: &mut [Side; 2],
    net: &mut Net,
    data: &AiData,
    rules: &Rules,
    ticks: u64,
    trace: &mut Traces,
    own: &mut Vec<[State; 2]>,
) -> Result<Log> {
    let cars = sides[0].world.cars.len();
    let owner = |i: usize| usize::from(i != 0);
    let mut log = Log { misses: vec![Vec::new(); cars], seen: vec![Vec::new(); cars], ..Default::default() };
    for _ in 0..ticks {
        let [left, right] = sides;
        let (a, b) = std::thread::scope(|s| {
            let left = std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, || {
                left.tick(data, &|i| i == 0, rules).map_err(|e| e.to_string())
            });
            let right = std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, || {
                right.tick(data, &|i| i != 0, rules).map_err(|e| e.to_string())
            });
            (left.unwrap().join().unwrap(), right.unwrap().join().unwrap())
        });
        let done = [a?, b?];
        let sent: Vec<State> = (0..cars)
            .map(|i| State {
                direct: rules.direct_steering,
                ..State::of(&sides[owner(i)].world.cars[i], done[owner(i)].0[i])
            })
            .collect();
        own.push([sent[0], sent[1]]);
        let tick = sides[0].world.ticks;
        for i in 0..cars {
            let (copy, note) = (&sides[1 - owner(i)].world.cars[i], done[1 - owner(i)].1[i]);
            let shown = State::of(copy, Controls::default());
            let m = miss(&sent[i], &shown);
            log.misses[i].push(m);
            log.seen[i].push([sent[i], shown]);
            let world = &sides[1 - owner(i)].world;
            log.through += usize::from(!rules.ghosts && world.ghost(i) && world.overlaps_other_car(i)?);
            log.pulls.push(note.pulled);
            log.lost += usize::from(note.lost);
            if let Some(from) = note.placed {
                log.placed.push((tick, i, from));
            }
            if let Some(t) = &mut trace.wheels {
                for (s, side) in sides.iter().enumerate() {
                    write!(t, "{tick}\t{i}\t{}\t{:.5}", u8::from(s == owner(i)), done[s].0[i].steering)?;
                    for v in wheel_figures(&side.world.cars[i]) {
                        write!(t, "\t{v:.4}")?;
                    }
                    writeln!(t)?;
                }
            }
            if let Some(t) = &mut trace.cars {
                let p = sent[i].position();
                writeln!(
                    t,
                    "{tick}\t{i}\t{:.3}\t{:.3}\t{:.3}\t{:.2}\t{:.3}\t{:.3}\t{:.3}\t{:.2}\t{:.2}\t{:.3}\t{}\t{:.2}\t{:.2}\t{:.3}",
                    p[0], p[1], p[2], length(sent[i].linear), m.distance, m.along, m.across, m.heading, m.speed,
                    note.pulled, u8::from(note.placed.is_some()),
                    sent[i].controls.throttle, sent[i].controls.brake, sent[i].controls.steering
                )?;
            }
        }
        log.touches.push([0, 1].map(|s: usize| {
            sides[s].world.contact_pairs().iter().any(|&(a, b)| owner(a) != owner(b))
        }));
        net.exchange(sides, &sent);
    }
    Ok(log)
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 3 {
        return Err("usage: grid-remote-car ROOT CD01 BP01 [KEY=VALUE...]".into());
    }
    let mut options = Options(HashMap::new());
    for a in &args[3..] {
        let (k, v) = a.split_once('=').ok_or("options are KEY=VALUE")?;
        options.0.insert(k.into(), v.into());
    }
    let root = Path::new(&args[0]);
    let table = grid_formats::game_fs::read(&args[1])?;
    let events =
        Some(grid_tools::body_impact_parameters::read(&grid_formats::game_fs::read(&args[2])?)?);
    let scene: String = options.get("scene", "alone".into())?;
    let cars: usize = options.get("cars", 2)?;
    let ticks: u64 = options.get("ticks", 5600)?;
    let route = match options.0.get("route") {
        Some(r) => Route::new(r)?,
        None => Route::default(),
    };
    // One model for the whole field: the errors do not depend on a mixture.
    let model = match options.0.get("models") {
        Some(m) => Car::list(m)?.remove(0),
        None => Car::default(),
    };
    let names: Vec<String> = (0..cars).map(|i| format!("slot_{i:02}")).collect();
    let entries: Vec<(&str, &Car)> = names.iter().map(|n| (n.as_str(), &model)).collect();
    let mut world = MultiRuntime::load_deforming_on(root, &route, &entries, &table, events, None)?;
    let alone = scene == "alone";
    let staged = matches!(scene.as_str(), "rear" | "side" | "hit");
    if alone || staged {
        (0..cars).for_each(|i| world.set_ghost(i, true));
    }
    let data = AiData::load_route(root, &route, &model, None)?;
    let drivers = (0..cars)
        .map(|i| -> Result<AiDriver> { Ok(AiDriver::new(Parameters::new(&data, NORMAL_DIFFICULTY, |_| 1.)?, 0x5eed + i as u32)) })
        .collect::<Result<Vec<_>>>()?;
    let gains = match options.list("gains")?.as_deref() {
        Some(&[linear, position, height, angular, rotation]) => {
            let [linear, position, height, angular, rotation] =
                [linear, position, height, angular, rotation].map(|v| v as f32);
            Gains { linear, position, height, angular, rotation }
        }
        Some(_) => return Err("gains needs five numbers".into()),
        None => Gains::ORIGINAL,
    };
    let mut rules = Rules {
        gains,
        original_pedals: options.get("pedals", "original".to_string())? == "original",
        direct_steering: options.get("steering", "assisted".to_string())? == "direct",
        shadow: options.get("shadow", 1)? != 0,
        contact: match options.get("contact", "plain".to_string())?.as_str() {
            "plain" => AfterContact::Plain,
            "fresh" => AfterContact::Fresh,
            "soft" => AfterContact::Soft,
            "turning" => AfterContact::Turning,
            other => return Err(format!("contact={other}").into()),
        },
        share: options.get("share", 1)? != 0,
        smooth: options.get("smooth", 1)? != 0,
        ignore_others: alone || staged,
        online_masses: options.get("masses", "online".to_string())? == "online",
        ghosts: alone || staged,
    };
    let seed: u64 = options.get("seed", 1)?;
    let line: String = match options.0.get("line") {
        Some(line) => line.clone(),
        None => format!(
            "{},{},{}",
            options.get("delay", 100.)?, options.get("jitter", 20.)?, options.get("loss", 5.)?
        ),
    };
    let settle: Vec<f32> = options.list("settle")?.unwrap_or_else(|| vec![3.]).into_iter().map(|v| v as f32).collect();
    let nervous: u64 = options.get("nervous", 0)?;
    let mut net = Net {
        rate: options.get("rate", 20.)?,
        states: options.get("states", 1)?,
        silence: options.list("silence")?.map(|v| (v[0] as u64, v[1] as u64)),
        next: 0.,
        ways: (0..cars as u64)
            .map(|i| Ok(Way { line: Line::parse(&line, 64 * seed + i)?, under_way: Vec::new(), told: Vec::new(), recent: Vec::new() }))
            .collect::<Result<_>>()?,
    };
    let nerves = (0..cars as u64).map(|i| (nervous > 0).then(|| Nerves::new(64 * nervous + i + 1))).collect();
    let side = Side { world, drivers, nerves, remotes: vec![Remote::default(); cars], shared: Shared::waiting(options.get("wait", WAIT)?), following: Default::default() };
    let mut sides = [side.clone(), side];
    let file = |key: &str, columns: &str| -> Result<Option<std::io::BufWriter<std::fs::File>>> {
        let Some(path) = options.0.get(key) else {
            return Ok(None);
        };
        if !Path::new(path).starts_with("local") {
            return Err(format!("{key} must stay under local/").into());
        }
        let mut t = std::io::BufWriter::new(std::fs::File::create(path)?);
        writeln!(t, "{columns}")?;
        Ok(Some(t))
    };
    let mut trace = Traces {
        cars: file("trace", "tick\tcar\tx\ty\tz\tv\tdistance\talong\tacross\theading\tspeed\tpulled\tplaced\tthrottle\tbrake\tsteering")?,
        wheels: file("wheels", "tick\tcar\towned\tsteering\tangle\tspin0\tspin1\tspin2\tspin3\ttravel0\ttravel1\ttravel2\ttravel3")?,
    };
    if staged {
        // `side`: how far aside the other car starts, m, and how fast it comes, m/s.
        let side = [options.get("gap", 2.3)?, options.get("drift", 2.)?];
        return contacts(sides, net, &data, &mut rules, &scene, side, ticks, options.get("every", 400)?, options.get("detail", 0)?, &settle, trace);
    }
    let started = std::time::Instant::now();
    let mut log = run_ticks(&mut sides, &mut net, &data, &rules, ticks, &mut trace, &mut Vec::new())?;
    // The first second: nothing has arrived yet.
    let first = 62;
    let all: Vec<Miss> = log.misses.iter().flat_map(|m| m.iter().skip(first).copied()).collect();
    report("all", &all);
    for (i, m) in log.misses.iter().enumerate().take(4) {
        report(&format!("car{i}"), &m[first.min(m.len())..]);
    }
    if !alone {
        let apart: Vec<Miss> = apart_from_contact(&log);
        report("no_contact_within_3s", &apart);
    }
    report_all_jerks(&log.seen, &settle, first);
    if cars == 2 {
        report_worlds(&log, first);
    }
    let [a, b, c] = spread(&mut log.pulls);
    println!(
        "pull={a:.3}/{b:.3}/{c:.3} placed={:?} lost_ticks={} retired={:?} contact_ticks={:?} contained={}",
        log.placed.iter().take(12).collect::<Vec<_>>(),
        log.lost,
        sides.iter().map(|s| (0..cars).filter(|&i| s.world.retirement(i).is_some()).count()).collect::<Vec<_>>(),
        [0, 1].map(|s| log.touches.iter().filter(|t| t[s]).count()),
        sides.iter().any(|s| s.world.contained().is_some()),
    );
    println!(
        "hash={:016x},{:016x} valid_laps={:?} ms_per_tick={:.3} follow_us_per_tick={:.1}",
        sides[0].hash(),
        sides[1].hash(),
        [0, 1].map(|i: usize| sides[i].world.cars[i].lap.as_ref().map(|l| l.valid_laps)),
        started.elapsed().as_secs_f64() * 1000. / ticks as f64,
        sides[0].following.as_secs_f64() * 1e6 / ticks as f64
    );
    Ok(())
}

/// The misses of ticks at least 3 s after the last contact in either world.
fn apart_from_contact(log: &Log) -> Vec<Miss> {
    let mut since = 188;
    let mut kept = Vec::new();
    for (n, t) in log.touches.iter().enumerate() {
        since = if t[0] || t[1] { 0 } else { since + 1 };
        if since >= 188 && n >= 62 {
            kept.extend(log.misses.iter().map(|m| m[n]));
        }
    }
    kept
}

/// Staged contacts: the two cars drive the lap as ghosts; at points along it
/// both worlds get car 1 beside, behind or aimed at car 0, and the contact runs
/// for 6 s in a copy of the race.
#[allow(clippy::too_many_arguments)]
fn contacts(
    mut lap: [Side; 2],
    mut net: Net,
    data: &AiData,
    rules: &mut Rules,
    scene: &str,
    [gap, drift]: [f32; 2],
    ticks: u64,
    every: u64,
    detail: u64,
    settle: &[f32],
    mut trace: Traces,
) -> Result<()> {
    const AFTER: u64 = 375;
    let mut path: Vec<State> = Vec::new();
    let mut quiet = Traces { cars: None, wheels: None };
    let (mut hits, mut through) = (0, 0);
    let mut at = [Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    let (mut placed, mut placed_runs, mut retired, mut one_sided) = (0, 0, 0, 0);
    let mut pushes: Vec<[f32; 2]> = Vec::new();
    let mut seen: Vec<Vec<[State; 2]>> = Vec::new();
    // Speed change 0.5 and 1 s after the contact: by the contact itself in one
    // world, and the difference between an owner's own world and that one.
    let mut felt: [[Vec<f32>; 2]; 2] = Default::default();
    let mut share: [[Vec<f32>; 2]; 2] = Default::default();
    while lap[0].world.ticks < ticks {
        run_ticks(&mut lap, &mut net, data, rules, 1, &mut quiet, &mut Vec::new())?;
        let now = State::of(&lap[0].world.cars[0], Controls::default());
        path.push(now);
        let tick = lap[0].world.ticks;
        if tick < 600 || !tick.is_multiple_of(every) || length(now.linear) < 12. {
            continue;
        }
        // Car 0's pose `gap` metres earlier.
        let behind = |gap: f32| {
            path.iter()
                .rev()
                .find(|s| length(std::array::from_fn(|k| s.pose[3][k] - now.pose[3][k])) >= gap)
                .copied()
        };
        let quicker = |s: State, by: f32| {
            let v = length(now.linear) + by;
            State { linear: std::array::from_fn(|k| s.linear[k] / length(s.linear) * v), ..s }
        };
        let other = match scene {
            "rear" => quicker(behind(6.5).ok_or("no path yet")?, 5.),
            "side" => {
                // To the left and drifting into car 0.
                let mut s = now;
                for k in 0..3 {
                    s.pose[3][k] += gap * now.pose[0][k];
                    s.linear[k] -= drift * now.pose[0][k];
                }
                s
            }
            _ => {
                // From the left into the rear wheel: turned 20° in, 5 m/s across.
                let mut s = now;
                let (sin, cos) = 20f32.to_radians().sin_cos();
                let (x, z) = (now.pose[0], now.pose[2]);
                for k in 0..3 {
                    s.pose[3][k] += 3.4 * x[k] - 1.5 * z[k];
                    s.pose[2][k] = z[k] * cos - x[k] * sin;
                    s.pose[0][k] = x[k] * cos + z[k] * sin;
                    s.linear[k] -= 5. * x[k];
                }
                s
            }
        };
        let mut both = lap.clone();
        let mut line = Net {
            ways: net.ways.iter().map(|w| Way { line: w.line.clone(), under_way: Vec::new(), told: Vec::new(), recent: Vec::new() }).collect(),
            silence: net.silence.map(|(first, ticks)| (tick + first, ticks)),
            next: tick as f64 * f64::from(DELTA),
            ..net
        };
        let four = |v: [f32; 3]| [v[0], v[1], v[2], 0.];
        for side in &mut both {
            for (i, state) in [now, other].into_iter().enumerate() {
                let pose = std::array::from_fn(|k| state.pose[k / 4][k % 4]);
                side.world.set_moving_state(i, pose, four(state.linear), four(state.angular))?;
                side.world.set_ghost(i, false);
                // As if the cars had come here straight.
                side.remotes[i].history.clear();
                for back in [0.1f64, 0.05, 0.] {
                    let mut s = state;
                    for k in 0..3 {
                        s.pose[3][k] -= state.linear[k] * back as f32;
                    }
                    s.angular = [0.; 3];
                    side.remotes[i].history.add(tick as f64 * f64::from(DELTA) - back, s);
                }
            }
        }
        // The same contact in one world that owns both cars, and without contact.
        let mut right_pushes = [Push::default(); 2];
        let mut shared = |ghosts: bool| -> Result<Vec<[State; 2]>> {
            let mut side = both[0].clone();
            side.drivers[1] = both[1].drivers[1].clone();
            (0..2).for_each(|i| side.world.set_ghost(i, ghosts));
            rules.ghosts = ghosts;
            (0..AFTER)
                .map(|n| {
                    let (controls, _) = side.tick(data, &|_| true, rules)?;
                    if !ghosts && n < 47 {
                        right_pushes = side.shared.pushes();
                    }
                    Ok([0, 1].map(|i: usize| State::of(&side.world.cars[i], controls[i])))
                })
                .collect()
        };
        let (together, apart) = (shared(false)?, shared(true)?);
        rules.ghosts = false;
        let mut own: Vec<[State; 2]> = Vec::new();
        let log = run_ticks(&mut both, &mut line, data, rules, AFTER, &mut trace, &mut own)?;
        if tick == detail {
            // What the touch changes tick by tick, along the car's axes: in its
            // owner's game and in one common world.
            for i in 0..2 {
                for n in 0..48 {
                    let still = &apart[n][i];
                    let text = [&own[n][i], &together[n][i]].map(|s| {
                        let by: [f32; 3] = std::array::from_fn(|k| s.linear[k] - still.linear[k]);
                        let on = |r: usize| (0..3).map(|k| by[k] * still.pose[r][k]).sum::<f32>();
                        let p: f32 = (0..3).map(|k| (s.pose[3][k] - still.pose[3][k]) * still.pose[0][k]).sum();
                        format!(
                            "left {:+.2} up {:+.2} along {:+.2} turning {:+.2} steer {:+.2} brake {:.1} aside {p:+.2}",
                            on(0), on(1), on(2), s.angular[1] - still.angular[1], s.controls.steering, s.controls.brake
                        )
                    });
                    let touch = log.touches[n][i];
                    println!("detail car{i} {n:2} touch={} own: {} | one world: {}", u8::from(touch), text[0], text[1]);
                }
            }
        }
        rules.ghosts = true;
        through += log.through;
        seen.extend(log.seen.iter().cloned());
        let touched = [0, 1].map(|s| log.touches.iter().position(|t| t[s]));
        let Some(first) = touched.iter().flatten().min().copied() else {
            continue;
        };
        hits += 1;
        one_sided += usize::from(touched.contains(&None));
        for (slot, from, to) in [(0, 0, 32), (1, 32, 63), (2, 63, 125), (3, 125, 188), (4, 188, 313)] {
            for m in &log.misses {
                at[slot].extend(m.iter().skip(first + from).take(to - from).copied());
            }
        }
        for (n, after) in [31, 62].into_iter().enumerate() {
            let Some(at) = Some(first + after).filter(|&a| a < own.len()) else {
                continue;
            };
            for i in 0..2 {
                let push = |a: &[State; 2], b: &[State; 2]| -> f32 {
                    length(std::array::from_fn(|k| a[i].linear[k] - b[i].linear[k]))
                };
                felt[n][0].push(push(&together[at], &apart[at]));
                felt[n][1].push(push(&own[at], &together[at]));
                // The owner's push along the right one, as a share of it.
                let along = |a: &[State; 2]| -> f32 {
                    (0..3)
                        .map(|k| {
                            let still = apart[at][i].linear[k];
                            (a[i].linear[k] - still) * (together[at][i].linear[k] - still)
                        })
                        .sum()
                };
                if along(&together[at]) > 0.25 {
                    share[n][i].push(along(&own[at]) / along(&together[at]));
                }
            }
        }
        // What the owners feel, against no contact at all.
        let felt_now = [0, 1].map(|i: usize| {
            own.get(first + 31).zip(apart.get(first + 31)).map_or(0., |(a, b)| {
                length(std::array::from_fn(|k| a[i].linear[k] - b[i].linear[k]))
            })
        });
        placed += log.placed.len();
        placed_runs += usize::from(!log.placed.is_empty());
        retired += both.iter().map(|s| (0..2).filter(|&i| s.world.retirement(i).is_some()).count()).sum::<usize>();
        // The hardest knock by anything else than the other car (a wall, a kerb)
        // around it, with the touch or without: such a touch tells nothing.
        let bump = |i: usize| -> f32 {
            let knock = |run: &[[State; 2]], n: usize| {
                length(std::array::from_fn(|k| run[n][i].linear[k] - run[n - 1][i].linear[k]))
            };
            // Not the first ticks: a car put down across the road finds its grip.
            (4..(first + 32).min(own.len()))
                .map(|n| knock(&apart, n).max(if log.touches[n][i] { 0. } else { knock(&own, n) }))
                .fold(0., f32::max)
        };
        // Just after it, before the drivers have answered.
        let soon = |run: &[[State; 2]], i: usize| {
            run.get(first + 16).zip(apart.get(first + 16)).map_or(0., |(a, b)| {
                length(std::array::from_fn(|k| a[i].linear[k] - b[i].linear[k]))
            })
        };
        let right = [0, 1].map(|i: usize| {
            together.get(first + 31).zip(apart.get(first + 31)).map_or(0., |(a, b)| {
                length(std::array::from_fn(|k| a[i].linear[k] - b[i].linear[k]))
            })
        });
        let worst = |i: usize| log.misses[i].iter().map(|m| m.distance).fold(0., f32::max);
        pushes.push([worst(0), worst(1)]);
        println!(
            "contact tick={tick} v={:.1} first={touched:?} contact_ticks={:?} worst={:.2},{:.2} placed={} felt_ms={:.2},{:.2} right_ms={:.2},{:.2} pushed_told={:.2?},{:.2?} right_push={:.2},{:.2} soon={:.2},{:.2} right_soon={:.2},{:.2} given={:.2},{:.2} bumps={:.2},{:.2}",
            length(now.linear),
            [0, 1].map(|s| log.touches.iter().filter(|t| t[s]).count()),
            worst(0),
            worst(1),
            log.placed.len(),
            felt_now[0],
            felt_now[1],
            right[0],
            right[1],
            both[0].shared.last(),
            both[1].shared.last(),
            right_pushes[0].size(),
            right_pushes[1].size(),
            soon(&own, 0),
            soon(&own, 1),
            soon(&together, 0),
            soon(&together, 1),
            both[0].shared.given(),
            both[1].shared.given(),
            bump(0),
            bump(1)
        );
    }
    println!("{scene}: hits={hits} touched_in_one_world_only={one_sided} placed={placed} in {placed_runs} retired={retired} through_ticks={through}");
    report_all_jerks(&seen, settle, 2);
    for (name, misses) in ["0-0.5s", "0.5-1s", "1-2s", "2-3s", "3-5s"].iter().zip(&at) {
        report(name, misses);
    }
    let mut worst: Vec<f32> = pushes.iter().flatten().copied().collect();
    let [a, b, c] = spread(&mut worst);
    println!("worst per hit and car {a:.2}/{b:.2}/{c:.2}");
    for ((name, [push, wrong]), share) in ["0.5s", "1s"].iter().zip(&mut felt).zip(&mut share) {
        let ([a, b, c], [d, e, f]) = (spread(push), spread(wrong));
        println!("felt after {name}: push {a:.2}/{b:.2}/{c:.2} m/s, owner's own world off by {d:.2}/{e:.2}/{f:.2}");
        // Car 0 is the one that is hit, car 1 the one that hits.
        for (who, share) in ["hit car", "hitting car"].iter().zip(share) {
            share.sort_by(f32::total_cmp);
            let at = |s: f64| share.get(((share.len() as f64 - 1.) * s).round() as usize).copied().unwrap_or(f32::NAN);
            println!("felt share after {name}, {who}: {:.2}/{:.2}/{:.2} of the right push (10 %, median, 90 %), n={}", at(0.1), at(0.5), at(0.9), share.len());
        }
    }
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
        eprintln!("grid-remote-car: {error}");
        std::process::exit(1);
    }
}
