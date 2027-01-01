//! A car driven on another machine: what its owner sends, how the receiver
//! continues it to the present and how the local copy follows (row 870,
//! docs/ONLINE_REVIVAL_RESEARCH.md section 4). The copy is an ordinary car of
//! the shared world, so it keeps its wheels, contacts, sound and lamps; the
//! correction only changes its velocities. Off unless a caller uses it.
use crate::source_vehicle::{
    Controls, Runtime,
    assists::{Shift, Transmission},
    multi::MultiRuntime,
};
use grid_math::SimMath;
use grid_world::Error;
use std::collections::VecDeque;

/// Received states kept per car (0x6E9060).
const HISTORY: usize = 8;
/// Longest time between two states, and from the nearest one, that is still
/// continued (0x6E8780), s.
const LONGEST_GAP: f64 = 0.5;
/// Limit of the acceleration read from two states (0x6E8780), m/s².
const LARGEST_ACCELERATION: f32 = 36.;
/// Beyond this distance the copy is put at its state at once (0x6E2A90), m.
const LARGEST_ERROR: f32 = 3.5;

/// What the owner of a car sends (sampled by 0x6EA080).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    /// Rows: the axes, then the position.
    pub pose: [[f32; 4]; 4],
    pub linear: [f32; 3],
    pub angular: [f32; 3],
    pub controls: Controls,
    /// Steered by an AI driver, without the player's steering aid
    /// (docs/AI_STEERING_CLASS.md), and that driver's wish to reverse.
    pub direct: bool,
    pub reverse: bool,
    /// 0 neutral, 1..8 forward, 9 reverse.
    pub gear: u8,
}

impl State {
    pub fn of(car: &Runtime, controls: Controls) -> Self {
        let pose = car.pose();
        let three = |v: [f32; 4]| [v[0], v[1], v[2]];
        Self {
            pose: std::array::from_fn(|i| std::array::from_fn(|j| pose[4 * i + j])),
            linear: three(car.velocity()),
            angular: three(car.angular_velocity()),
            controls,
            direct: false,
            reverse: false,
            gear: car.gear() as u8,
        }
    }

    pub fn position(&self) -> [f32; 3] {
        std::array::from_fn(|k| self.pose[3][k])
    }
}

/// For traces: the drawn angle of the front left wheel (degrees, left is
/// positive), then the spin (rad/s) and the drawn travel (m) of all four, rear
/// left and right, front left and right.
pub fn wheel_figures(car: &Runtime) -> [f32; 9] {
    let wheels = car.drawn_wheels();
    let [cos, sin] = wheels[2].steering;
    let vehicle = &car.state.car.owner.vehicle;
    std::array::from_fn(|k| match k {
        0 => sin.sim_atan2(cos).to_degrees(),
        1..=4 => f32::from_bits(vehicle[(0x1990 + (k - 1) * 0x150 + 0x104) / 4]),
        _ => wheels[k - 5].displacement,
    })
}

/// A car with a manual gearbox takes its owner's gear. An automatic one, and
/// any that an AI drives, changes by itself.
pub fn change_gear(car: &mut Runtime, target: &State) {
    let (now, wanted) = (car.gear(), u32::from(target.gear));
    if target.direct || car.assists.transmission != Transmission::Manual || now == wanted {
        return;
    }
    let shift = match target.gear {
        gear @ 1..=6 => Shift::Gear(gear as i8),
        9 => Shift::Gear(-1),
        _ if now < wanted => Shift::Up,
        _ => Shift::Down,
    };
    // Only a number outside the gearbox is refused.
    let _ = car.request_shift(shift);
}

/// The last states received of one car, in the order of their owner's time.
#[derive(Clone, Debug, Default)]
pub struct History(VecDeque<(f64, State)>);

impl History {
    /// Keep the state its owner had at `time` (s). One that is already here,
    /// or older than all of a full history, is dropped.
    pub fn add(&mut self, time: f64, state: State) {
        let at = self.0.partition_point(|(t, _)| *t < time);
        if self.0.get(at).is_some_and(|(t, _)| *t == time) || (at == 0 && self.0.len() == HISTORY) {
            return;
        }
        self.0.insert(at, (time, state));
        if self.0.len() > HISTORY {
            self.0.pop_front();
        }
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Drop the states from before `time`.
    pub fn forget_before(&mut self, time: f64) {
        self.0.retain(|(t, _)| *t >= time);
    }

    /// The car at `time` if it goes on as in its newest state, for when only
    /// one is there. Not in the original.
    pub fn coast(&self, time: f64) -> Option<State> {
        let (at, state) = self.0.back().filter(|(at, _)| (time - at).abs() < LONGEST_GAP)?;
        let ahead = (time - at) as f32;
        let four = |v: [f32; 3]| [v[0], v[1], v[2], 0.];
        let body = grid_world::dynamics::BodyState {
            linear: four(state.linear),
            angular: four(state.angular),
            position: state.pose[3],
        };
        let pose = grid_world::pose::predict(state.pose, body, ahead).ok()?;
        Some(State { pose, ..*state })
    }

    /// The owner's steering at `time` as received: between two states on the
    /// line between them, after the newest one held.
    fn steering(&self, time: f64) -> Option<f32> {
        let second = self.0.partition_point(|(t, _)| *t < time);
        let (Some((after, b)), Some((before, a))) = (self.0.get(second), second.checked_sub(1).and_then(|k| self.0.get(k)))
        else {
            return self.0.back().map(|(_, s)| s.controls.steering);
        };
        let way = ((time - before) / (after - before)) as f32;
        Some(a.controls.steering + (b.controls.steering - a.controls.steering) * way)
    }

    /// Owner's time of the newest state.
    pub fn newest(&self) -> Option<f64> {
        self.0.back().map(|(t, _)| *t)
    }

    /// The car at `time`, continued from the two states around or before it
    /// (0x6E8780). `None` with fewer than two states or too long a gap.
    pub fn at(&self, time: f64) -> Option<State> {
        let last = self.0.len().checked_sub(1).filter(|&l| l > 0)?;
        let second = self.0.partition_point(|(t, _)| *t < time).clamp(1, last);
        let ((before, a), (after, b)) = (&self.0[second - 1], &self.0[second]);
        let (between, ahead) = (after - before, time - after);
        if between >= LONGEST_GAP || ahead.abs().min((time - before).abs()) >= LONGEST_GAP {
            return None;
        }
        let (h, d) = (between as f32, ahead as f32);
        let way = 1. + d / h;
        let mut rate: [f32; 3] = std::array::from_fn(|k| (b.linear[k] - a.linear[k]) / h);
        let size = length(rate);
        if size > LARGEST_ACCELERATION {
            rate = rate.map(|v| v * LARGEST_ACCELERATION / size);
        }
        let linear: [f32; 3] = std::array::from_fn(|k| b.linear[k] + rate[k] * d);
        let mut pose = grid_world::pose::between(&a.pose, &b.pose, way);
        for k in 0..3 {
            let line = a.pose[3][k] + (b.pose[3][k] - a.pose[3][k]) * way;
            let path = b.pose[3][k] + (b.linear[k] + linear[k]) * 0.5 * d;
            pose[3][k] = (line + path) * 0.5;
        }
        let steering = a.controls.steering + (b.controls.steering - a.controls.steering) * way;
        Some(State {
            pose,
            linear,
            angular: std::array::from_fn(|k| b.angular[k] + (b.angular[k] - a.angular[k]) / h * d),
            controls: Controls { steering: steering.clamp(-1., 1.), ..b.controls },
            ..*b
        })
    }
}

/// How hard the copy is pulled towards its state, per second and per second².
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gains {
    pub linear: f32,
    pub position: f32,
    pub height: f32,
    pub angular: f32,
    pub rotation: f32,
}

impl Gains {
    /// 0x6E2A90.
    pub const ORIGINAL: Self = Self { linear: 15., position: 22.5, height: 6., angular: 15., rotation: 60. };
}

/// What one correction did to the copy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Followed {
    /// Its velocity changed by this much, m/s.
    Pulled(f32),
    /// It was put at the state, from this far away, m.
    Placed(f32),
}

/// How a copy follows after something touched it: its states are still from
/// before the contact for as long as they travel. Not in the original.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AfterContact {
    /// As always, like the original.
    #[default]
    Plain,
    /// Not at all until a state from after the contact is there, then only by
    /// such states.
    Fresh,
    /// As `Fresh` for its place and speed, while its turning goes on
    /// following the states from before the contact: a push is as strong as in
    /// one world, and an angled hit does not leave the copy askew. The game's.
    Turning,
    /// With a quarter of the pull for [`SOFT_FOR`].
    Soft,
}

/// The two worlds see a contact begin up to this much apart, s.
const APART: f64 = 0.05;
/// Contacts closer together than this are one, s.
const SAME_CONTACT: f64 = 0.3;
const SOFT_FOR: f64 = 0.3;

/// What a program knows of a car that another one owns.
#[derive(Clone, Debug)]
pub struct Remote {
    pub history: History,
    /// When the last contact began and when it was last seen, s.
    began: f64,
    touched: f64,
    /// `Fresh`, `Turning`: no state from after that contact yet.
    waits: bool,
    /// The angle its front wheels are drawn at.
    drawn: Course,
}

/// The course a copy's front wheels are drawn on: the steering as received, a
/// little behind the newest state, so that there is mostly a next one to go to.
#[derive(Clone, Copy, Debug, Default)]
struct Course {
    /// Owner's time it is at.
    at: Option<f64>,
    /// The steering it shows, -1 to 1.
    shown: Option<f32>,
}

impl Course {
    /// How far behind the newest state it stays, s: half the time between two.
    /// AUTHORED.
    const BEHIND: f64 = 0.024;
    /// Share of the way to there made good in one tick; the course runs at half
    /// to double speed. AUTHORED.
    const CATCH_UP: f64 = 0.1;
    /// The largest change, in whole locks per second: what the original lets an
    /// AI's steering do (0x779F70). Counts after a gap.
    const FASTEST: f32 = 15.;

    /// The received steering for this tick; after the newest state it waits.
    fn steering(&mut self, history: &History, delta: f64) -> Option<f32> {
        let newest = history.newest()?;
        let next = self.at.map_or(newest - Self::BEHIND, |at| {
            let short = newest - Self::BEHIND - (at + delta);
            at + (delta + Self::CATCH_UP * short).clamp(0.5 * delta, 2. * delta)
        });
        self.at = Some(next.min(newest));
        history.steering(next)
    }

    /// Towards `steering`, no faster than a car can steer.
    fn turn(&mut self, steering: f32, delta: f32) -> f32 {
        let most = Self::FASTEST * delta;
        let from = self.shown.unwrap_or(steering);
        let to = from + (steering - from).clamp(-most, most);
        self.shown = Some(to);
        to
    }
}

impl Default for Remote {
    fn default() -> Self {
        Self { history: History::default(), began: -9., touched: -9., waits: false, drawn: Course::default() }
    }
}

impl Remote {
    /// Something touched the copy in the step that ended at `now`.
    pub fn touch(&mut self, now: f64) {
        if now - self.touched > SAME_CONTACT {
            (self.began, self.waits) = (now, true);
        }
        self.touched = now;
    }

    /// Where the car should be at `now`; `None` if nobody can tell and the
    /// local AI has to drive it.
    pub fn target(&mut self, now: f64, after: AfterContact) -> Option<State> {
        if !matches!(after, AfterContact::Fresh | AfterContact::Turning) {
            return self.history.at(now);
        }
        let since = self.began + APART;
        if self.waits && self.history.newest().is_some_and(|t| t >= since) {
            self.history.forget_before(since);
            self.waits = false;
        }
        self.history.at(now).or_else(|| self.history.coast(now))
    }

    /// After a step of the world: what the copy's front wheels are drawn at.
    /// The states carried on past the newest one overshoot every quick movement
    /// of the steering, and jump back with the next message. An AI or a
    /// steering wheel turns the wheels at once, so the copy showed all of it:
    /// up to the whole way from one lock to the other between two pictures.
    /// Drawn is what was received ([`Course`]). The steering aid of the other
    /// controls limits the simulated wheels already; they are drawn as they
    /// are. Not in the original.
    pub fn show_steering(&mut self, car: &mut Runtime, delta: f32) {
        let vehicle = &car.state.car.owner.vehicle;
        let (aided, simulated) = (vehicle[0xe6c / 4] & 0xff != 0, f32::from_bits(vehicle[0xe30 / 4]));
        // Also after its owner has left, when nothing is received any more.
        let received = self.drawn.steering(&self.history, f64::from(delta)).unwrap_or(simulated);
        let shown = self.drawn.turn(received, delta);
        car.show_steering((!aided).then_some(shown));
    }

    /// Pull copy `i` towards `target`. One put somewhere passes through others
    /// until it is clear of them (0x6E34F0, [`clear_ghost`]).
    pub fn follow(
        &self,
        world: &mut MultiRuntime,
        i: usize,
        target: &State,
        gains: &Gains,
        after: AfterContact,
        delta: f32,
    ) -> Result<Followed, Error> {
        let now = world.ticks as f64 * f64::from(delta);
        if after == AfterContact::Fresh && self.waits {
            return Ok(Followed::Pulled(0.));
        }
        let mut gains = *gains;
        if after == AfterContact::Turning && self.waits {
            (gains.linear, gains.position, gains.height) = (0., 0., 0.);
        }
        if after == AfterContact::Soft && now - self.began < SOFT_FOR {
            let Gains { linear, position, height, angular, rotation } = &mut gains;
            for gain in [linear, position, height, angular, rotation] {
                *gain *= 0.25;
            }
        }
        let followed = follow(world, i, target, &gains, delta)?;
        if let Followed::Placed(_) = followed {
            world.set_ghost(i, true);
        }
        Ok(followed)
    }
}

/// Let car `i` touch others again once it stands clear of them.
pub fn clear_ghost(world: &mut MultiRuntime, i: usize) -> Result<(), Error> {
    if world.ghost(i) && !world.overlaps_other_car(i)? {
        world.set_ghost(i, false);
    }
    Ok(())
}

/// Pull car `i` of the local world towards `target` for one step of `delta`
/// seconds (0x6E2A90).
pub fn follow(
    world: &mut MultiRuntime,
    i: usize,
    target: &State,
    gains: &Gains,
    delta: f32,
) -> Result<Followed, Error> {
    let car = world.cars.get(i).ok_or(Error("no such car"))?;
    let now = State::of(car, Controls::default());
    let away: [f32; 3] = std::array::from_fn(|k| target.pose[3][k] - now.pose[3][k]);
    let distance = length(away);
    if distance > LARGEST_ERROR {
        let four = |v: [f32; 3]| [v[0], v[1], v[2], 0.];
        let pose = std::array::from_fn(|k| target.pose[k / 4][k % 4]);
        world.set_moving_state(i, pose, four(target.linear), four(target.angular))?;
        return Ok(Followed::Placed(distance));
    }
    let turn = turn(&now.pose, &target.pose);
    let pull = [gains.position, gains.height, gains.position];
    let change: [f32; 3] = std::array::from_fn(|k| {
        ((target.linear[k] - now.linear[k]) * gains.linear + away[k] * pull[k]) * delta
    });
    let linear = std::array::from_fn(|k| now.linear[k] + change[k]);
    let angular = std::array::from_fn(|k| {
        now.angular[k]
            + ((target.angular[k] - now.angular[k]) * gains.angular + turn[k] * gains.rotation) * delta
    });
    world.set_velocities(i, linear, angular)?;
    Ok(Followed::Pulled(length(change)))
}

/// The rotation from one pose to another as axis times angle (0x6E27A0). The
/// original takes less than about 0.9° as none.
fn turn(from: &[[f32; 4]; 4], to: &[[f32; 4]; 4]) -> [f32; 3] {
    let mut axis = [0f32; 3];
    let mut trace = 0.;
    for (a, b) in from[..3].iter().zip(&to[..3]) {
        for (k, sum) in axis.iter_mut().enumerate() {
            let (m, n) = ((k + 1) % 3, (k + 2) % 3);
            *sum += a[m] * b[n] - a[n] * b[m];
        }
        trace += a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    }
    let size = length(axis);
    if size * size <= 0.001 {
        return [0.; 3];
    }
    // Twice the sine against twice the cosine.
    let angle = size.sim_atan2(trace - 1.);
    axis.map(|v| v / size * angle)
}

fn length(v: [f32; 3]) -> f32 {
    v.iter().map(|x| x * x).sum::<f32>().sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A car on a circle of 50 m at 25 m/s, facing along it.
    fn circling(time: f64) -> State {
        let (radius, speed) = (50f32, 25f32);
        let turned = time as f32 * speed / radius;
        let (sin, cos) = turned.sim_sin_cos();
        State {
            pose: [
                [cos, 0., -sin, 0.],
                [0., 1., 0., 0.],
                [sin, 0., cos, 0.],
                [-radius * cos, 2., radius * sin, 1.],
            ],
            linear: [speed * sin, 0., speed * cos],
            angular: [0., speed / radius, 0.],
            controls: Controls { steering: 0.2, ..Default::default() },
            direct: false,
            reverse: false,
            gear: 3,
        }
    }

    fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
        length(std::array::from_fn(|k| a[k] - b[k]))
    }

    #[test]
    fn a_circling_car_is_continued_close_to_where_it_is() {
        let mut history = History::default();
        for n in 0..12 {
            history.add(f64::from(n) * 0.05, circling(f64::from(n) * 0.05));
        }
        assert_eq!(history.0.len(), HISTORY);
        for (time, most) in [(0.525, 0.01), (0.65, 0.06), (0.75, 0.25)] {
            let (found, truth) = (history.at(time).unwrap(), circling(time));
            let error = apart(found.position(), truth.position());
            assert!(error < most, "{time}: {error} m");
            assert!(length(turn(&found.pose, &truth.pose)) < 0.02, "{time}");
        }
    }

    #[test]
    fn late_repeated_and_missing_states() {
        let mut history = History::default();
        assert!(history.at(0.).is_none());
        history.add(0.1, circling(0.1));
        assert!(history.at(0.1).is_none(), "one state is not enough");
        history.add(0., circling(0.));
        history.add(0.1, circling(0.));
        assert_eq!(history.0.len(), 2);
        assert_eq!(history.newest(), Some(0.1));
        assert_eq!(history.0[1].1, circling(0.1), "the first one stays");
        assert!(history.at(0.59).is_some());
        assert!(history.at(0.61).is_none(), "too long ago");
        history.add(0.7, circling(0.7));
        assert!(history.at(0.71).is_none(), "too long between two states");
    }

    /// A quick catch and the messages of a line of 0.1 s: drawn is all of it,
    /// a little late, never past it and no faster than a car steers.
    #[test]
    fn the_drawn_steering_is_the_owners() {
        // To half the lock in 0.1 s, and back.
        let owner = |t: f64| (0.5 - (t - 1.1).abs() * 5.).max(0.) as f32;
        let (mut history, mut drawn) = (History::default(), Course::default());
        let (mut course, mut carried_on) = (vec![0f32], 0f32);
        for tick in 0..150 {
            let now = f64::from(tick) * 0.016;
            let sent = ((now - 0.1) / 0.05).floor() * 0.05;
            if sent >= 0. {
                let mut s = circling(sent);
                s.controls.steering = owner(sent);
                history.add(sent, s);
            }
            let received = drawn.steering(&history, 0.016).unwrap_or(0.);
            course.push(drawn.turn(received, 0.016));
            carried_on = carried_on.max(history.at(now).map_or(0., |s| s.controls.steering.abs()));
        }
        let most = course.iter().copied().enumerate().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        assert!((0.45..=0.501).contains(&most.1), "{most:?}");
        let late = most.0 as f64 * 0.016 - 1.1;
        assert!((0.1..0.22).contains(&late), "{late} s late");
        assert!(course.iter().all(|v| *v >= -1e-6) && course.last().unwrap().abs() < 1e-4, "{course:?}");
        assert!(course.windows(2).all(|w| (w[1] - w[0]).abs() <= 0.24 + 1e-6));
        assert!(carried_on > 0.6, "the states carried on overshoot: {carried_on}");
        // Nothing comes any more: it goes to the newest state and stays.
        history.clear();
        for (time, steering) in [(3., 0.), (3.05, -1.)] {
            let mut s = circling(time);
            s.controls.steering = steering;
            history.add(time, s);
        }
        let mut drawn = Course::default();
        let ends: Vec<_> = (0..60).map(|_| drawn.steering(&history, 0.016).unwrap()).collect();
        assert!(ends[0] > -0.6 && ends[10..].iter().all(|v| *v == -1.), "{ends:?}");
        // From lock to lock takes its time.
        let mut drawn = Course { shown: Some(-1.), at: None };
        assert_eq!(drawn.turn(1., 0.016), -0.76);
    }

    /// An AI's car: its wheels are drawn where its steering says, the physics
    /// is the same with it.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT"]
    fn only_the_drawn_wheels_change() {
        let run = || {
            let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
            let mut car = Runtime::lacetti(&root, "slot_00", 200679).unwrap();
            let mut plain = car.clone();
            let mut remote = Remote::default();
            let controls = Controls { throttle: 1., steering: 0.4, ..Default::default() };
            for tick in 1..=120u32 {
                for car in [&mut car, &mut plain] {
                    car.set_ai_packet(false);
                    car.tick(controls).unwrap();
                }
                let now = f64::from(tick) * 0.016;
                remote.history.add(now, State { direct: true, ..State::of(&car, controls) });
                remote.show_steering(&mut car, 0.016);
            }
            let wanted = 0.4 * car.maximum_steering_angle().to_degrees();
            let (shown, own) = (wheel_figures(&car)[0], wheel_figures(&plain)[0]);
            assert!((shown - wanted).abs() < 0.1 * wanted && (shown - own).abs() < 0.02, "{shown} {own} {wanted}");
            assert_eq!(car.state.car.owner.vehicle, plain.state.car.owner.vehicle);
            // A state that says otherwise moves the drawn wheels alone.
            remote.history.add(2., State { controls: Controls { steering: -0.4, ..controls }, direct: true, ..State::of(&car, controls) });
            for _ in 0..40 {
                remote.show_steering(&mut car, 0.016);
            }
            assert!((wheel_figures(&car)[0] + wanted).abs() < 0.15 * wanted, "{}", wheel_figures(&car)[0]);
            assert_eq!(car.wheels()[2].steering, plain.wheels()[2].steering);
            // The inner wheel turns further, on the drawn side of the road.
            let angle = |i: usize| car.drawn_steering(i)[1].sim_atan2(car.drawn_steering(i)[0]).abs();
            assert!((angle(2) - angle(3)).abs() > 0.01, "{} {}", angle(2), angle(3));
        };
        std::thread::Builder::new().stack_size(64 << 20).spawn(run).unwrap().join().unwrap();
    }

    #[test]
    fn a_turn_is_an_axis_times_an_angle() {
        let turned = |angle: f32| turn(&circling(0.).pose, &circling(f64::from(angle) * 2.).pose);
        assert_eq!(turned(0.01), [0.; 3], "under 0.9 degrees");
        let quarter = turned(0.5);
        assert!((quarter[1] - 0.5).abs() < 1e-3 && quarter[0] == 0., "{quarter:?}");
        assert!((turned(-0.5)[1] + 0.5).abs() < 1e-3);
    }

    /// Writing a car's own velocities back changes nothing, and a copy that
    /// starts beside its target ends up on it.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS / GRID_BODY_EVENT_PARAMETERS"]
    fn own_velocities_change_nothing_and_a_copy_joins_its_target() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let root = std::env::var_os("GRID_GAME_ROOT").unwrap();
                let read = |name| grid_formats::game_fs::read(std::env::var_os(name).unwrap()).unwrap();
                let events =
                    crate::body_impact_parameters::read(&read("GRID_BODY_EVENT_PARAMETERS")).unwrap();
                let mut plain = MultiRuntime::lacetti(
                    std::path::Path::new(&root),
                    &["slot_00", "slot_05"],
                    &read("GRID_CONTACT_DIRECTIONS"),
                    Some(events),
                )
                .unwrap();
                let mut written = plain.clone();
                let go = [Controls { throttle: 1., steering: 0.1, ..Default::default() }; 2];
                for tick in 0..400 {
                    for (i, &go) in go.iter().enumerate() {
                        let own = State::of(&written.cars[i], go);
                        written.set_velocities(i, own.linear, own.angular).unwrap();
                    }
                    plain.tick(&go).unwrap();
                    written.tick(&go).unwrap();
                    assert!(plain.bodies() == written.bodies(), "bodies at tick {tick}");
                    for (a, b) in plain.cars.iter().zip(&written.cars) {
                        assert!(a.state.car.owner.vehicle == b.state.car.owner.vehicle, "car at tick {tick}");
                    }
                }
                // Car 1 of `plain` is the owner's, that of `written` the copy.
                let mut aside = State::of(&written.cars[1], go[1]);
                aside.pose[3][0] += 1.;
                let pose = std::array::from_fn(|k| aside.pose[k / 4][k % 4]);
                let four = |v: [f32; 3]| [v[0], v[1], v[2], 0.];
                written.set_moving_state(1, pose, four(aside.linear), four(aside.angular)).unwrap();
                let off = |plain: &MultiRuntime, written: &MultiRuntime| {
                    apart(
                        State::of(&plain.cars[1], go[1]).position(),
                        State::of(&written.cars[1], go[1]).position(),
                    )
                };
                assert!(off(&plain, &written) > 0.9);
                for _ in 0..250 {
                    let target = State::of(&plain.cars[1], go[1]);
                    let followed =
                        follow(&mut written, 1, &target, &Gains::ORIGINAL, crate::source_vehicle::DELTA);
                    assert!(matches!(followed, Ok(Followed::Pulled(_))), "{followed:?}");
                    plain.tick(&go).unwrap();
                    written.tick(&go).unwrap();
                }
                let left = off(&plain, &written);
                assert!(left < 0.1, "{left} m left after 4 s");
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
