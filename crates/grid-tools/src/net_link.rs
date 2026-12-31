//! The connection of two programs in one race (row 871,
//! docs/ONLINE_RACE_PLAN.md sections 2 and 3): meeting, one clock, the common
//! start, the states of the cars, and events that must arrive. It opens no
//! socket: the caller hands in what arrived and sends what is in `out`, with
//! its own clock in seconds.
use crate::{
    contact_share::Contact,
    net_message::{Event, Message, Terms, other_version, own_version},
    remote_car::State,
    source_vehicle::{DELTA, condition::Condition},
};
use std::collections::VecDeque;

/// Answers to pings kept for the clock, and for how long, s.
const ANSWERS: usize = 32;
const ANSWERS_AGE: f64 = 15.;
/// The joining side's clock is moved by at most this share of the time passed.
const CORRECTION: f64 = 0.005;
/// Answers needed before the start is named.
const ENOUGH: usize = 6;
/// From naming the start to the start, s.
const COUNTDOWN: f64 = 3.;
/// Time between two tries of anything that waits for an answer, s.
const AGAIN: f64 = 0.1;
/// A state this far ahead of or behind the race is not believed, s.
const BELIEVED: [f64; 2] = [1., 5.];

/// The other side's clock from pings: the answer with the shortest way there
/// and back has the least room for error.
#[derive(Clone, Debug, Default)]
pub struct Clock {
    /// When it arrived, the whole way, the other clock minus ours.
    answers: VecDeque<(f64, f64, f64)>,
    applied: Option<(f64, f64)>,
}

impl Clock {
    pub fn answer(&mut self, sent: f64, other: f64, now: f64) {
        if !(0. ..5.).contains(&(now - sent)) {
            return;
        }
        self.answers.push_back((now, now - sent, other - (sent + now) / 2.));
        if self.answers.len() > ANSWERS {
            self.answers.pop_front();
        }
    }

    pub fn answers(&self) -> usize {
        self.answers.len()
    }

    /// The best answer: the whole way and the difference of the clocks, s.
    fn best(&self) -> Option<(f64, f64)> {
        self.answers.iter().min_by(|a, b| a.1.total_cmp(&b.1)).map(|&(_, trip, apart)| (trip, apart))
    }

    /// The shortest and the middle way there and back, s.
    pub fn trip(&self) -> Option<[f64; 2]> {
        let mut trips: Vec<f64> = self.answers.iter().map(|a| a.1).collect();
        trips.sort_by(f64::total_cmp);
        Some([*trips.first()?, trips[trips.len() / 2]])
    }

    /// Move towards the best answer: at once before the race, slowly in it.
    fn advance(&mut self, now: f64, racing: bool) {
        while self.answers.len() > 1 && self.answers.front().is_some_and(|a| now - a.0 > ANSWERS_AGE) {
            self.answers.pop_front();
        }
        let Some((_, best)) = self.best() else {
            return;
        };
        let apart = match self.applied {
            Some((since, apart)) if racing => {
                let most = (now - since).max(0.) * CORRECTION;
                apart + (best - apart).clamp(-most, most)
            }
            _ => best,
        };
        self.applied = Some((now, apart));
    }

    /// The other side's clock when ours shows `now`.
    pub fn other(&self, now: f64) -> f64 {
        now + self.applied.map_or(0., |(_, apart)| apart)
    }
}

/// Whether this computer keeps up with the race. One that stops for a moment
/// catches up; one that stays behind shows and sends a race long past.
#[derive(Clone, Debug, Default)]
pub struct Pace(Option<f64>);

impl Pace {
    /// More than this behind, s, for this long, s.
    const LIMIT: [f64; 2] = [2., 3.];

    /// The next tick is `late` seconds late at `now`; `true` when this side
    /// has to leave the race.
    pub fn too_slow(&mut self, late: f64, now: f64) -> bool {
        if late <= Self::LIMIT[0] {
            self.0 = None;
            return false;
        }
        now - *self.0.get_or_insert(now) > Self::LIMIT[1]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    /// Nobody there yet.
    Calling,
    /// The sides know each other and measure the clock.
    Met,
    /// Race time 0 on the host's clock.
    Set { at: f64 },
    Over(String),
}

/// Whether a tick can be news at this race time.
fn believed(tick: u32, time: f64) -> bool {
    let ahead = f64::from(tick) * f64::from(DELTA) - time;
    (-BELIEVED[1]..BELIEVED[0]).contains(&ahead)
}

pub struct Link {
    host: bool,
    terms: Terms,
    session: u32,
    stage: Stage,
    pub clock: Clock,
    /// This side can start: its race is loaded.
    loaded: bool,
    /// The host's proof for the address that the next message comes from; the
    /// joining side's proof, once it has one.
    pub proof: u32,
    /// When the host last sent a player away, and why, in the host's words.
    pub turned_away: Option<(f64, String)>,
    /// What the other side said of itself.
    pub theirs: Option<Terms>,
    /// The other side is ready.
    ready: bool,
    asked: f64,
    pinged: f64,
    heard: f64,
    number: u16,
    unconfirmed: Vec<(u16, Event)>,
    repeated: f64,
    seen: Vec<u16>,
    /// To be sent, in order.
    pub out: Vec<Vec<u8>>,
    /// Arrived for the race; the caller takes them.
    pub states: Vec<(u32, State)>,
    pub events: Vec<Event>,
    /// The other car's newest condition and its tick.
    pub condition: Option<(u32, Condition)>,
    /// What the other game says its contacts did to the own car.
    pub contacts: Vec<Contact>,
}

impl Link {
    /// The side that waits for the other one and whose clock counts.
    pub fn host(terms: Terms) -> Self {
        Self::new(true, terms, 0)
    }

    /// The side that calls; `session` should differ from run to run.
    pub fn join(terms: Terms, session: u32) -> Self {
        Self::new(false, terms, session)
    }

    fn new(host: bool, terms: Terms, session: u32) -> Self {
        Self {
            host,
            terms,
            session,
            stage: Stage::Calling,
            clock: Clock::default(),
            loaded: false,
            proof: 0,
            turned_away: None,
            theirs: None,
            ready: false,
            asked: f64::NEG_INFINITY,
            pinged: f64::NEG_INFINITY,
            heard: 0.,
            number: 0,
            unconfirmed: Vec::new(),
            repeated: f64::NEG_INFINITY,
            seen: Vec::new(),
            out: Vec::new(),
            states: Vec::new(),
            events: Vec::new(),
            condition: None,
            contacts: Vec::new(),
        }
    }

    pub fn is_host(&self) -> bool {
        self.host
    }

    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    /// Seconds since the start; negative before it.
    pub fn race_time(&self, now: f64) -> Option<f64> {
        match self.stage {
            Stage::Set { at } if self.host => Some(now - at),
            Stage::Set { at } => Some(self.clock.other(now) - at),
            _ => None,
        }
    }

    /// The race is loaded. While it was loading nobody answered: what the clock
    /// learned before says nothing about the line now.
    pub fn set_loaded(&mut self) {
        if !std::mem::replace(&mut self.loaded, true) {
            self.clock = Clock::default();
        }
    }

    /// Whether both sides know that they have met, so that each may stop
    /// answering for as long as it loads.
    pub fn acquainted(&self) -> bool {
        self.stage != Stage::Calling && self.clock.answers() >= ENOUGH
    }

    /// How long nothing has arrived, s.
    pub fn silence(&self, now: f64) -> f64 {
        now - self.heard
    }

    /// Whether everything that must arrive has.
    pub fn confirmed(&self) -> bool {
        self.unconfirmed.is_empty()
    }

    fn send(&mut self, message: &Message) {
        self.out.push(message.write(self.session));
    }

    pub fn send_car(&mut self, states: Vec<(u32, State)>) {
        self.send(&Message::Car(states));
    }

    /// Not confirmed: the caller sends it again and again.
    pub fn send_condition(&mut self, tick: u32, condition: Condition) {
        self.send(&Message::Condition { tick, condition });
    }

    /// Not confirmed either, and cumulative.
    pub fn send_contact(&mut self, contact: Contact) {
        self.send(&Message::Contact(contact));
    }

    pub fn send_event(&mut self, event: Event) {
        self.unconfirmed.push((self.number, event));
        self.number = self.number.wrapping_add(1);
        self.repeated = f64::NEG_INFINITY;
    }

    /// A message that arrived.
    pub fn receive(&mut self, bytes: &[u8], now: f64) {
        if self.stage == Stage::Calling && other_version(bytes) {
            if self.host {
                // Shorter than any question, and never answered itself.
                self.out.extend((bytes.len() > own_version().len()).then(|| own_version().to_vec()));
            } else {
                self.stage = Stage::Over("the other game is another version of DRIG".into());
            }
            return;
        }
        let Some((session, message)) = Message::read(bytes) else {
            return;
        };
        if let (true, Stage::Calling, Message::Hello { terms: theirs, proof }) = (self.host, &self.stage, &message) {
            if *proof != self.proof {
                self.out.push(Message::Check { proof: self.proof }.write(session));
                return;
            }
            // In the words of the side that reads it.
            if let Some(why) = theirs.difference(&self.terms) {
                self.turned_away = self.terms.difference(theirs).map(|why| (now, why));
                self.out.push(Message::Refused(why).write(session));
                return;
            }
            self.theirs = Some(theirs.clone());
            self.session = session;
            self.stage = Stage::Met;
        }
        if session != self.session || matches!(self.stage, Stage::Over(_)) {
            return;
        }
        let calling = self.stage == Stage::Calling;
        match message {
            Message::Hello { .. } if self.host => {
                let terms = self.terms.clone();
                self.send(&Message::Welcome(terms));
            }
            Message::Welcome(theirs) if !self.host && calling => {
                self.stage = match self.terms.difference(&theirs) {
                    Some(why) => Stage::Over(why),
                    None => Stage::Met,
                };
                self.theirs = Some(theirs);
            }
            Message::Refused(why) if !self.host && calling => self.stage = Stage::Over(why),
            Message::Check { proof } if !self.host && calling => {
                self.proof = proof;
                self.asked = f64::NEG_INFINITY;
            }
            // Nothing else counts before the sides have met.
            _ if calling => return,
            Message::Ready if self.host => self.ready = true,
            Message::Start { at } if !self.host && self.stage == Stage::Met => {
                if (0. ..2. * COUNTDOWN).contains(&(at - self.clock.other(now))) {
                    self.stage = Stage::Set { at };
                }
            }
            Message::Ping { sent } => self.send(&Message::Pong { sent, own: now }),
            Message::Pong { sent, own } => self.clock.answer(sent, own, now),
            Message::Car(states) => {
                let Some(time) = self.race_time(now) else {
                    return;
                };
                self.states.extend(states.into_iter().filter(|(tick, _)| believed(*tick, time)));
            }
            Message::Condition { tick, condition } => {
                let time = self.race_time(now);
                if time.is_some_and(|time| believed(tick, time))
                    && self.condition.as_ref().is_none_or(|(last, _)| *last < tick)
                {
                    self.condition = Some((tick, condition));
                }
            }
            Message::Contact(contact) => {
                if self.race_time(now).is_some_and(|time| believed(contact.last, time)) && self.contacts.len() < 64 {
                    self.contacts.push(contact);
                }
            }
            Message::Event { number, event } => {
                self.send(&Message::Confirm { number });
                if !self.seen.contains(&number) {
                    // A race has a handful of events.
                    if self.seen.len() < 256 {
                        self.seen.push(number);
                        self.events.push(event);
                    }
                }
            }
            Message::Confirm { number } => self.unconfirmed.retain(|(n, _)| *n != number),
            _ => return,
        }
        self.heard = now;
    }

    /// Say again what has no answer, ping, and keep the clock.
    pub fn update(&mut self, now: f64) {
        let racing = matches!(self.stage, Stage::Set { .. });
        self.clock.advance(now, racing);
        if matches!(self.stage, Stage::Over(_)) {
            return;
        }
        if now - self.asked >= AGAIN {
            self.asked = now;
            match self.stage {
                Stage::Calling if !self.host => {
                    let terms = self.terms.clone();
                    let proof = self.proof;
                    self.send(&Message::Hello { terms, proof });
                }
                Stage::Met if self.host => {
                    if self.loaded && self.ready && self.clock.answers() >= ENOUGH {
                        self.stage = Stage::Set { at: now + COUNTDOWN };
                    }
                }
                Stage::Met if self.loaded && self.clock.answers() >= ENOUGH => self.send(&Message::Ready),
                Stage::Set { at } if self.host && now < at => self.send(&Message::Start { at }),
                _ => {}
            }
        }
        let often = if self.clock.answers() < ANSWERS / 2 { AGAIN } else { 0.5 };
        if self.stage != Stage::Calling && now - self.pinged >= often {
            self.pinged = now;
            self.send(&Message::Ping { sent: now });
        }
        if !self.unconfirmed.is_empty() && now - self.repeated >= AGAIN {
            self.repeated = now;
            for (number, event) in self.unconfirmed.clone() {
                self.send(&Message::Event { number, event });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms() -> Terms {
        Terms { program: "1".into(), route: "r".into(), car: "c".into(), laps: 1, files: 1, damage: false, share: true, heat: Default::default(), aids: String::new(), name: String::new(), look: String::new() }
    }

    struct Random(u64);

    impl Random {
        fn next(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    /// Two sides, each with its own clock, and a line between them.
    struct Pair {
        sides: [Link; 2],
        /// Arrival in true time, to whom, what.
        line: Vec<(f64, usize, Vec<u8>)>,
        /// Until this true time a side loads and hears nothing.
        busy: [f64; 2],
        random: Random,
        /// One way to the host and from it, s, and the share lost.
        ways: [f64; 2],
        jitter: f64,
        loss: f64,
        /// The joining side's clock: difference and how much faster it runs.
        off: f64,
        fast: f64,
        time: f64,
    }

    impl Pair {
        fn new(ways: [f64; 2], jitter: f64, loss: f64) -> Self {
            let mut sides = [Link::host(terms()), Link::join(terms(), 77)];
            sides.iter_mut().for_each(Link::set_loaded);
            // As the socket's side gives it for the joining side's address.
            sides[0].proof = 9;
            Self {
                sides,
                line: Vec::new(),
                busy: [0.; 2],
                random: Random(0x5eed),
                ways,
                jitter,
                loss,
                off: 1000.5,
                fast: 50e-6,
                time: 0.,
            }
        }

        fn clock(&self, side: usize) -> f64 {
            if side == 0 { self.time } else { self.off + self.time * (1. + self.fast) }
        }

        fn run(&mut self, seconds: f64) {
            let end = self.time + seconds;
            while self.time < end {
                self.time += 0.004;
                for side in 0..2 {
                    if self.time < self.busy[side] {
                        continue;
                    }
                    let now = self.clock(side);
                    let (due, later) = std::mem::take(&mut self.line)
                        .into_iter()
                        .partition::<Vec<_>, _>(|m| m.1 == side && m.0 <= self.time);
                    self.line = later;
                    due.iter().for_each(|m| self.sides[side].receive(&m.2, now));
                    self.sides[side].update(now);
                    for bytes in std::mem::take(&mut self.sides[side].out) {
                        let (lost, shift) = (self.random.next(), self.random.next());
                        if lost >= self.loss {
                            let arrival = self.time + self.ways[1 - side] + shift * self.jitter;
                            self.line.push((arrival, 1 - side, bytes));
                        }
                    }
                }
            }
        }

        /// How far apart the two sides see the race, s.
        fn apart(&self) -> f64 {
            let [a, b] = [0, 1].map(|s| self.sides[s].race_time(self.clock(s)).unwrap());
            (a - b).abs()
        }
    }

    #[test]
    fn both_start_together_over_a_bad_line() {
        let mut pair = Pair::new([0.05, 0.05], 0.04, 0.2);
        pair.run(8.);
        assert!(pair.apart() < 0.015, "{}", pair.apart());
        // The clocks drift by 50 millionths: 30 ms in ten minutes.
        let mut worst = 0f64;
        for _ in 0..600 {
            pair.run(1.);
            worst = worst.max(pair.apart());
        }
        assert!(worst < 0.015, "{worst}");
    }

    /// They meet, load for different times without a word, and start together.
    #[test]
    fn sides_that_met_before_loading_start_together() {
        let mut pair = Pair::new([0.05, 0.05], 0.04, 0.2);
        pair.sides.iter_mut().for_each(|s| s.loaded = false);
        pair.run(3.);
        assert!(pair.sides.iter().all(|s| s.acquainted() && s.theirs.is_some()));
        pair.busy = [pair.time + 20., pair.time + 47.];
        pair.run(20.);
        pair.sides[0].set_loaded();
        pair.run(27.);
        assert_eq!(*pair.sides[0].stage(), Stage::Met);
        pair.sides[1].set_loaded();
        pair.run(5.);
        assert!(pair.apart() < 0.03, "{}", pair.apart());
    }

    /// Unequal ways cannot be seen from either side: the error is half of the
    /// difference and no more.
    #[test]
    fn unequal_ways_cost_half_their_difference() {
        let mut pair = Pair::new([0.08, 0.02], 0., 0.);
        pair.run(8.);
        assert!((pair.apart() - 0.03).abs() < 0.002, "{}", pair.apart());
    }

    #[test]
    fn events_arrive_once_and_wrong_states_are_dropped() {
        let mut pair = Pair::new([0.05, 0.05], 0.04, 0.3);
        pair.run(10.);
        pair.sides[1].send_event(Event::Finished { seconds: 5. });
        pair.sides[1].send_event(Event::Left);
        pair.run(3.);
        assert!(pair.sides[1].confirmed());
        let mut events = std::mem::take(&mut pair.sides[0].events);
        events.sort_by_key(|e| *e == Event::Left);
        assert_eq!(events, [Event::Finished { seconds: 5. }, Event::Left]);

        let mut state = State {
            pose: [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.]],
            linear: [0.; 3],
            angular: [0.; 3],
            controls: Default::default(),
            direct: false,
            reverse: false,
            gear: 0,
        };
        state.linear[0] = 1.;
        let now = pair.clock(0);
        let tick = (pair.sides[0].race_time(now).unwrap() / f64::from(DELTA)) as u32;
        let car = |ticks: &[u32], session| Message::Car(ticks.iter().map(|&t| (t, state)).collect()).write(session);
        pair.sides[0].states.clear();
        pair.sides[0].receive(&car(&[tick, tick + 1000, 0], 77), now);
        pair.sides[0].receive(&car(&[tick], 78), now);
        assert_eq!(pair.sides[0].states.iter().map(|s| s.0).collect::<Vec<_>>(), [tick]);
    }

    #[test]
    fn a_stop_is_forgiven_and_slowness_is_not() {
        let mut pace = Pace::default();
        // Ten seconds asleep, then caught up within one.
        assert!(!pace.too_slow(10., 20.));
        assert!(!pace.too_slow(3., 20.8));
        assert!(!pace.too_slow(0.1, 21.));
        assert!(!pace.too_slow(2.5, 30.));
        assert!(!pace.too_slow(2.6, 32.9));
        assert!(pace.too_slow(2.7, 33.1));
    }

    /// Nobody starts before both have loaded.
    #[test]
    fn the_start_waits_for_the_slower_side() {
        for slow in [0, 1] {
            let mut pair = Pair::new([0.01, 0.01], 0., 0.);
            pair.sides[slow].loaded = false;
            pair.run(20.);
            assert!(pair.sides.iter().all(|s| s.stage == Stage::Met));
            pair.sides[slow].loaded = true;
            pair.run(4.);
            assert!(pair.sides.iter().all(|s| matches!(s.stage, Stage::Set { .. })));
        }
    }

    #[test]
    fn different_terms_end_the_attempt() {
        let mut pair = Pair::new([0.01, 0.01], 0., 0.);
        pair.sides[1].terms.laps = 9;
        pair.run(1.);
        assert_eq!(pair.sides[0].stage, Stage::Calling);
        assert_eq!(pair.sides[1].stage, Stage::Over("the number of laps differs: here 9, there 1".into()));
    }
}
