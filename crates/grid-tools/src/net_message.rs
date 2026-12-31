//! What two programs of one race say to each other (row 871,
//! docs/ONLINE_RACE_PLAN.md section 2): little-endian, a mark, the version and
//! the number of the session in front. Reading trusts nothing: a message that
//! is cut, too long, unknown or holds a value out of range is `None`.
use crate::{
    contact_share::{Contact, Push},
    loose_parts,
    race::Out,
    remote_car::State,
    source_vehicle::{
        Controls,
        condition::{Condition, LEVELS},
    },
};

const MARK: [u8; 4] = *b"DRIG";
/// Programs of different versions do not race each other. Every version keeps
/// the mark and its number in front, so that the other one can say so.
const VERSION: u8 = 6;
/// No message is longer.
pub const LONGEST: usize = 640;
/// Most states of a car in one message.
pub const STATES: usize = 4;
const LONGEST_TEXT: usize = 96;
/// Reasons to be out, in the order of their numbers in a message.
const OUT: [Out; 4] = [Out::Retired, Out::Wrecked, Out::Stopped, Out::Disqualified];
/// More parts has no car.
const PARTS: usize = 64;
/// Farther from the origin lies no track, m.
const FARTHEST: f32 = 100_000.;
/// Steps of the velocities sent, m/s and rad/s.
const LINEAR: f32 = 0.01;
const ANGULAR: f32 = 0.001;
/// Step of the point of a contact, m, and how far from its centre no car is
/// touched, m.
const POINT: f32 = 1. / 1024.;
const FARTHEST_POINT: f32 = 6.;

/// What has to be the same on both sides. The physics of the copy must be the
/// physics of its owner's car.
#[derive(Clone, Debug, PartialEq)]
pub struct Terms {
    pub program: String,
    pub route: String,
    pub car: String,
    pub laps: u8,
    /// Checksum of the game files that the physics reads.
    pub files: u64,
    /// Whether cars take damage.
    pub damage: bool,
    /// A touch that only one game saw pushes both cars (`contact_share`).
    pub share: bool,
    /// Tyre temperature and brake fade (docs/HEAT_MODEL.md), for both cars.
    pub heat: crate::heat::Options,
    /// The driving aids of the sender's car, for its copy; may differ.
    pub aids: String,
    /// The sender's name, empty without one; may differ.
    pub name: String,
    /// The paint and race number of the sender's car; may differ.
    pub look: String,
}

impl Terms {
    /// The first difference, in words for the player.
    pub fn difference(&self, other: &Self) -> Option<String> {
        let differ = |what: &str, a: &dyn std::fmt::Display, b: &dyn std::fmt::Display| {
            Some(format!("{what} differs: here {a}, there {b}"))
        };
        let on = |option: bool| if option { "on" } else { "off" };
        if self.program != other.program {
            differ("the program version", &self.program, &other.program)
        } else if self.route != other.route {
            differ("the route", &self.route, &other.route)
        } else if self.car != other.car {
            differ("the car", &self.car, &other.car)
        } else if self.laps != other.laps {
            differ("the number of laps", &self.laps, &other.laps)
        } else if self.damage != other.damage {
            differ("the damage option", &on(self.damage), &on(other.damage))
        } else if self.share != other.share {
            differ("the rule for light touches", &on(self.share), &on(other.share))
        } else if self.heat.tyres != other.heat.tyres {
            differ("the tyre temperature option", &on(self.heat.tyres), &on(other.heat.tyres))
        } else if self.heat.brakes != other.heat.brakes {
            differ("the brake fade option", &on(self.heat.brakes), &on(other.heat.brakes))
        } else if self.files != other.files {
            Some("the game files of the car or the route differ".into())
        } else {
            None
        }
    }
}

/// What must arrive: sent again until confirmed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The sender's car completed its last lap this long after the start, s.
    Finished { seconds: f64 },
    /// Out of the race, for this reason.
    Out(Out),
    /// The sender leaves the race.
    Left,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    /// The joining player's first word; `proof` is what [`Self::Check`] gave.
    /// As long as any answer to it: nobody can use a host to send more to a
    /// third computer than was sent to the host.
    Hello { terms: Terms, proof: u32 },
    /// To a caller not known yet: its address is its own if this comes back.
    Check { proof: u32 },
    Welcome(Terms),
    Refused(String),
    /// Loaded, and the clock is known.
    Ready,
    /// Race time 0 on the host's clock, s.
    Start { at: f64 },
    Ping { sent: f64 },
    /// The ping's time and the answering side's own clock.
    Pong { sent: f64, own: f64 },
    /// States of the sender's car after these ticks.
    Car(Vec<(u32, State)>),
    Event { number: u16, event: Event },
    Confirm { number: u16 },
    /// What is broken on the sender's car after this tick.
    Condition { tick: u32, condition: Condition },
    /// What a contact in the sender's world did to its copy of the receiver's car.
    Contact(Contact),
    /// Before the race (`crate::net_lobby`): a player asks for it. Long and
    /// with a proof like [`Self::Hello`].
    Ask { name: String, ready: bool, going: bool, proof: u32 },
    /// The race that the host offers; its files are not compared yet.
    Offer { terms: Terms, ready: bool, going: bool },
}

struct Writer(Vec<u8>);

impl Writer {
    fn put<const N: usize>(&mut self, bytes: [u8; N]) {
        self.0.extend_from_slice(&bytes);
    }
    fn text(&mut self, text: &str) {
        let mut end = text.len().min(LONGEST_TEXT);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        self.put([end as u8]);
        self.0.extend_from_slice(&text.as_bytes()[..end]);
    }
    /// As a whole number of `step`s.
    fn steps(&mut self, value: f32, step: f32) {
        self.put(((value / step).round() as i16).to_le_bytes());
    }
    fn terms(&mut self, terms: &Terms) {
        self.text(&terms.program);
        self.text(&terms.route);
        self.text(&terms.car);
        self.put([terms.laps]);
        self.put(terms.files.to_le_bytes());
        self.put([terms.damage, terms.share, terms.heat.tyres, terms.heat.brakes].map(u8::from));
        self.text(&terms.aids);
        self.text(&terms.name);
        self.text(&terms.look);
    }
    fn state(&mut self, tick: u32, state: &State) {
        self.put(tick.to_le_bytes());
        for v in state.position() {
            self.put(v.to_le_bytes());
        }
        let turn = grid_world::pose::quaternion(&state.pose);
        for (values, step) in [(&turn[..], 1. / 32767.), (&state.linear, LINEAR), (&state.angular, ANGULAR)] {
            for &v in values {
                self.steps(v, step);
            }
        }
        let c = &state.controls;
        self.steps(c.steering.clamp(-1., 1.), 1. / 32767.);
        self.put([c.throttle, c.brake].map(|v| (v.clamp(0., 1.) * 255.).round() as u8));
        let flags = u8::from(c.handbrake) | (u8::from(state.direct) << 1) | (u8::from(state.reverse) << 2);
        self.put([flags | (state.gear.min(9) << 3)]);
    }
    fn condition(&mut self, c: &Condition) {
        self.put(c.levels);
        self.put([c.status, c.wheel, c.flat, c.lost]);
        let parts = &c.parts[..c.parts.len().min(PARTS)];
        self.put([parts.len() as u8]);
        for four in parts.chunks(4) {
            self.put([four.iter().enumerate().map(|(i, part)| (*part as u8) << (2 * i)).sum()]);
        }
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (first, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*first)
    }
    fn byte(&mut self) -> Option<u8> {
        self.take::<1>().map(|b| b[0])
    }
    fn number(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }
    fn tick(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }
    fn time(&mut self) -> Option<f64> {
        self.take().map(f64::from_le_bytes).filter(|t| t.is_finite() && t.abs() < 1e9)
    }
    fn steps(&mut self, step: f32) -> Option<f32> {
        self.take().map(|b| f32::from(i16::from_le_bytes(b)) * step)
    }
    fn three(&mut self, step: f32) -> Option<[f32; 3]> {
        Some([self.steps(step)?, self.steps(step)?, self.steps(step)?])
    }
    fn text(&mut self) -> Option<String> {
        let length = usize::from(self.byte()?);
        if length > LONGEST_TEXT || length > self.0.len() {
            return None;
        }
        let (text, rest) = self.0.split_at(length);
        self.0 = rest;
        // Shown to the player: nothing that steers a terminal.
        std::str::from_utf8(text).ok().filter(|t| !t.chars().any(char::is_control)).map(str::to_string)
    }
    fn terms(&mut self) -> Option<Terms> {
        Some(Terms {
            program: self.text()?,
            route: self.text()?,
            car: self.text()?,
            laps: self.byte()?,
            files: self.take().map(u64::from_le_bytes)?,
            damage: self.yes()?,
            share: self.yes()?,
            heat: crate::heat::Options { tyres: self.yes()?, brakes: self.yes()? },
            aids: self.text()?,
            name: self.text()?,
            look: self.text()?,
        })
    }
    fn contact(&mut self) -> Option<Contact> {
        let (began, last) = (self.tick()?, self.tick()?);
        let mut v = [0f32; 6];
        for v in &mut v {
            *v = self.take().map(f32::from_le_bytes).filter(|v| v.abs() < 1000.)?;
        }
        let [a, b, c, d, e, f] = v;
        let mut point = [0f32; 3];
        for p in &mut point {
            *p = f32::from(i16::from_le_bytes(self.take()?)) * POINT;
        }
        let push = Push { linear: [a, b, c], angular: [d, e, f] };
        (began <= last && point.iter().all(|p| p.abs() <= FARTHEST_POINT)).then_some(Contact { began, last, push, point })
    }
    fn yes(&mut self) -> Option<bool> {
        Some(self.byte().filter(|b| *b < 2)? == 1)
    }
    fn state(&mut self) -> Option<(u32, State)> {
        let tick = self.tick()?;
        let mut position = [0.; 3];
        for p in &mut position {
            *p = self.take().map(f32::from_le_bytes).filter(|v| v.abs() < FARTHEST)?;
        }
        let mut q = [0f32; 4];
        for v in &mut q {
            *v = self.steps(1. / 32767.)?;
        }
        let size = q.iter().map(|v| v * v).sum::<f32>().sqrt();
        if !(0.99..1.01).contains(&size) {
            return None;
        }
        let axes = grid_world::joint_template::quaternion_matrix(q.map(|v| v / size));
        let row = |r: usize| [axes[r][0], axes[r][1], axes[r][2], 0.];
        let (linear, angular) = (self.three(LINEAR)?, self.three(ANGULAR)?);
        let steering = self.steps(1. / 32767.)?.clamp(-1., 1.);
        let [throttle, brake] = self.take::<2>()?.map(|v| f32::from(v) / 255.);
        let flags = self.byte().filter(|f| f >> 3 <= 9)?;
        let state = State {
            pose: [row(0), row(1), row(2), [position[0], position[1], position[2], 1.]],
            linear,
            angular,
            controls: Controls { throttle, brake, steering, handbrake: flags & 1 != 0 },
            direct: flags & 2 != 0,
            reverse: flags & 4 != 0,
            gear: flags >> 3,
        };
        Some((tick, state))
    }
    fn condition(&mut self) -> Option<Condition> {
        use loose_parts::State::{Attached, Detached, Loose};
        let levels = self.take::<LEVELS>()?;
        let [status, wheel, flat, lost] = self.take()?;
        if status > 7 || wheel > 3 || flat > 15 || lost > 15 {
            return None;
        }
        let count = usize::from(self.byte()?);
        if count > PARTS {
            return None;
        }
        let mut parts = Vec::with_capacity(count);
        while parts.len() < count {
            let mut four = self.byte()?;
            for _ in 0..4 {
                let state = [Attached, Loose, Detached].get(usize::from(four & 3))?;
                if parts.len() < count {
                    parts.push(*state);
                } else if *state != Attached {
                    return None;
                }
                four >>= 2;
            }
        }
        Some(Condition { levels, status, wheel, flat, lost, parts })
    }
}

impl Message {
    pub fn write(&self, session: u32) -> Vec<u8> {
        let mut w = Writer(Vec::with_capacity(160));
        w.put(MARK);
        w.put([VERSION]);
        w.put(session.to_le_bytes());
        match self {
            Self::Hello { terms, proof } => {
                w.put([0]);
                w.terms(terms);
                w.put(proof.to_le_bytes());
            }
            Self::Welcome(terms) => {
                w.put([1]);
                w.terms(terms);
            }
            Self::Refused(why) => {
                w.put([2]);
                w.text(why);
            }
            Self::Ready => w.put([3]),
            Self::Start { at } => {
                w.put([4]);
                w.put(at.to_le_bytes());
            }
            Self::Ping { sent } => {
                w.put([5]);
                w.put(sent.to_le_bytes());
            }
            Self::Pong { sent, own } => {
                w.put([6]);
                w.put(sent.to_le_bytes());
                w.put(own.to_le_bytes());
            }
            Self::Car(states) => {
                let states = &states[..states.len().min(STATES)];
                w.put([7, states.len() as u8]);
                states.iter().for_each(|(tick, state)| w.state(*tick, state));
            }
            Self::Event { number, event } => {
                w.put([8]);
                w.put(number.to_le_bytes());
                let (kind, seconds) = match event {
                    Event::Finished { seconds } => (0, *seconds),
                    Event::Left => (1, 0.),
                    Event::Out(why) => (2 + OUT.iter().position(|o| o == why).unwrap_or(0) as u8, 0.),
                };
                w.put([kind]);
                w.put(seconds.to_le_bytes());
            }
            Self::Confirm { number } => {
                w.put([9]);
                w.put(number.to_le_bytes());
            }
            Self::Condition { tick, condition } => {
                w.put([10]);
                w.put(tick.to_le_bytes());
                w.condition(condition);
            }
            Self::Ask { name, ready, going, proof } => {
                w.put([11]);
                w.text(name);
                w.put([u8::from(*ready), u8::from(*going)]);
                w.put(proof.to_le_bytes());
            }
            Self::Offer { terms, ready, going } => {
                w.put([12]);
                w.terms(terms);
                w.put([u8::from(*ready), u8::from(*going)]);
            }
            Self::Check { proof } => {
                w.put([13]);
                w.put(proof.to_le_bytes());
            }
            Self::Contact(contact) => {
                w.put([14]);
                w.put(contact.began.to_le_bytes());
                w.put(contact.last.to_le_bytes());
                contact.push.linear.iter().chain(&contact.push.angular).for_each(|v| w.put(v.to_le_bytes()));
                contact.point.iter().for_each(|&v| w.steps(v, POINT));
            }
        }
        if self.is_question() {
            let length = w.0.len().max(LONGEST);
            w.0.resize(length, 0);
        }
        w.0
    }

    /// Filled up to [`LONGEST`].
    fn is_question(&self) -> bool {
        matches!(self, Self::Hello { .. } | Self::Ask { .. })
    }

    /// The session's number and the message.
    pub fn read(bytes: &[u8]) -> Option<(u32, Self)> {
        let mut r = Reader(bytes);
        if bytes.len() > LONGEST || r.take()? != MARK || r.byte()? != VERSION {
            return None;
        }
        let session = r.tick()?;
        let message = match r.byte()? {
            0 => Self::Hello { terms: r.terms()?, proof: r.tick()? },
            1 => Self::Welcome(r.terms()?),
            2 => Self::Refused(r.text()?),
            3 => Self::Ready,
            4 => Self::Start { at: r.time()? },
            5 => Self::Ping { sent: r.time()? },
            6 => Self::Pong { sent: r.time()?, own: r.time()? },
            7 => {
                let count = usize::from(r.byte()?);
                if !(1..=STATES).contains(&count) {
                    return None;
                }
                Self::Car((0..count).map(|_| r.state()).collect::<Option<_>>()?)
            }
            8 => {
                let (number, kind, seconds) = (r.number()?, r.byte()?, r.time()?);
                let event = match kind {
                    0 if seconds > 0. => Event::Finished { seconds },
                    1 => Event::Left,
                    0 => return None,
                    _ => Event::Out(*OUT.get(usize::from(kind) - 2)?),
                };
                Self::Event { number, event }
            }
            9 => Self::Confirm { number: r.number()? },
            10 => Self::Condition { tick: r.tick()?, condition: r.condition()? },
            11 => Self::Ask { name: r.text()?, ready: r.yes()?, going: r.yes()?, proof: r.tick()? },
            12 => Self::Offer { terms: r.terms()?, ready: r.yes()?, going: r.yes()? },
            13 => Self::Check { proof: r.tick()? },
            14 => Self::Contact(r.contact()?),
            _ => return None,
        };
        let whole = if message.is_question() {
            bytes.len() == LONGEST && r.0.iter().all(|b| *b == 0)
        } else {
            r.0.is_empty()
        };
        whole.then_some((session, message))
    }
}

/// Written by a program that speaks another version of this.
pub fn other_version(bytes: &[u8]) -> bool {
    bytes.starts_with(&MARK) && bytes.get(MARK.len()).is_some_and(|v| *v != VERSION)
}

/// What a host answers to that. It is no message, and shorter than any.
pub fn own_version() -> [u8; 5] {
    let [a, b, c, d] = MARK;
    [a, b, c, d, VERSION]
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use grid_math::SimMath;

    fn terms() -> Terms {
        Terms { program: "0.2".into(), route: "tracks/a/b/c".into(), car: "bmw".into(), laps: 2, files: 7 << 40, damage: true, share: true, heat: crate::heat::Options { tyres: true, brakes: false }, aids: "tcs=on".into(), name: "Женя".into(), look: "livery=03;number=7".into() }
    }

    fn state() -> State {
        let (sin, cos) = 0.7f32.sim_sin_cos();
        State {
            pose: [[cos, 0., -sin, 0.], [0., 1., 0., 0.], [sin, 0., cos, 0.], [-812.34, 21.5, 1290.1, 1.]],
            linear: [41.237, -1.02, -63.9],
            angular: [0.013, -1.72, 3.1],
            controls: Controls { throttle: 1., brake: 0.4, steering: -0.33, handbrake: true },
            direct: true,
            reverse: false,
            gear: 9,
        }
    }

    fn condition() -> Condition {
        use loose_parts::State::{Attached, Detached, Loose};
        Condition {
            levels: std::array::from_fn(|k| 13 * k as u8),
            status: 4,
            wheel: 2,
            flat: 0b0100,
            lost: 0b1000,
            parts: [Loose, Attached, Detached, Attached, Attached, Detached].into(),
        }
    }

    pub(crate) fn all() -> Vec<Message> {
        vec![
            Message::Hello { terms: terms(), proof: 5 },
            Message::Welcome(terms()),
            Message::Refused("the car differs".into()),
            Message::Ready,
            Message::Start { at: 12.25 },
            Message::Ping { sent: 1.5 },
            Message::Pong { sent: 1.5, own: 900.125 },
            Message::Car(vec![(77, state()); STATES]),
            Message::Event { number: 3, event: Event::Finished { seconds: 87.216 } },
            Message::Event { number: 4, event: Event::Left },
            Message::Event { number: 5, event: Event::Out(Out::Retired) },
            Message::Event { number: 6, event: Event::Out(Out::Disqualified) },
            Message::Confirm { number: 65535 },
            Message::Condition { tick: 1200, condition: condition() },
            Message::Ask { name: "Женя".into(), ready: true, going: false, proof: 77 },
            Message::Check { proof: u32::MAX },
            Message::Contact(Contact {
                began: 900,
                last: 917,
                push: Push { linear: [1.5, -0.25, 3.], angular: [0., -0.75, 0.] },
                point: [0.75, 0.25, -2.],
            }),
            Message::Offer { terms: terms(), ready: false, going: true },
        ]
    }

    #[test]
    fn every_message_comes_back() {
        for message in all() {
            let bytes = message.write(9);
            assert!(bytes.len() <= LONGEST);
            let (session, back) = Message::read(&bytes).unwrap();
            assert_eq!(session, 9);
            let Message::Car(states) = &back else {
                assert_eq!(back, message);
                continue;
            };
            let (tick, got) = states[STATES - 1];
            let sent = state();
            assert_eq!((tick, got.position(), got.controls.handbrake), (77, sent.position(), true));
            assert_eq!((got.direct, got.reverse, got.controls.throttle), (true, false, 1.));
            for k in 0..3 {
                assert!((got.linear[k] - sent.linear[k]).abs() < 0.006, "{got:?}");
                assert!((got.angular[k] - sent.angular[k]).abs() < 0.0006, "{got:?}");
                for r in 0..3 {
                    assert!((got.pose[r][k] - sent.pose[r][k]).abs() < 1e-4, "{got:?}");
                }
            }
            assert!((got.controls.steering + 0.33).abs() < 1e-4 && (got.controls.brake - 0.4).abs() < 0.003);
        }
    }

    #[test]
    fn cut_long_and_wrong_messages_are_nothing() {
        for message in all() {
            let bytes = message.write(9);
            for end in 0..bytes.len() {
                assert_eq!(Message::read(&bytes[..end]), None, "{message:?} cut at {end}");
            }
            assert_eq!(Message::read(&[&bytes[..], &[0]].concat()), None);
        }
        let mut wrong = state();
        wrong.pose[3][0] = f32::NAN;
        assert_eq!(Message::read(&Message::Car(vec![(1, wrong)]).write(0)), None);
        assert_eq!(Message::read(&Message::Start { at: f64::INFINITY }.write(0)), None);
        let contact = |began, x, far| Message::Contact(Contact {
            began,
            last: 9,
            push: Push { linear: [x, 0., 0.], angular: [0.; 3] },
            point: [0., 0., far],
        });
        assert!(Message::read(&contact(1, 1., 2.).write(0)).is_some());
        assert_eq!(Message::read(&contact(1, f32::NAN, 2.).write(0)), None);
        assert_eq!(Message::read(&contact(10, 1., 2.).write(0)), None);
        assert_eq!(Message::read(&contact(1, 1., 30.).write(0)), None);
        assert_eq!(Message::read(&Message::Refused("\u{1b}[2J".into()).write(0)), None);
    }

    /// Any bytes are read without a panic, and what is read is usable.
    #[test]
    fn random_bytes_do_no_harm() {
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for _ in 0..200_000 {
            let messages = all();
            let mut bytes = messages[next() as usize % messages.len()].write(9);
            for _ in 0..=next() % 4 {
                let at = next() as usize % bytes.len();
                bytes[at] = next() as u8;
            }
            if let Some((_, Message::Car(states))) = Message::read(&bytes) {
                for (_, s) in states {
                    assert!(s.pose.iter().flatten().chain(&s.linear).chain(&s.angular).all(|v| v.is_finite()));
                }
            }
        }
    }

    #[test]
    fn a_difference_is_named() {
        assert_eq!(terms().difference(&terms()), None);
        let other = Terms { car: "audi".into(), files: 1, ..terms() };
        assert_eq!(terms().difference(&other).unwrap(), "the car differs: here bmw, there audi");
        let other = Terms { share: false, ..terms() };
        assert_eq!(terms().difference(&other).unwrap(), "the rule for light touches differs: here on, there off");
        let heat = |tyres, brakes| Terms { heat: crate::heat::Options { tyres, brakes }, ..terms() };
        assert_eq!(terms().difference(&heat(false, false)).unwrap(), "the tyre temperature option differs: here on, there off");
        assert_eq!(terms().difference(&heat(true, true)).unwrap(), "the brake fade option differs: here off, there on");
    }
}
