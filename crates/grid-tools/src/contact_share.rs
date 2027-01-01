//! One contact for two games (row 871, docs/ONLINE_RACE_PLAN.md). Each game
//! works out a touch between its own car, where it is, and a copy of the other
//! one, where it probably is. So a light touch often happens in one game only.
//! Here each game tells the other how hard its contact pushed the copy, and a
//! game that saw no contact gives its own car that push. Not in the original.
//!
//! What arrives is never trusted: it only counts while the own world has the
//! two cars close together, and is no more than the speed at which they met
//! allows. A game that sees the cars deeper in each other than they were works
//! out too strong a push, and must not pass it on.
use crate::source_vehicle::multi::MultiRuntime;
use grid_world::Error;
use std::collections::VecDeque;

/// How long the own world gets to see a contact itself, ticks (0.08 s): the two
/// begin up to that much apart.
pub const WAIT: u32 = 5;
/// Contacts closer together than this are one, ticks (0.3 s).
const SAME: u32 = 19;
/// How long after its last tick a contact is told again, ticks (0.2 s).
const AGAIN: u32 = 13;
/// A push told later than this after the contact counts no more, ticks (0.5 s).
const LATEST: u32 = 31;
/// The most that a told push changes, m/s and rad/s. Only light touches are
/// missed by one game: the strongest of 850 staged ones was 3 m/s.
const LARGEST: f32 = 3.;
const LARGEST_TURN: f32 = 1.;
/// The cars' centres are closer than this when they can have touched, m: a
/// hull's diagonal, and what the copy may be wrong by.
const REACH: f32 = 8.;

/// The share of the speed at which two equal cars meet that a push can be: 0.5
/// when they stay together, 1 when they bounce off without loss.
const BOUNCE: f32 = 0.75;
/// How far from its centre a car is touched, m: what its turning adds.
const ARM: f32 = 1.;
/// What is always allowed, m/s.
const ROOM: f32 = 0.3;
/// How long the speeds before a contact are kept, ticks.
const KEPT: usize = 64;

/// A change of velocity: m/s, rad/s.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Push {
    pub linear: [f32; 3],
    pub angular: [f32; 3],
}

impl Push {
    fn map(self, other: Self, f: impl Fn(f32, f32) -> f32) -> Self {
        Self {
            linear: std::array::from_fn(|k| f(self.linear[k], other.linear[k])),
            angular: std::array::from_fn(|k| f(self.angular[k], other.angular[k])),
        }
    }

    pub fn size(&self) -> f32 {
        length(self.linear)
    }

    /// Smaller as a whole, if its size is over `most`.
    fn at_most(self, most: f32) -> Self {
        let size = self.size();
        if size > most { self.map(self, |v, _| v * most / size) } else { self }
    }

    fn limited(self) -> Self {
        let within = |v: [f32; 3], most: f32| {
            let size = length(v);
            if size > most { v.map(|x| x / size * most) } else { v }
        };
        Self { linear: within(self.linear, LARGEST), angular: within(self.angular, LARGEST_TURN) }
    }
}

/// One contact so far: its first and last tick and all of its push on one car.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub began: u32,
    pub last: u32,
    pub push: Push,
    /// Where the car was touched last, on its own axes, m.
    pub point: [f32; 3],
}

impl Contact {
    fn add(contact: &mut Option<Self>, tick: u32, (push, point): (Push, [f32; 3])) {
        match contact {
            Some(c) if tick.saturating_sub(c.last) <= SAME => {
                c.last = tick;
                c.push = c.push.map(push, |a, b| a + b);
                c.point = point;
            }
            _ => *contact = Some(Self { began: tick, last: tick, push, point }),
        }
    }

    fn same(&self, other: &Self) -> bool {
        self.began <= other.last.saturating_add(SAME) && other.began <= self.last.saturating_add(SAME)
    }
}

/// What one game knows of the contacts between its own car and the other one.
#[derive(Clone, Debug, Default)]
pub struct Shared {
    /// The last contact of the own world: on the own car, on the copy.
    own: Option<Contact>,
    copy: Option<Contact>,
    /// What the other game said of its last contact, on the own car.
    told: Option<Contact>,
    /// What the own car got for `told`.
    given: Push,
    /// The own world gets this long to see the contact itself, ticks after it
    /// began over there.
    wait: u32,
    /// After each tick: the copy's velocity as the own car sees it, and how
    /// fast both turn.
    speeds: VecDeque<(u32, [f32; 3], f32)>,
}

impl Shared {
    /// The own world gets `wait` ticks to see a contact itself.
    pub fn waiting(wait: u32) -> Self {
        Self { wait, ..Self::default() }
    }

    /// After a step of the world: what its contacts did to both cars.
    pub fn note(&mut self, world: &MultiRuntime, own: usize, other: usize, tick: u32) {
        if let (Some(a), Some(b)) = (world.cars.get(own), world.cars.get(other)) {
            let (v, w) = (a.velocity(), b.velocity());
            let turning = a.angular_velocity()[1].abs() + b.angular_velocity()[1].abs();
            self.speeds.push_front((tick, std::array::from_fn(|k| w[k] - v[k]), turning));
            self.speeds.truncate(KEPT);
        }
        if let Some(push) = world.contact_push(own, other) {
            Contact::add(&mut self.own, tick, push);
        }
        if let Some(push) = world.contact_push(other, own) {
            Contact::add(&mut self.copy, tick, push);
        }
    }

    /// What to tell the other game after `tick`.
    pub fn tell(&self, tick: u32) -> Option<Contact> {
        self.copy.filter(|c| tick.saturating_sub(c.last) <= AGAIN)
    }

    /// What the other game told.
    pub fn hear(&mut self, contact: Contact) {
        let numbers = contact.push.linear.iter().chain(&contact.push.angular).chain(&contact.point);
        if contact.last < contact.began || !numbers.into_iter().all(|v| v.is_finite()) {
            return;
        }
        match &self.told {
            Some(told) if told.began == contact.began => {
                if contact.last < told.last {
                    return;
                }
            }
            // One contact after the other.
            Some(told) if contact.began <= told.last => return,
            _ => self.given = Push::default(),
        }
        self.told = Some(contact);
    }

    /// The most that a contact can have changed the own car's velocity, by the
    /// speeds just before it, m/s.
    pub fn most(&self, contact: &Contact) -> f32 {
        let size = contact.push.size().max(1e-6);
        let before = self.speeds.iter().find(|(tick, ..)| *tick < contact.began).or(self.speeds.back());
        let closing = before.map_or(0., |(_, speed, turning)| {
            let along: f32 = (0..3).map(|k| speed[k] * contact.push.linear[k] / size).sum();
            along.max(0.) + ARM * turning
        });
        BOUNCE * closing + ROOM
    }

    /// Give the own car the push of a contact that only the other game saw.
    /// Nothing is taken back when the own world sees it later: the cars then
    /// meet with less speed. It sounds and looks like a contact of the own
    /// world ([`MultiRuntime::show_touch`]). Returns what changed, m/s.
    pub fn settle(&mut self, world: &mut MultiRuntime, own: usize, other: usize, tick: u32) -> Result<f32, Error> {
        let Some(told) = self.told.filter(|t| tick.saturating_sub(t.last) <= LATEST) else {
            return Ok(0.);
        };
        if tick < told.began.saturating_add(self.wait) || self.own.is_some_and(|c| c.same(&told)) {
            return Ok(0.);
        }
        let place = |i: usize| world.cars.get(i).map(|c| c.pose()).ok_or(Error("no such car"));
        let (a, b) = (place(own)?, place(other)?);
        if length(std::array::from_fn(|k| a[12 + k] - b[12 + k])) > REACH {
            return Ok(0.);
        }
        let due = told.push.limited().at_most(self.most(&told));
        let change = due.map(self.given, |a, b| a - b);
        if change == Push::default() {
            return Ok(0.);
        }
        let car = &world.cars[own];
        let (linear, angular) = (car.velocity(), car.angular_velocity());
        world.set_velocities(
            own,
            std::array::from_fn(|k| linear[k] + change.linear[k]),
            std::array::from_fn(|k| angular[k] + change.angular[k]),
        )?;
        self.given = due;
        world.show_touch(own, other, told.point, change.linear);
        Ok(change.size())
    }

    /// What the own car got for the last told contact.
    pub fn given(&self) -> f32 {
        self.given.size()
    }

    /// The last contact's push on both cars in the own world.
    pub fn pushes(&self) -> [Push; 2] {
        [self.own, self.copy].map(|c| c.map_or(Push::default(), |c| c.push))
    }

    /// The last contact's push on the own car, in the own world and as told,
    /// and the most that the told one may be.
    pub fn last(&self) -> [f32; 3] {
        let size = |c: Option<Contact>| c.map_or(0., |c| c.push.size());
        [size(self.own), size(self.told), self.told.map_or(0., |c| self.most(&c))]
    }
}

fn length(v: [f32; 3]) -> f32 {
    v.iter().map(|x| x * x).sum::<f32>().sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push(x: f32) -> Push {
        Push { linear: [x, 0., 0.], angular: [0., x / 10., 0.] }
    }

    #[test]
    fn nobody_is_thrown_away_by_a_message() {
        assert_eq!(push(2.).limited(), push(2.));
        assert_eq!(push(500.).limited().size(), LARGEST);
        assert!(length(push(500.).limited().angular) <= LARGEST_TURN + 1e-3);
    }

    /// Cars that hardly met: whatever the other game says, the push is small.
    #[test]
    fn a_light_touch_stays_light() {
        let mut shared = Shared::default();
        for tick in 90..100 {
            shared.speeds.push_front((tick, [0.4, 0., 30.], 0.));
        }
        // After the contact the speeds are others.
        shared.speeds.push_front((100, [-6., 0., 30.], 0.));
        let contact = |x| Contact { began: 100, last: 103, push: push(x), point: [0.; 3] };
        let most = shared.most(&contact(6.));
        assert!((0.5..0.8).contains(&most), "{most}");
        let told = push(6.).at_most(most);
        assert!((told.size() - most).abs() < 1e-3 && (told.angular[1] - most / 10.).abs() < 1e-3, "{told:?}");
        assert_eq!(push(0.3).at_most(most), push(0.3));
        // Pushed towards the side where nobody came from.
        assert!(shared.most(&contact(-6.)) < 0.5);
        shared.speeds.iter_mut().for_each(|s| s.1 = [8., 0., 0.]);
        assert!(shared.most(&contact(6.)) > 6., "a hard hit passes");
    }

    #[test]
    fn a_contact_grows_and_a_later_one_is_another() {
        let mut contact = None;
        for tick in [100, 101, 110] {
            Contact::add(&mut contact, tick, (push(1.), [0.9, 0., 1.]));
        }
        let first = contact.unwrap();
        assert_eq!((first.began, first.last, first.push.size()), (100, 110, 3.));
        Contact::add(&mut contact, 130, (push(1.), [0.; 3]));
        assert_eq!(contact.unwrap().began, 130);
        assert!(!first.same(&contact.unwrap()));
        assert!(first.same(&Contact { began: 120, last: 121, push: push(1.), point: [0.; 3] }));
    }

    #[test]
    fn what_comes_late_twice_or_broken_is_left_out() {
        let mut shared = Shared::default();
        let contact = |began, last, x| Contact { began, last, push: push(x), point: [0.; 3] };
        shared.hear(contact(100, 104, 2.));
        shared.hear(contact(100, 102, 1.));
        assert_eq!(shared.told, Some(contact(100, 104, 2.)), "an earlier message overtaken");
        shared.hear(contact(90, 95, 9.));
        shared.hear(contact(102, 109, 9.));
        shared.hear(contact(200, 190, 9.));
        shared.hear(contact(200, 201, f32::NAN));
        assert_eq!(shared.told, Some(contact(100, 104, 2.)));
        shared.given = push(2.);
        shared.hear(contact(200, 201, 1.));
        assert_eq!((shared.told, shared.given), (Some(contact(200, 201, 1.)), Push::default()));
    }

    #[test]
    fn a_contact_is_told_for_a_while() {
        let shared = Shared { copy: Some(Contact { began: 5, last: 9, push: push(1.), point: [0.; 3] }), ..Default::default() };
        assert!(shared.tell(9).is_some() && shared.tell(9 + AGAIN).is_some());
        assert_eq!(shared.tell(10 + AGAIN), None);
    }
}
