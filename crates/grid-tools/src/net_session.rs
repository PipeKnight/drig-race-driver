//! What the two programs of an online race need besides the connection
//! itself (`crate::net_link`): the socket, a line that can be made worse for
//! tests, and the checksum of the files both must have (row 871).
use crate::{
    car::Car,
    net_link::{Link, Stage},
    net_line::Line,
    net_lobby::{any_for, one_computer},
    net_message::LONGEST,
    route::Route,
};
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    hash::{BuildHasher, RandomState},
    net::{IpAddr, SocketAddr, UdpSocket},
    path::{Path, PathBuf},
};

/// Which side this program is, and where the other one is found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    /// Waits at this address.
    Host(SocketAddr),
    /// Calls this address.
    Join(SocketAddr),
}

impl Side {
    pub fn parse(host: bool, text: &str) -> Result<Self, String> {
        let address: SocketAddr =
            text.parse().map_err(|_| format!("an online race needs ADDRESS:PORT, not {text}"))?;
        // A host may wait at every address of its computer.
        if !(one_computer(address) || host && address.ip().is_unspecified() && address.port() != 0) {
            return Err(format!("{address} is not the address of one computer"));
        }
        Ok(if host { Self::Host(address) } else { Self::Join(address) })
    }

    pub fn is_host(self) -> bool {
        matches!(self, Self::Host(_))
    }
}

/// The socket, and a line that can be made worse on purpose.
pub struct Wire {
    socket: UdpSocket,
    other: Option<SocketAddr>,
    /// Only this computer may join.
    pub only: Option<IpAddr>,
    /// Makes the proof of every address, different in every run.
    keys: RandomState,
    /// What it does to messages on their way out.
    line: Line,
    waiting: Vec<(f64, Vec<u8>)>,
    /// Messages and bytes, sent and received.
    pub sent: [u64; 2],
    pub received: [u64; 2],
}

impl Wire {
    pub fn open(side: Side, line: Line) -> std::io::Result<Self> {
        let (socket, other) = match side {
            Side::Host(here) => (UdpSocket::bind(here)?, None),
            Side::Join(there) => (UdpSocket::bind(any_for(there))?, Some(there)),
        };
        socket.set_nonblocking(true)?;
        Ok(Self { socket, other, only: None, keys: RandomState::new(), line, waiting: Vec::new(), sent: [0; 2], received: [0; 2] })
    }

    /// Hand everything that has arrived to the link.
    pub fn receive(&mut self, link: &mut Link, now: f64) {
        let mut bytes = [0; LONGEST + 1];
        // Bounded, so that a flood cannot hold up the race.
        for _ in 0..256 {
            match self.socket.recv_from(&mut bytes) {
                Ok((n, from)) => {
                    // Before the sides have met, the host answers whoever calls.
                    let open = link.is_host() && *link.stage() == Stage::Calling;
                    if !open && self.other != Some(from) || self.only.is_some_and(|ip| ip != from.ip()) {
                        continue;
                    }
                    self.received[0] += 1;
                    self.received[1] += n as u64;
                    if open {
                        link.proof = proof(&self.keys, from);
                    }
                    link.receive(&bytes[..n], now);
                    if !open {
                        continue;
                    }
                    if *link.stage() == Stage::Calling {
                        // Not in yet: at once, one answer, no longer than the question.
                        for answer in std::mem::take(&mut link.out).iter().filter(|a| a.len() <= n).take(1) {
                            let _ = self.socket.send_to(answer, from);
                        }
                    } else {
                        self.other = Some(from);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return,
                // Windows reports that nobody listens there yet, or a
                // datagram that was too long.
                Err(_) => {}
            }
        }
    }

    /// Send what the link has to say.
    pub fn send(&mut self, link: &mut Link, now: f64) {
        for bytes in std::mem::take(&mut link.out) {
            self.waiting.extend(self.line.arrivals(now).map(|at| (at, bytes.clone())));
        }
        let (due, later): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.waiting).into_iter().partition(|m| m.0 <= now);
        self.waiting = later;
        for (_, bytes) in due {
            if let Some(other) = self.other
                && self.socket.send_to(&bytes, other).is_ok()
            {
                self.sent[0] += 1;
                self.sent[1] += bytes.len() as u64;
            }
        }
    }
}

/// What only the owner of `address` can send back: a number that nobody can
/// guess, sent there before.
pub(crate) fn proof(keys: &RandomState, address: SocketAddr) -> u32 {
    keys.hash_one(address) as u32
}

/// Checksum of the files that the physics of this car on this route reads.
pub fn checksum(root: &Path, route: &Route, car: &Car, tables: &[&[u8]]) -> Result<u64, Box<dyn Error>> {
    let mut names: Vec<(String, PathBuf)> =
        ["database/database.bin", "surface_materials.xml"].map(|n| (n.to_string(), root.join(n))).into();
    for folder in [car.folder(), route.path().to_string()] {
        for entry in grid_formats::game_fs::read_dir(root.join(&folder))? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().to_lowercase();
            // Models, textures and cameras change nothing in the race.
            if entry.file_type()?.is_file() && !name.ends_with(".pssg") && !name.contains("camera") {
                names.push((format!("{folder}/{name}"), entry.path()));
            }
        }
    }
    names.sort();
    let mut sum = Sha256::new();
    for (name, path) in &names {
        let bytes = grid_formats::game_fs::read(path)?;
        sum.update(name.as_bytes());
        sum.update((bytes.len() as u64).to_le_bytes());
        sum.update(&bytes);
    }
    tables.iter().for_each(|t| sum.update(t));
    Ok(u64::from_le_bytes(sum.finalize()[..8].try_into()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net_message::{Event, Message, Terms};

    #[test]
    fn only_loopback_addresses_are_taken() {
        assert!(Side::parse(true, "127.0.0.1:4000").unwrap().is_host());
        assert!(!Side::parse(false, "[::1]:4000").unwrap().is_host());
        assert!(Side::parse(true, "0.0.0.0:4000").unwrap().is_host());
        for wrong in ["0.0.0.0:4000", "192.168.0.2:0", "224.0.0.1:4000", "127.0.0.1", "localhost:1"] {
            assert!(Side::parse(false, wrong).is_err(), "{wrong}");
        }
    }

    /// Whoever only writes to a host gets no more back than was sent, and does
    /// not take the place of the player who comes next.
    #[test]
    fn a_stranger_gets_one_short_answer_and_no_place() {
        let terms = Terms { program: "1".into(), route: "r".into(), car: "c".into(), laps: 1, files: 1, damage: false, share: true, heat: Default::default(), aids: "a".into(), name: "x".repeat(90), look: String::new() };
        let mut wire = Wire::open(Side::Host("127.0.0.1:0".parse().unwrap()), Line::plain()).unwrap();
        let mut link = Link::host(terms.clone());
        let at = wire.socket.local_addr().unwrap();
        let stranger = UdpSocket::bind("127.0.0.1:0").unwrap();
        stranger.set_nonblocking(true).unwrap();
        let mut answers = |question: &[u8]| {
            stranger.send_to(question, at).unwrap();
            for k in 0..100 {
                let now = f64::from(k) * 0.05;
                wire.receive(&mut link, now);
                link.update(now);
                wire.send(&mut link, now);
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            let mut bytes = [0; 2048];
            let got: Vec<usize> = std::iter::from_fn(|| stranger.recv(&mut bytes).ok()).collect();
            (got.len(), got.iter().sum::<usize>(), link.stage().clone())
        };
        let hello = Message::Hello { terms: terms.clone(), proof: 0 }.write(3);
        let mut old = hello.clone();
        old[4] -= 1;
        for (question, count) in [(&hello[..], 1), (&old[..], 1), (&old[..5], 0), (&hello[..100], 0), (&b"GET / HTTP/1.1"[..], 0)] {
            let (n, length, stage) = answers(question);
            assert_eq!((n, stage), (count, Stage::Calling));
            assert!(length <= question.len());
        }
    }

    /// Two real sockets on this machine, a stranger, and an event.
    #[test]
    fn two_programs_meet_over_real_sockets() {
        let terms = Terms { program: "1".into(), route: "r".into(), car: "c".into(), laps: 1, files: 1, damage: false, share: true, heat: Default::default(), aids: "a".into(), name: String::new(), look: String::new() };
        let host = Side::Host("127.0.0.1:0".parse().unwrap());
        let mut a = (Wire::open(host, Line::plain()).unwrap(), Link::host(terms.clone()));
        let port = a.0.socket.local_addr().unwrap();
        let mut b = (Wire::open(Side::Join(port), Line::parse("2,1,10;twice=10", 1).unwrap()).unwrap(), Link::join(terms, 5));
        let stranger = UdpSocket::bind("127.0.0.1:0").unwrap();
        a.1.set_loaded();
        b.1.set_loaded();
        let begin = std::time::Instant::now();
        let mut sent = false;
        loop {
            let now = begin.elapsed().as_secs_f64();
            assert!(now < 20., "{:?} {:?}", a.1.stage(), b.1.stage());
            if matches!(a.1.stage(), Stage::Met) {
                stranger.send_to(&[1, 2, 3], port).unwrap();
            }
            for (wire, link) in [&mut a, &mut b] {
                wire.receive(link, now);
                link.update(now);
                wire.send(link, now);
            }
            if b.1.race_time(now).is_some() && !sent {
                sent = true;
                b.1.send_event(Event::Left);
            }
            if a.1.events == [Event::Left] && b.1.confirmed() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
}
