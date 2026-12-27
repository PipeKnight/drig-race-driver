//! Civilian traffic of a Midnight Touge: when cars enter, where, how fast,
//! and when they leave (docs/TOUGE.md "Traffic"). The original's manager is
//! the choreographer's object +0xAE4 [D]: set-up 0x4054F0, first cars
//! 0x406430, tick 0x408160, one group 0x4056B0, one car 0x401E40, horn
//! 0x4066B0.
//!
//! The manager only decides. The caller owns the cars: it places, hides and
//! drives them, and reports where they are. Progress is metres along the
//! route in the race's direction; traffic drives against it.

use grid_math::SimMath;
use crate::ai_driver::{AiData, AiDriver, Line, Other, Parameters, RaceView, View};
use crate::car::Car as Model;
use crate::route::Route;
use crate::series::Mt;
use crate::source_vehicle::{Controls, DELTA, multi::MultiRuntime};
use grid_formats::{ai::TougeTraffic, binxml};
use grid_world::Error;
use std::path::Path;

/// The civilian car's folder, and how many of them the original adds to a
/// Midnight Touge (0x663650, liveries 313 to 317 of the database).
pub const MODEL: &str = "tra";
pub const CARS: usize = 4;

/// Places on the route, metres in the race's direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Course {
    pub line_start: f32,
    pub line_end: f32,
    pub start: f32,
    pub finish: f32,
}

/// The number of equal parts the first cars are spread over (0x14).
const SLOTS: usize = 20;
/// Traffic never drives closer than this to the line's start (0xCAFBD8).
const LINE_MARGIN: f32 = 20.;

/// What the player's race allows this tick.
#[derive(Clone, Copy, Debug)]
pub struct Player {
    pub progress: f32,
    /// The race clock runs and the player has not finished.
    pub racing: bool,
}

/// One traffic car as the world has it.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub progress: f32,
    /// On the player's screen.
    pub visible: bool,
    /// The behaviour that sounds the horn is active (avoid or alongside).
    pub alarmed: bool,
}

/// What the driver of a car on the road has to follow (driver +0x3150).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orders {
    pub max_speed: f32,
    /// Past the end of its road and still in view: stop there.
    pub stop: bool,
    pub horn: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    /// Put the car on the road at rest, facing against the race.
    Enter { car: usize, progress: f32 },
    Leave { car: usize },
}

#[derive(Clone, Copy, Debug, Default)]
struct Car {
    on_road: bool,
    /// Too damaged to come back (AUTHORED; what the original does with a
    /// wrecked civilian car is not read).
    wrecked: bool,
    speed: f32,
    has_horn: bool,
    horn: f32,
    stop: bool,
}

#[derive(Clone)]
pub struct Traffic {
    rules: TougeTraffic,
    rng: Mt,
    cars: Vec<Car>,
    /// Behind this point a car leaves (+0x110).
    leave: f32,
    /// New cars enter here (+0x118).
    enter: f32,
    /// Past this point the player meets no new car (+0x120).
    last_entry: f32,
    group: usize,
    timer: f32,
}

impl Traffic {
    pub fn new(rules: TougeTraffic, cars: usize, course: Course, seed: u32) -> Self {
        let leave = (course.line_start + LINE_MARGIN).max(course.start - rules.cull_offset);
        let enter = (course.line_end - cars as f32 * rules.min_separation).min(course.finish);
        let mut traffic = Self {
            leave,
            enter,
            last_entry: course.finish - rules.min_distance_ahead,
            rng: Mt::new(seed),
            cars: vec![Car::default(); cars],
            group: 0,
            timer: 0.,
            rules,
        };
        traffic.arm();
        traffic
    }

    /// Next group and its wait (0x4053D0).
    fn arm(&mut self) {
        self.group = draw(&mut self.rng, &self.rules.race_placement);
        let [lo, hi] = self.rules.spawn_time;
        self.timer = self.rng.float(lo, hi);
    }

    fn free(&self, car: usize) -> bool {
        !self.cars[car].on_road && !self.cars[car].wrecked
    }

    /// Car `car` does not come back.
    pub fn wreck(&mut self, car: usize) {
        self.cars[car].wrecked = true;
    }

    pub fn on_road(&self, car: usize) -> bool {
        self.cars.get(car).is_some_and(|c| c.on_road)
    }

    /// The orders of a car on the road.
    pub fn orders(&self, car: usize) -> Option<Orders> {
        let c = self.cars.get(car).filter(|c| c.on_road)?;
        Some(Orders { max_speed: c.speed, stop: c.stop, horn: c.horn > 0. })
    }

    /// The cars that stand on the road when the race starts (0x406430).
    pub fn first_cars(&mut self, player: f32) -> Vec<Move> {
        self.cars.fill(Car::default());
        let wanted = draw(&mut self.rng, &self.rules.initial_placement).min(self.cars.len());
        let from = player + self.rules.min_distance_ahead;
        let road = self.enter - from;
        let mut moves = Vec::new();
        if road <= 0. {
            return moves;
        }
        let part = road / SLOTS as f32;
        let mut free: Vec<usize> = (0..SLOTS).collect();
        while moves.len() < wanted {
            let slot = free.remove(self.rng.range(0, free.len() as u32) as usize);
            let at = slot as f32 * part;
            let last = at + part - self.cars.len() as f32 * self.rules.min_separation;
            let at = if last > at { self.rng.float(at, last) } else { at };
            let speed = self.speed();
            let group = draw(&mut self.rng, &self.rules.race_placement).min(wanted - moves.len());
            let before = moves.len();
            self.group_at(from + at, speed, group, &mut moves);
            if moves.len() == before {
                // AUTHORED guard: an empty group would draw every slot.
                if free.is_empty() {
                    break;
                }
            }
        }
        moves
    }

    fn speed(&mut self) -> f32 {
        let [lo, hi] = self.rules.speed;
        self.rng.float(lo, hi)
    }

    /// Up to `count` hidden cars enter in a row (0x4056B0): each stands
    /// `min_separation` behind the one before it and may drive 1 m/s faster.
    fn group_at(&mut self, progress: f32, speed: f32, count: usize, moves: &mut Vec<Move>) {
        let hidden: Vec<usize> = (0..self.cars.len()).filter(|&i| self.free(i)).take(count).collect();
        for (k, car) in hidden.into_iter().enumerate() {
            let has_horn = self.rng.float(0., 1.) < self.rules.horn_chance;
            self.cars[car] = Car { on_road: true, speed: speed + k as f32, has_horn, ..Car::default() };
            moves.push(Move::Enter { car, progress: progress + k as f32 * self.rules.min_separation });
        }
    }

    /// One tick (0x408160). `seen[i]` is car i; hidden cars are not read.
    pub fn tick(&mut self, player: Player, seen: &[Seen], dt: f32) -> Vec<Move> {
        let mut moves = Vec::new();
        for (i, seen) in seen.iter().enumerate().take(self.cars.len()) {
            if !self.cars[i].on_road {
                continue;
            }
            let past = seen.progress < self.leave;
            if past && !seen.visible {
                if (seen.progress - player.progress).abs() > self.rules.min_distance_ahead {
                    self.cars[i] = Car::default();
                    moves.push(Move::Leave { car: i });
                    continue;
                }
            } else {
                self.cars[i].stop = past;
            }
            self.horn(i, seen.alarmed, dt);
        }
        if player.racing && player.progress < self.last_entry && self.group > 0 {
            if self.timer >= 0. {
                self.timer -= dt;
            } else if (0..self.cars.len()).filter(|&i| self.free(i)).count() >= self.group {
                let speed = self.speed();
                self.group_at(self.enter, speed, self.group, &mut moves);
                self.arm();
            }
        }
        moves
    }

    /// 0x4066B0: while alarmed the time is drawn again each tick, so the horn
    /// sounds on for a moment after the danger.
    fn horn(&mut self, car: usize, alarmed: bool, dt: f32) {
        if !self.cars[car].has_horn {
            return;
        }
        if alarmed {
            let [lo, hi] = self.rules.horn_time;
            self.cars[car].horn = self.rng.float(lo, hi);
        } else {
            self.cars[car].horn -= dt;
        }
    }
}

/// Whether the player sees a car at `other` from the car at `pose`: ahead,
/// within 60 degrees of its nose and 300 m. AUTHORED: the original asks
/// whether the car was drawn (0x98D620); a rule on the two poses gives the
/// same race again when a Flashback replays its ticks.
pub fn in_view(pose: &[f32; 16], other: &[f32; 16]) -> bool {
    let to = [other[12] - pose[12], other[14] - pose[14]];
    let distance = to[0].sim_hypot(to[1]);
    let ahead = to[0] * pose[8] + to[1] * pose[10];
    distance < 300. && ahead > 0.5 * distance * pose[8].sim_hypot(pose[10])
}

/// The civilian cars of one race: the manager, a driver for each car and the
/// lines they need. The cars are the last ones of the shared world
/// ([`MultiRuntime::traffic`]).
#[derive(Clone)]
pub struct Fleet {
    pub manager: Traffic,
    pub drivers: Vec<AiDriver>,
    ai: AiData,
    /// The race's own line: progress is measured on it.
    race: Line,
    course: Course,
    rules: TougeTraffic,
}

impl Fleet {
    /// The traffic of a Midnight Touge on `route`. `race` is the racers' AI
    /// line; `start` and `finish` lie on the start and finish line.
    pub fn load(
        root: &Path,
        route: &Route,
        race: &Line,
        [start, finish]: [[f32; 3]; 2],
        difficulty: f32,
        seed: u32,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let bytes = grid_formats::game_fs::read(root.join("ai/ai_choreographer.xml"))?;
        let rules = grid_formats::ai::choreographer(&binxml::read(&bytes)?, "midnight_touge")?
            .traffic
            .ok_or("no touge_traffic in ai_choreographer.xml")?;
        let vehicle = Model::new(MODEL)?.vehicle(root)?;
        // 0x407680 gives the traffic type the AI track against the race's.
        let against = if route.ai_track() == "reverse" { "default" } else { "reverse" };
        let ai = AiData::load_named(
            root,
            route.path(),
            against,
            (&vehicle.ai_config, &vehicle.ai_track),
            &vehicle.ai_statistics,
            Some("touge_traffic"),
        )?;
        let parameters = Parameters::new(&ai, difficulty, |_| 1.)?;
        let course = Course {
            line_start: 0.,
            line_end: race.length,
            start: race.arc(start),
            finish: race.arc(finish),
        };
        Ok(Self {
            manager: Traffic::new(rules.clone(), CARS, course, seed),
            drivers: (0..CARS as u32).map(|i| AiDriver::new(parameters.clone(), seed ^ (i + 1))).collect(),
            ai,
            race: race.clone(),
            course,
            rules,
        })
    }

    /// A new race: the first cars go on the road ahead of the player.
    pub fn start(&mut self, multi: &mut MultiRuntime, player: [f32; 3], seed: u32) -> Result<(), Error> {
        self.manager = Traffic::new(self.rules.clone(), CARS, self.course, seed);
        for i in multi.traffic() {
            if !multi.hidden(i) {
                multi.leave(i)?;
            }
        }
        let moves = self.manager.first_cars(self.race.arc(player));
        self.carry_out(multi, &moves)
    }

    fn carry_out(&mut self, multi: &mut MultiRuntime, moves: &[Move]) -> Result<(), Error> {
        let first = multi.traffic().start;
        for m in moves {
            match *m {
                Move::Enter { car, progress } => {
                    // AUTHORED: the original sets the car on the route's middle;
                    // the port sets it into its lane at once.
                    let lane = self.ai.traffic_line();
                    let at = lane.arc(self.race.point(progress));
                    self.drivers[car].reset();
                    multi.enter(first + car, lane.point(at), lane.direction(at))?;
                }
                // Held where it failed: the race goes on around it.
                Move::Leave { car } if multi.retirement(first + car).is_some() => self.manager.wreck(car),
                Move::Leave { car } => {
                    if multi.cars[first + car].terminal_wheel().is_some() {
                        self.manager.wreck(car);
                    }
                    multi.leave(first + car)?;
                }
            }
        }
        Ok(())
    }

    /// The civilian cars on the road as the racers' AI sees them.
    pub fn others(&self, multi: &MultiRuntime) -> Vec<Other> {
        multi
            .traffic()
            .filter(|&i| !multi.hidden(i))
            .map(|i| Other::of(i as u32 + 1, &multi.cars[i]).traffic())
            .collect()
    }

    /// One tick before the world's: cars come and go, and every civilian car
    /// gets its controls (in car order; a car off the road idles). `racers`
    /// are the race cars, the player's first; `visible` tells whether the
    /// player sees civilian car k.
    pub fn tick(
        &mut self,
        multi: &mut MultiRuntime,
        racers: &[Other],
        racing: bool,
        visible: impl Fn(usize) -> bool,
    ) -> Result<Vec<Controls>, Error> {
        let cars = multi.traffic();
        let seen: Vec<Seen> = cars
            .clone()
            .enumerate()
            .map(|(k, i)| {
                let p = multi.cars[i].pose();
                let on_road = !multi.hidden(i);
                Seen {
                    progress: if on_road { self.race.arc([p[12], p[13], p[14]]) } else { 0. },
                    visible: on_road && visible(k),
                    alarmed: on_road && self.drivers[k].alarmed(),
                }
            })
            .collect();
        let player = racers.first().ok_or(Error("traffic without a race car"))?;
        let player = Player { progress: self.race.arc(player.position), racing };
        let moves = self.manager.tick(player, &seen, DELTA);
        self.carry_out(multi, &moves)?;
        let traffic = self.others(multi);
        let mut controls = Vec::with_capacity(cars.len());
        for (k, i) in cars.enumerate() {
            let Some(orders) = self.manager.orders(k) else {
                controls.push(Controls::default());
                continue;
            };
            let id = i as u32 + 1;
            let others: Vec<Other> =
                racers.iter().chain(&traffic).filter(|o| o.id != id).copied().collect();
            let view = View::of(&multi.cars[i], multi.obstruction(i));
            let driver = &mut self.drivers[k];
            driver.orders = Some(orders);
            driver.race = RaceView { cars: racers.len() as u32, ..RaceView::default() };
            controls.push(driver.controls(&self.ai, &view, &others, DELTA));
            let reverse = driver.reverse_request();
            multi.cars[i].set_ai_packet(reverse);
        }
        Ok(controls)
    }
}

/// A number of cars from a table of chances (0x405370); 0 past its end.
fn draw(rng: &mut Mt, table: &[(u32, f32)]) -> usize {
    let u = rng.float(0., 1.);
    let mut sum = 0.;
    table
        .iter()
        .find(|&&(_, chance)| {
            sum += chance;
            u < sum
        })
        .map_or(0, |&(cars, _)| cars as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1. / 60.;
    const COURSE: Course = Course { line_start: 0., line_end: 5200., start: 150., finish: 5000. };

    /// The shipped `midnight_touge` rules.
    fn rules() -> TougeTraffic {
        TougeTraffic {
            min_distance_ahead: 300.,
            speed: [13., 26.],
            cull_offset: 100.,
            min_separation: 5.,
            spawn_time: [20., 90.],
            horn_chance: 0.7,
            horn_time: [0.5, 5.],
            initial_placement: vec![(0, 0.1), (1, 0.3), (2, 0.3), (3, 0.2), (4, 0.1)],
            race_placement: vec![(1, 0.7), (2, 0.3)],
        }
    }

    const FAR: Seen = Seen { progress: 3000., visible: false, alarmed: false };

    #[test]
    fn the_first_cars_stand_ahead_of_the_player_and_apart() {
        let mut counts = [0; 5];
        for seed in 0..2000 {
            let mut t = Traffic::new(rules(), 4, COURSE, seed);
            let moves = t.first_cars(COURSE.start);
            counts[moves.len()] += 1;
            let mut at: Vec<f32> = moves
                .iter()
                .map(|m| match m {
                    Move::Enter { progress, .. } => *progress,
                    Move::Leave { .. } => panic!("nothing leaves at the start"),
                })
                .collect();
            at.sort_by(f32::total_cmp);
            assert!(at.iter().all(|&p| (450. ..=COURSE.finish).contains(&p)), "{at:?}");
            assert!(at.windows(2).all(|w| w[1] - w[0] > 4.9), "{at:?}");
        }
        // Chances .1/.3/.3/.2/.1.
        for (count, chance) in counts.iter().zip([0.1, 0.3, 0.3, 0.2, 0.1]) {
            assert!((*count as f32 / 2000. - chance).abs() < 0.04, "{counts:?}");
        }
    }

    #[test]
    fn a_group_enters_at_the_finish_after_its_wait_and_only_while_racing() {
        let mut t = Traffic::new(rules(), 4, COURSE, 7);
        let wait = t.timer;
        let mut player = Player { progress: 200., racing: false };
        for _ in 0..60 * 100 {
            assert!(t.tick(player, &[FAR; 4], DT).is_empty(), "no entry before GO");
        }
        assert_eq!(t.timer, wait);
        player.racing = true;
        let mut ticks = 0;
        let moves = loop {
            let moves = t.tick(player, &[FAR; 4], DT);
            ticks += 1;
            if !moves.is_empty() {
                break moves;
            }
        };
        assert!((ticks as f32 * DT - wait).abs() < 0.2);
        assert!(matches!(moves[0], Move::Enter { car: 0, progress } if progress == COURSE.finish));
        let speed = t.orders(0).unwrap().max_speed;
        assert!((13. ..=26.).contains(&speed));
        // Near the finish nothing new enters.
        let mut t = Traffic::new(rules(), 4, COURSE, 7);
        player.progress = COURSE.finish - 299.;
        assert!((0..60 * 200).all(|_| t.tick(player, &[FAR; 4], DT).is_empty()));
    }

    #[test]
    fn a_car_at_the_end_of_its_road_stops_in_view_and_leaves_out_of_view() {
        let mut t = Traffic::new(rules(), 1, COURSE, 1);
        t.group_at(1000., 20., 1, &mut Vec::new());
        let player = |progress| Player { progress, racing: false };
        let at = |progress, visible| [Seen { progress, visible, alarmed: false }];
        assert!(t.tick(player(200.), &at(60., true), DT).is_empty());
        assert!(!t.orders(0).unwrap().stop);
        assert!(t.tick(player(200.), &at(49., true), DT).is_empty());
        assert!(t.orders(0).unwrap().stop);
        assert!(t.tick(player(200.), &at(49., false), DT).is_empty(), "too near the player");
        assert_eq!(t.tick(player(350.), &at(49., false), DT), [Move::Leave { car: 0 }]);
        assert_eq!(t.orders(0), None);
    }

    #[test]
    fn the_horn_sounds_on_after_the_danger() {
        let mut t = Traffic::new(TougeTraffic { horn_chance: 1., ..rules() }, 1, COURSE, 1);
        t.group_at(1000., 20., 1, &mut Vec::new());
        let player = Player { progress: 900., racing: false };
        let mut seen = Seen { progress: 1000., visible: true, alarmed: false };
        t.tick(player, &[seen], DT);
        assert!(!t.orders(0).unwrap().horn);
        seen.alarmed = true;
        t.tick(player, &[seen], DT);
        assert!(t.orders(0).unwrap().horn);
        seen.alarmed = false;
        t.tick(player, &[seen], DT);
        assert!(t.orders(0).unwrap().horn, "at least 0.5 s");
        for _ in 0..60 * 5 {
            t.tick(player, &[seen], DT);
        }
        assert!(!t.orders(0).unwrap().horn);
    }

    /// Two AI racers against the traffic on Haruna, both directions: cars
    /// come toward the racers in their own lane, nothing falls out of the
    /// world, and a second run gives the same race.
    #[test]
    #[ignore = "needs the installed game and the private contact table"]
    fn traffic_meets_the_racers_on_haruna() {
        use crate::ai_driver::NORMAL_DIFFICULTY;
        let var = |k: &str| std::env::var_os(k).map(std::path::PathBuf::from).unwrap_or_else(|| panic!("{k}"));
        let root = var("GRID_GAME_ROOT");
        let table = std::fs::read(var("GRID_CONTACT_DIRECTIONS")).unwrap();
        let mut entered = 0;
        for subroute in 0..2 {
            let route = Route::new(crate::route::HARUNA).unwrap().with_subroute(subroute).unwrap();
            let racer = Model::new("sky").unwrap();
            let civilian = Model::new(MODEL).unwrap();
            let mut entries = vec![("slot_00", &racer), ("slot_01", &racer)];
            entries.extend([("slot_00", &civilian); CARS]);
            let loaded =
                MultiRuntime::load_with_traffic(&root, &route, &entries, CARS, &table, None, None).unwrap();
            assert!(loaded.traffic().all(|i| loaded.hidden(i)));
            let data = AiData::load_route(&root, &route, &racer, Some("midnight_touge")).unwrap();
            let gates = crate::lap_progress::load_route(&root, &route).unwrap().progress.gates;
            let centre = |g: &grid_formats::progress::Gate| -> [f32; 3] {
                std::array::from_fn(|k| (g.left[k] + g.right[k]) * 0.5)
            };
            let ends = [centre(&gates[0]), centre(gates.last().unwrap())];
            let run = |seed: u32, ticks: usize| {
                let mut multi = loaded.clone();
                let mut fleet =
                    Fleet::load(&root, &route, &data.line, ends, NORMAL_DIFFICULTY, seed).unwrap();
                let p = Parameters::new(&data, NORMAL_DIFFICULTY, |_| 1.).unwrap();
                let mut drivers = [AiDriver::new(p.clone(), 1), AiDriver::new(p, 2)];
                let start = Other::of(1, &multi.cars[0]).position;
                fleet.start(&mut multi, start, seed).unwrap();
                let mut met = 0;
                let mut out_of_lane = (0, 0);
                let mut fastest = 0f32;
                let mut entered = multi.traffic().filter(|&i| !multi.hidden(i)).count();
                for _ in 0..ticks {
                    let racers: Vec<Other> =
                        (0..2).map(|i| Other::of(i as u32 + 1, &multi.cars[i]).human(i == 0)).collect();
                    let before: Vec<bool> = multi.traffic().map(|i| multi.hidden(i)).collect();
                    let civilian = fleet.tick(&mut multi, &racers, true, |_| false).unwrap();
                    entered += multi.traffic().zip(before).filter(|&(i, was)| was && !multi.hidden(i)).count();
                    let traffic = fleet.others(&multi);
                    let mut controls = Vec::new();
                    for (i, driver) in drivers.iter_mut().enumerate() {
                        let others: Vec<Other> =
                            racers.iter().chain(&traffic).filter(|o| o.id != i as u32 + 1).copied().collect();
                        let view = View::of(&multi.cars[i], multi.obstruction(i));
                        controls.push(driver.controls(&data, &view, &others, DELTA));
                        let reverse = driver.reverse_request();
                        multi.cars[i].set_ai_packet(reverse);
                    }
                    controls.extend(civilian);
                    multi.tick(&controls).unwrap();
                    for &i in multi.newly_retired() {
                        println!("retired car {i} at {:?}: {:?}", multi.cars[i].pose(), multi.retirement(i).map(|r| (r.tick, r.error.0)));
                    }
                    for t in fleet.others(&multi) {
                        let v = t.velocity;
                        let speed = v[0].sim_hypot(v[2]);
                        fastest = fastest.max(speed);
                        let race = data.line.direction(data.line.arc(t.position));
                        if speed > 5. && v[0] * race[0] + v[2] * race[2] < 0. {
                            let lateral = fleet.ai.traffic_line().limits_near(t.position).1;
                            out_of_lane.0 += usize::from(lateral.abs() > 1.5);
                            out_of_lane.1 += 1;
                        }
                        for r in &racers {
                            let d = [t.position[0] - r.position[0], t.position[2] - r.position[2]];
                            met += usize::from(d[0].sim_hypot(d[1]) < 15.);
                        }
                    }
                }
                let poses: Vec<u32> =
                    multi.cars.iter().flat_map(|c| c.pose().map(f32::to_bits)).collect();
                let retired = (0..multi.cars.len()).filter(|&i| multi.retirement(i).is_some()).count();
                (entered, met, out_of_lane, fastest, retired, poses)
            };
            for seed in [1, 3] {
                let r = run(seed, 60 * 90);
                println!(
                    "traffic subroute={subroute} seed={seed} entered={} ticks_within_15m={} off_lane={:?} fastest={:.1} retired={}",
                    r.0, r.1, r.2, r.3, r.4
                );
                assert_eq!(r.4, 0, "no car leaves the world");
                // Drawn 13 to 26, 1 more per car of a group; they coast faster downhill.
                assert!(r.3 < 36., "{} m/s", r.3);
                assert!(r.2.1 > 0 && r.2.0 * 4 < r.2.1, "out of its lane {:?}", r.2);
                entered += r.0;
                if seed == 1 {
                    assert!(run(seed, 60 * 30) == run(seed, 60 * 30), "the same race twice");
                }
            }
        }
        assert!(entered > 0);
    }
}
