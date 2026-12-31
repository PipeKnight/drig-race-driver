//! Before an online race (row 871): one player offers a race, the other one
//! asks for it by address, and both say that they are ready. Then both leave
//! this room, and the race's own connection (`crate::net_link`) takes over at
//! the same address.
//!
//! Anybody can write to a host. A caller gets a place only after it sent back
//! what the host sent to its address, one player at a time; before that every
//! question gets at most one answer, and no longer one. Nothing that arrives
//! names a file or a command: the page looks the race up in its own lists.
use crate::{
    net_message::{LONGEST, Message, Terms, other_version, own_version},
    net_session::proof,
};
use std::{
    hash::RandomState,
    net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket},
};

/// Where a host waits unless told otherwise.
pub const PORT: u16 = 45000;
/// Between two messages, s. The host only answers, and no faster than this.
const AGAIN: f64 = 0.1;
/// Without a word for this long the other player is gone, s.
const SILENCE: f64 = 3.;
/// The host waits this long for the word that the other side goes too, s.
const GOING: f64 = 2.;

/// `A.B.C.D` or `A.B.C.D:PORT` of one computer.
pub fn address(text: &str) -> Option<SocketAddr> {
    let text = text.trim();
    let address: SocketAddr = text
        .parse()
        .ok()
        .or_else(|| Some(SocketAddr::from((text.parse::<Ipv4Addr>().ok()?, PORT))))?;
    one_computer(address).then_some(address)
}

/// Whether an address can be called: not a group, not "any".
pub fn one_computer(address: SocketAddr) -> bool {
    let group = match address.ip() {
        IpAddr::V4(ip) => ip.is_multicast() || ip.is_broadcast(),
        IpAddr::V6(ip) => ip.is_multicast(),
    };
    !group && !address.ip().is_unspecified() && address.port() != 0
}

/// This computer's address in its own network. Nothing is sent: the system
/// only looks up which way it would go.
pub fn own_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    // An address kept free for documentation (RFC 5737).
    socket.connect("192.0.2.1:9").ok()?;
    Some(socket.local_addr().ok()?.ip()).filter(|ip| !ip.is_unspecified())
}

/// What the other player said.
#[derive(Clone, Debug, PartialEq)]
pub struct Other {
    pub name: String,
    pub ready: bool,
}

pub struct Lobby {
    socket: UdpSocket,
    host: bool,
    /// The host's race; for the other side what it was offered.
    terms: Option<Terms>,
    program: String,
    name: String,
    session: u32,
    address: Option<SocketAddr>,
    other: Option<Other>,
    ready: bool,
    refused: Option<String>,
    heard: f64,
    said: f64,
    going: Option<f64>,
    /// The other side goes too.
    confirmed: bool,
    /// Makes the proof of every address, different in every room.
    keys: RandomState,
    /// The joining side's proof, once the host gave it one.
    proof: u32,
    /// The host owes an answer.
    asked: bool,
}

impl Lobby {
    /// Offer the race of `terms` at `here`.
    pub fn host(here: SocketAddr, terms: Terms) -> std::io::Result<Self> {
        let (program, name) = (terms.program.clone(), terms.name.clone());
        Self::new(here, None, Some(terms), program, name, 0)
    }

    /// Ask at `there`; `session` should differ from call to call.
    pub fn join(there: SocketAddr, program: &str, name: &str, session: u32) -> std::io::Result<Self> {
        Self::new(any_for(there), Some(there), None, program.into(), name.into(), session)
    }

    fn new(
        here: SocketAddr,
        address: Option<SocketAddr>,
        terms: Option<Terms>,
        program: String,
        name: String,
        session: u32,
    ) -> std::io::Result<Self> {
        let socket = UdpSocket::bind(here)?;
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket,
            host: terms.is_some(),
            terms,
            program,
            name,
            session,
            address,
            other: None,
            ready: false,
            refused: None,
            heard: 0.,
            said: f64::NEG_INFINITY,
            going: None,
            confirmed: false,
            keys: RandomState::new(),
            proof: 0,
            asked: false,
        })
    }

    /// The race that the host offers.
    pub fn terms(&self) -> Option<&Terms> {
        self.terms.as_ref()
    }

    pub fn other(&self) -> Option<&Other> {
        self.other.as_ref()
    }

    /// Where the other player is.
    pub fn other_ip(&self) -> Option<IpAddr> {
        self.other.as_ref().and(self.address).map(|address| address.ip())
    }

    /// Why there will be no race, in the words of this side.
    pub fn refused(&self) -> Option<&str> {
        self.refused.as_deref()
    }

    pub fn ready(&self) -> bool {
        self.ready
    }

    /// Only with somebody there.
    pub fn set_ready(&mut self, ready: bool) {
        self.ready = ready && self.other.is_some();
    }

    /// Both are ready, and the other side knows it: leave for the race.
    pub fn goes(&self, now: f64) -> bool {
        self.going.is_some_and(|since| !self.host || self.confirmed || now - since > GOING)
    }

    /// Take what has arrived and say what is due.
    pub fn update(&mut self, now: f64) {
        let mut bytes = [0; LONGEST + 1];
        // Bounded, so that a flood cannot hold up the menu.
        for _ in 0..64 {
            match self.socket.recv_from(&mut bytes) {
                Ok((n, from)) => {
                    self.take(&bytes[..n], from, now);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                // Windows reports here that nobody listens there yet.
                Err(_) => {}
            }
        }
        if self.going.is_none() && self.other.is_some() && now - self.heard > SILENCE {
            self.other = None;
            self.ready = false;
        }
        if self.host && self.going.is_none() && self.ready && self.other.as_ref().is_some_and(|o| o.ready) {
            self.going = Some(now);
        }
        if now - self.said >= AGAIN && (!self.host || self.asked) {
            self.asked = false;
            self.said = now;
            self.say();
        }
    }

    fn take(&mut self, bytes: &[u8], from: SocketAddr, now: f64) {
        if other_version(bytes) {
            if self.host && self.other.is_none() && bytes.len() > own_version().len() {
                let _ = self.socket.send_to(&own_version(), from);
            } else if !self.host && self.other.is_none() && self.address == Some(from) {
                self.refused = Some("The host has another version of DRIG. Both need the same".into());
            }
            return;
        }
        let Some((session, message)) = Message::read(bytes) else {
            return;
        };
        match message {
            Message::Ask { name, ready, going, proof: given } if self.host => {
                let known = self.address == Some(from) && self.session == session;
                if self.other.is_some() || self.going.is_some() {
                    if !known {
                        return;
                    }
                } else if given != proof(&self.keys, from) {
                    let check = Message::Check { proof: proof(&self.keys, from) };
                    let _ = self.socket.send_to(&check.write(session), from);
                    return;
                }
                self.asked = true;
                (self.address, self.session, self.heard) = (Some(from), session, now);
                self.confirmed |= going && self.going.is_some();
                self.other = Some(Other { name, ready });
            }
            Message::Offer { terms, ready, going } if !self.host && self.is_host_of_this(session, from) => {
                if terms.program != self.program {
                    self.refused = Some(format!("The host has version {} of DRIG, this is {}", terms.program, self.program));
                    return;
                }
                self.heard = now;
                self.refused = None;
                self.other = Some(Other { name: terms.name.clone(), ready });
                if self.terms.as_ref() != Some(&terms) {
                    // Another race than the one this player agreed to.
                    self.ready = false;
                    self.terms = Some(terms);
                }
                if going && self.ready && self.going.is_none() {
                    self.going = Some(now);
                    // One of them arrives; else the host goes after a moment.
                    (0..3).for_each(|_| self.say());
                }
            }
            Message::Check { proof } if !self.host && self.is_host_of_this(session, from) => {
                self.proof = proof;
                self.said = f64::NEG_INFINITY;
            }
            _ => {}
        }
    }

    fn is_host_of_this(&self, session: u32, from: SocketAddr) -> bool {
        self.session == session && self.address == Some(from)
    }

    fn say(&self) {
        let Some(address) = self.address.filter(|_| !self.host || self.other.is_some()) else {
            return;
        };
        let (ready, going) = (self.ready, self.going.is_some());
        let message = match &self.terms {
            Some(terms) if self.host => Message::Offer { terms: terms.clone(), ready, going },
            _ => Message::Ask { name: self.name.clone(), ready, going, proof: self.proof },
        };
        let _ = self.socket.send_to(&message.write(self.session), address);
    }
}

/// Any free port on the way to `there`; for this computer on it alone.
pub fn any_for(there: SocketAddr) -> SocketAddr {
    let here = match (there.is_ipv4(), there.ip().is_loopback()) {
        (true, true) => "127.0.0.1:0",
        (true, false) => "0.0.0.0:0",
        (false, true) => "[::1]:0",
        (false, false) => "[::]:0",
    };
    here.parse().expect("a written address")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms(laps: u8) -> Terms {
        Terms {
            program: "1".into(),
            route: "tracks/a/b/c".into(),
            car: "bmw".into(),
            laps,
            files: 0,
            damage: true,
            share: true,
            heat: Default::default(),
            aids: String::new(),
            name: "Anna".into(),
            look: String::new(),
        }
    }

    /// Both rooms for `seconds` of made-up time; the sockets are real.
    fn run(rooms: &mut [&mut Lobby], now: &mut f64, seconds: f64) {
        let end = *now + seconds;
        while *now < end {
            *now += 0.05;
            for room in rooms.iter_mut() {
                room.update(*now);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    fn pair() -> (Lobby, Lobby, SocketAddr) {
        let host = Lobby::host("127.0.0.1:0".parse().unwrap(), terms(3)).unwrap();
        let at = host.socket.local_addr().unwrap();
        (host, Lobby::join(at, "1", "Boris", 7).unwrap(), at)
    }

    #[test]
    fn both_see_the_race_and_go_only_when_both_are_ready() {
        let (mut host, mut guest, at) = pair();
        let mut now = 0.;
        host.set_ready(true);
        assert!(!host.ready(), "nobody is there");
        run(&mut [&mut host, &mut guest], &mut now, 0.5);
        assert_eq!(host.other().unwrap().name, "Boris");
        assert_eq!(guest.other().unwrap().name, "Anna");
        assert_eq!(guest.terms(), Some(&terms(3)));
        guest.set_ready(true);
        run(&mut [&mut host, &mut guest], &mut now, 1.);
        assert!(host.other().unwrap().ready && !host.goes(now) && !guest.goes(now));
        // A third player gets no answer, and changes nothing.
        let mut third = Lobby::join(at, "1", "Clara", 8).unwrap();
        run(&mut [&mut host, &mut guest, &mut third], &mut now, 0.5);
        assert_eq!((third.other(), third.refused(), third.proof), (None, None, 0));
        assert_eq!(host.other().unwrap().name, "Boris");
        host.set_ready(true);
        run(&mut [&mut host, &mut guest], &mut now, 0.6);
        assert!(host.goes(now) && guest.goes(now) && host.confirmed);
    }

    #[test]
    fn a_silent_player_is_gone_and_another_race_needs_another_yes() {
        let (mut host, mut guest, at) = pair();
        let mut now = 0.;
        run(&mut [&mut host, &mut guest], &mut now, 0.5);
        host.set_ready(true);
        guest.set_ready(true);
        // Before anything is said the host's room closes, and one for another race opens.
        drop(host);
        let mut host = Lobby::host(at, terms(5)).unwrap();
        run(&mut [&mut host, &mut guest], &mut now, 1.);
        assert_eq!(guest.terms().unwrap().laps, 5);
        assert!(!guest.ready() && !guest.goes(now));
        run(&mut [&mut host], &mut now, 4.);
        assert_eq!(host.other(), None);
        // The next player may come in.
        let mut next = Lobby::join(at, "2", "Clara", 9).unwrap();
        run(&mut [&mut host, &mut next], &mut now, 0.5);
        assert_eq!(next.refused(), Some("The host has version 1 of DRIG, this is 2"));
    }

    /// Whoever only writes gets one short answer to each question, and nothing
    /// follows; with a player in the room nobody else gets any.
    #[test]
    fn a_stranger_gets_no_more_than_it_sent() {
        let (mut host, mut guest, at) = pair();
        let stranger = UdpSocket::bind("127.0.0.1:0").unwrap();
        stranger.set_nonblocking(true).unwrap();
        let ask = Message::Ask { name: "Eve".into(), ready: true, going: true, proof: 1 }.write(3);
        let mut newer = ask.clone();
        newer[4] += 1;
        let mut now = 0.;
        let mut count = |rooms: &mut [&mut Lobby], question: &[u8]| {
            stranger.send_to(question, at).unwrap();
            run(rooms, &mut now, 5.);
            let mut bytes = [0; 2048];
            std::iter::from_fn(|| stranger.recv(&mut bytes).ok()).inspect(|n| assert!(*n <= question.len())).count()
        };
        assert_eq!(count(&mut [&mut host], &ask), 1);
        assert_eq!(count(&mut [&mut host], &newer), 1);
        assert_eq!(count(&mut [&mut host], &newer[..5]), 0);
        assert_eq!(count(&mut [&mut host], &ask[..200]), 0);
        assert_eq!(count(&mut [&mut host], b"GET / HTTP/1.1"), 0);
        assert_eq!(host.other(), None);
        assert_eq!(count(&mut [&mut host, &mut guest], &[]), 0);
        assert_eq!(count(&mut [&mut host, &mut guest], &ask), 0);
        assert_eq!(count(&mut [&mut host, &mut guest], &newer), 0);
        assert_eq!(host.other().unwrap().name, "Boris");
    }

    #[test]
    fn a_host_of_another_version_is_named() {
        let host = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut guest = Lobby::join(host.local_addr().unwrap(), "1", "Boris", 7).unwrap();
        let mut now = 0.;
        run(&mut [&mut guest], &mut now, 0.1);
        let mut bytes = [0; 2048];
        let (_, from) = host.recv_from(&mut bytes).unwrap();
        let mut other = own_version();
        other[4] += 1;
        host.send_to(&other, from).unwrap();
        run(&mut [&mut guest], &mut now, 0.2);
        assert!(guest.refused().unwrap().contains("another version"));
    }

    /// Three seconds of random, cut and changed messages, from strangers and
    /// from the other player itself, into rooms and connections in every state.
    #[test]
    fn hostile_messages_do_no_harm() {
        use crate::net_link::Link;
        let mut x = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let messages: Vec<Vec<u8>> =
            crate::net_message::tests::all().iter().flat_map(|m| [0, 7, 9].map(|session| m.write(session))).collect();
        let (mut now, mut rounds) = (0., 0u64);
        let begin = std::time::Instant::now();
        while begin.elapsed().as_secs_f64() < 3. {
            let (mut host, mut guest, at) = pair();
            let (mut full, mut inside, full_at) = pair();
            run(&mut [&mut full, &mut inside], &mut now, 0.5);
            let boris = full.address.unwrap();
            let stranger: SocketAddr = "127.0.0.1:9".parse().unwrap();
            let mut links = [Link::host(terms(3)), Link::join(terms(3), 7), Link::host(terms(3)), Link::join(terms(3), 7)];
            // The second pair has met, and one side of it races.
            for k in 0..400 {
                let time = f64::from(k) * 0.05;
                for i in [2, 3] {
                    links[i].set_loaded();
                    links[i].update(time);
                    for bytes in std::mem::take(&mut links[i].out) {
                        links[5 - i].receive(&bytes, time);
                    }
                }
            }
            for k in 0..20_000 {
                let mut bytes = messages[next() as usize % messages.len()].clone();
                match next() % 4 {
                    0 => bytes.truncate(next() as usize % (bytes.len() + 1)),
                    1 => bytes.iter_mut().skip(next() as usize % 20).for_each(|b| *b = next() as u8),
                    2 => bytes.extend((0..next() % 900).map(|n| n as u8)),
                    _ => {}
                }
                for _ in 0..next() % 4 {
                    if !bytes.is_empty() {
                        let place = next() as usize % bytes.len();
                        bytes[place] = next() as u8;
                    }
                }
                let time = now + f64::from(k) * 1e-4;
                host.take(&bytes, stranger, time);
                guest.take(&bytes, at, time);
                full.take(&bytes, stranger, time);
                assert_eq!(full.other().unwrap().name, "Boris");
                inside.take(&bytes, full_at, time);
                for link in &mut links {
                    link.receive(&bytes, 20. + time - now);
                    // What one message can leave behind is small.
                    assert!(link.out.len() <= 2 && link.states.len() <= 4 && link.events.len() <= 256);
                    (link.out, link.states) = Default::default();
                }
                rounds += 1;
            }
            // The player in the room turns hostile as well.
            for bytes in &messages {
                full.take(bytes, boris, now);
            }
            for terms in [&guest.terms, &inside.terms].into_iter().flatten() {
                assert!([&terms.route, &terms.car, &terms.name].iter().all(|text| text.len() <= 96));
            }
            now += 10.;
        }
        assert!(rounds >= 20_000);
    }

    #[test]
    fn only_the_address_of_one_computer_is_called() {
        assert_eq!(address(" 192.168.1.20 "), Some("192.168.1.20:45000".parse().unwrap()));
        assert_eq!(address("127.0.0.1:4000"), Some("127.0.0.1:4000".parse().unwrap()));
        for wrong in ["", "192.168.1", "0.0.0.0", "255.255.255.255", "224.0.0.1", "10.0.0.1:0", "10.0.0.1:", "host:1"] {
            assert_eq!(address(wrong), None, "{wrong}");
        }
        assert!(any_for("127.0.0.1:9".parse().unwrap()).ip().is_loopback());
    }
}
