//! A race of two programs over a direct connection (row 871,
//! docs/ONLINE_RACE_PLAN.md): the player's car is car 0 here as always, the
//! other player's car is car 1 on the other grid slot and follows the states
//! that arrive (`grid_tools::remote_car`). [`Opponents::online`] is `None` in
//! every other race, and nothing of this file runs then.
//!
//! Started from Race Day (`race_for_two.rs`), or with `--online-host
//! ADDRESS:PORT` or `--online-join ADDRESS:PORT`.

use super::*;
use crate::team_livery::Design;
use grid_formats::car_decals::Number;
use grid_tools::{
    contact_share::{Shared, WAIT},
    net_line::Line,
    net_link::{Link, Pace, Stage},
    net_message::{Event, Terms},
    net_session::{Side, Wire, checksum},
    race::{Out, Status},
    remote_car::{AfterContact, Followed, Gains, Remote, State, change_gear, clear_ghost, wheel_figures},
    source_vehicle::{
        Controls, DELTA,
        assists::{Assists, mechanical_damage::Damage},
        condition::Condition,
        multi::MultiRuntime,
    },
};
use std::{collections::VecDeque, io::Write};

/// Messages with the own car per second, and states in each.
const RATE: f64 = 20.;
const STATES: usize = 3;
/// A side silent for this long has left, s.
const SILENCE: f64 = 10.;
/// How long this program waits for the other one, s.
const MEETING: f64 = 600.;
/// The same from the menu, where both have just agreed to go, s.
const AGREED: f64 = 60.;
/// Time between two reports of the own car's levels, s. Parts, wheels and tyres
/// are reported at once.
const REPORT: f64 = 0.25;
/// Share of a body hit that counts in an online race with damage (E4FC30 as
/// 0x6572D0 sets it, docs/MECHANICAL_DAMAGE.md section 3).
const HITS: f32 = 0.75;
/// The other player's car in the shared world.
const OTHER: usize = 1;
/// The most the race advances in one frame, s: 8 ticks. After a stop it catches
/// up over many frames: a frame a whole second on took the renderer 1 to 2 s
/// (new meshes and textures), and the race fell behind for good.
const STEP: f64 = 0.128;

/// Why the last race from the menu did not begin, for its page.
static TROUBLE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Keep why there is no race, when the menu can say it.
pub(crate) fn note<T>(
    result: Result<T, Box<dyn std::error::Error>>,
    from_menu: bool,
) -> Result<T, Box<dyn std::error::Error>> {
    result.inspect_err(|error| {
        if from_menu {
            let text = error.to_string();
            let why = text.strip_prefix("no online race: ").unwrap_or(&text);
            *TROUBLE.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!("No race: {why}"));
        }
    })
}

/// Whether a touch that only one game saw pushes both cars. `GRID_ONLINE_SHARE=0`
/// turns it off, for comparisons; games that differ in it do not race each other.
pub(crate) fn shares_touches() -> bool {
    crate::dev::var("GRID_ONLINE_SHARE").map_or(true, |v| v != "0")
}

/// Whether the race that failed to build was one for two.
#[cfg(not(target_os = "android"))]
pub(crate) fn in_trouble() -> bool {
    TROUBLE.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

pub(crate) fn take_trouble() -> Option<String> {
    TROUBLE.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// What a run needs before the race is built.
pub(crate) struct Setup {
    side: Side,
    terms: Terms,
    /// How long to wait for the other side, s.
    patience: f64,
    /// Only this computer may join.
    guest: Option<std::net::IpAddr>,
}

impl Setup {
    /// The terms of this program's race. `tables` are the private physics
    /// tables it reads.
    pub(crate) fn new(
        side: Side,
        root: &Path,
        route: &Route,
        car: &CarModel,
        laps: u32,
        aids: &Assists,
        tables: &[&[u8]],
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let damage = aids.damage != Damage::Off;
        let aids = aids.to_string();
        Ok(Self {
            side,
            patience: MEETING,
            guest: None,
            terms: Terms {
                program: env!("CARGO_PKG_VERSION").into(),
                route: format!("{} {}", route.path(), route.subroute()),
                car: car.stem().into(),
                laps: laps.try_into()?,
                files: checksum(root, route, car, tables)?,
                damage,
                share: shares_touches(),
                heat: Default::default(),
                name: String::new(),
                look: String::new(),
                aids: aids.split(",damage").next().unwrap_or_default().into(),
            },
        })
    }

    /// Both cars' tyre temperature and brake fade.
    pub(crate) fn heated(mut self, heat: grid_tools::heat::Options) -> Self {
        self.terms.heat = heat;
        self
    }

    /// With the player's name, if the profile has one.
    pub(crate) fn named(mut self, name: Option<&str>) -> Self {
        self.terms.name = name.unwrap_or_default().into();
        self
    }

    /// From the menu both sides come at once, and the host knows its guest.
    pub(crate) fn agreed(mut self, from_menu: bool, guest: Option<std::net::IpAddr>) -> Self {
        self.patience = if from_menu { AGREED } else { MEETING };
        self.guest = guest;
        self
    }

    /// In this paint, for the other side's screen.
    pub(crate) fn dressed(mut self, look: &Look) -> Self {
        self.terms.look = look.write();
        self
    }

    /// The host starts from the first grid slot, the other side from the second.
    pub(crate) fn grid_position(side: Side) -> usize {
        if side.is_host() { 1 } else { 2 }
    }
}

/// How a car is painted, for the other player's screen: only what both have,
/// the game's own liveries, or a team's design (docs/TEAM_LIVERY.md). A mod's
/// livery stays at home.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Look {
    /// `livery_NN`.
    pub livery: usize,
    pub hero: bool,
    pub team: Option<Design>,
    /// Chosen by hand; else the number follows from the livery.
    pub number: Option<Number>,
}

impl Look {
    fn write(&self) -> String {
        let mut text = if self.hero { "hero".to_owned() } else { format!("livery={:02}", self.livery) };
        if let Some(number) = self.number {
            text += &format!(";number={number}");
        }
        if let Some(team) = &self.team {
            text += &format!(";team={}", team.write());
        }
        text
    }

    /// What another program sent: whatever is wrong in it is left out. The
    /// pattern becomes a file name, so it may only be a plain one.
    fn read(text: &str) -> Self {
        let mut look = Self::default();
        for part in text.split(';') {
            match part.split_once('=') {
                None => look.hero = part == "hero",
                Some(("livery", n)) => look.livery = n.parse().ok().filter(|n| *n < 100).unwrap_or(0),
                Some(("number", n)) => look.number = Number::parse(n).ok(),
                Some(("team", design)) => {
                    look.team = Design::parse(design).ok().filter(|d| {
                        let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
                        d.pattern.strip_suffix(".pssg").is_some_and(|name| !name.is_empty() && name.chars().all(plain))
                    });
                }
                _ => {}
            }
        }
        look
    }
}

pub(crate) struct Online {
    link: Link,
    wire: Wire,
    begin: Instant,
    /// Tests: this many times slower than life, for both sides and the line
    /// (`GRID_ONLINE_SLOW`), so that a busy computer keeps up and films are even.
    slow: f64,
    /// Tests: nothing this side sends between these ticks arrives
    /// (`GRID_ONLINE_SILENT=FROM,TO`), for a gap at a chosen moment.
    silent: Option<[f64; 2]>,
    patience: f64,
    pace: Pace,
    remote: Remote,
    after: AfterContact,
    /// The contacts of both games, and whether one that only the other game
    /// saw pushes the own car too (`Terms::share`).
    shared: Shared,
    share: bool,
    /// The states sent last, the newest first, and when the next is due, s.
    recent: VecDeque<(u32, State)>,
    next: f64,
    /// The other car stands on its owner's place on the grid.
    joined: bool,
    /// Put somewhere in this tick.
    placed: bool,
    /// The other side's result, until the standings have it.
    result: Option<Event>,
    /// The own result has been sent.
    told: bool,
    /// The other side is gone; its car is the AI's.
    left: bool,
    damage: bool,
    /// The condition of the own car as told last, and when it is told again, s.
    reported: Option<Condition>,
    report: f64,
    /// The condition of the other car: whole until its owner says more.
    theirs: Option<Condition>,
    stage: Stage,
    /// Ticks: places jumped to, driven by the AI, in contact.
    counts: [u32; 3],
    trace: Option<std::io::BufWriter<std::fs::File>>,
}

impl Online {
    pub(crate) fn open(setup: Setup) -> Result<Box<Self>, Box<dyn std::error::Error>> {
        let number = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.subsec_nanos();
        let number = number ^ std::process::id();
        // Checks: what this side sends goes over a worse line (`Line::parse`).
        let line = match crate::dev::var("GRID_ONLINE_LINE") {
            Ok(text) => Line::parse(&text, number.into())?,
            Err(_) => Line::plain(),
        };
        let after = match crate::dev::var("GRID_ONLINE_CONTACT").as_deref() {
            Ok("fresh") => AfterContact::Fresh,
            Ok("soft") => AfterContact::Soft,
            Ok("plain") => AfterContact::Plain,
            _ => AfterContact::Turning,
        };
        let trace = match crate::dev::var("GRID_ONLINE_TRACE") {
            Ok(path) if Path::new(&path).starts_with("local") => {
                let mut t = std::io::BufWriter::new(std::fs::File::create(path)?);
                writeln!(t, "tick\tcar\towned\tx\ty\tz\tfx\tfy\tfz\tvx\tvy\tvz\ttouched\tangle\tspin0\tspin1\tspin2\tspin3\ttravel0\ttravel1\ttravel2\ttravel3")?;
                Some(t)
            }
            Ok(_) => return Err("GRID_ONLINE_TRACE must stay under local/".into()),
            Err(_) => None,
        };
        let share = setup.terms.share;
        println!(
            "online version=1 event=open side={:?} files={:016x} contact={after:?} share={share}",
            setup.side, setup.terms.files
        );
        Ok(Box::new(Self {
            damage: setup.terms.damage,
            patience: setup.patience,
            reported: None,
            report: 0.,
            theirs: None,
            wire: {
                let mut wire = Wire::open(setup.side, line)?;
                wire.only = setup.guest;
                wire
            },
            link: if setup.side.is_host() { Link::host(setup.terms) } else { Link::join(setup.terms, number) },
            begin: Instant::now(),
            slow: crate::dev::var("GRID_ONLINE_SLOW").ok().and_then(|v| v.parse().ok()).filter(|s| (1. ..=50.).contains(s)).unwrap_or(1.),
            silent: crate::dev::var("GRID_ONLINE_SILENT").ok().and_then(|v| {
                let (from, to) = v.split_once(',')?;
                Some([from, to].map(|t| t.trim().parse::<f64>().unwrap_or(f64::NAN) * f64::from(DELTA)))
            }),
            pace: Pace::default(),
            remote: Remote::default(),
            after,
            shared: Shared::waiting(WAIT),
            share,
            recent: VecDeque::new(),
            next: 0.,
            joined: false,
            placed: false,
            result: None,
            told: false,
            left: false,
            stage: Stage::Calling,
            counts: [0; 3],
            trace,
        }))
    }

    /// Wait until both sides have met, before the game loads: the other car's
    /// paint has to be known by then.
    pub(crate) fn meet(&mut self) -> Result<Look, Box<dyn std::error::Error>> {
        println!("online version=1 event=waiting");
        let mut met = None;
        loop {
            self.exchange();
            let now = self.now();
            // The guest of the menu has other files and has left: say it here too.
            let turned_away = self.link.turned_away.as_ref().filter(|(at, _)| self.patience < MEETING && now - at > 3.);
            if let (Stage::Calling, Some((_, why))) = (self.link.stage(), turned_away) {
                return Err(format!("no online race: {why}").into());
            }
            match self.link.stage() {
                Stage::Over(why) => return Err(format!("no online race: {why}").into()),
                Stage::Calling if now > self.patience => return Err("no online race: nobody answered".into()),
                Stage::Calling => {}
                // A little longer, so that the other side has its answers too.
                _ => {
                    let since = *met.get_or_insert(now);
                    let enough = if self.link.acquainted() { 1. } else { 5. };
                    if now - since > enough {
                        break;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let look = self.link.theirs.as_ref().map(|t| Look::read(&t.look)).unwrap_or_default();
        println!("online version=1 event=met look={:?}", look.write());
        Ok(look)
    }

    fn now(&self) -> f64 {
        self.begin.elapsed().as_secs_f64() / self.slow
    }

    /// Race time by the common clock, s.
    fn race_time(&self) -> Option<f64> {
        self.link.race_time(self.now())
    }

    /// Take what has arrived and send what is due.
    fn exchange(&mut self) {
        let now = self.now();
        self.wire.receive(&mut self.link, now);
        self.link.update(now);
        for (tick, state) in std::mem::take(&mut self.link.states) {
            self.remote.history.add(f64::from(tick) * f64::from(DELTA), state);
        }
        for event in std::mem::take(&mut self.link.events) {
            log_line!("online version=1 event=received what={event:?}");
            self.left |= event == Event::Left;
            // A finished player may leave.
            if self.result.is_none() {
                self.result = Some(event);
            }
        }
        if !self.left && self.race_time().is_some_and(|t| t > 0.) && self.link.silence(now) > SILENCE {
            log_line!("online version=1 event=silent");
            self.left = true;
            self.result.get_or_insert(Event::Left);
        }
        if self.stage != *self.link.stage() {
            self.stage = self.link.stage().clone();
            log_line!("online version=1 event=stage stage={:?}", self.stage);
        }
        if self.silent.is_some_and(|[from, to]| self.race_time().is_some_and(|t| (from..to).contains(&t))) {
            self.link.out.clear();
        }
        self.wire.send(&mut self.link, now);
    }

    /// Before the first tick: whether the race still waits for the common
    /// start. The game is loaded once it gets here.
    pub(crate) fn waits(&mut self, multi: &mut MultiRuntime) -> bool {
        self.link.set_loaded();
        self.exchange();
        if self.race_time().is_none_or(|t| t < 0.) {
            return true;
        }
        // The original's masses of an online session (0x9EE3E0): of a push from
        // behind the car in front is the heavy one, in both games.
        multi.rival_mass = grid_world::rival_mass::ONLINE;
        // The copy drives with its owner's aids and gearbox.
        let theirs = self.link.theirs.as_ref().and_then(|t| Assists::parse(&t.aids).ok());
        let mut aids = theirs.unwrap_or_default();
        aids.damage = if self.damage { Damage::Realistic } else { Damage::Off };
        let set = multi.cars[OTHER].set_assists(aids);
        if self.damage {
            multi.set_foreign(OTHER);
            self.theirs = Some(Condition::of(&multi.cars[OTHER]));
        }
        log_line!("online version=1 event=start aids={aids} set={}", set.is_ok());
        false
    }

    /// The other car's controls for this tick, after pulling it towards its
    /// owner's; `ai` drives it when nobody knows where it is.
    pub(crate) fn drive(&mut self, multi: &mut MultiRuntime, ticks: u64, ai: Controls) -> Controls {
        self.placed = false;
        if multi.retirement(OTHER).is_some() {
            return ai;
        }
        let target = self.remote.target(ticks as f64 * f64::from(DELTA), self.after).filter(|_| !self.left);
        let Some(target) = target else {
            self.counts[1] += 1;
            return ai;
        };
        // The grid spreads the cars at random: take the owner's place at once.
        if !std::mem::replace(&mut self.joined, true) {
            let pose = std::array::from_fn(|k| target.pose[k / 4][k % 4]);
            let four = |v: [f32; 3]| [v[0], v[1], v[2], 0.];
            if let Err(error) = multi.set_moving_state(OTHER, pose, four(target.linear), four(target.angular)) {
                log_line!("online version=1 event=refused what=place error={:?}", error.0);
            }
        }
        if target.direct {
            multi.cars[OTHER].set_ai_packet(target.reverse);
        }
        change_gear(&mut multi.cars[OTHER], &target);
        match self.remote.follow(multi, OTHER, &target, &Gains::ORIGINAL, self.after, DELTA) {
            Ok(Followed::Placed(from)) => {
                self.placed = true;
                self.counts[0] += 1;
                log_line!("online version=1 event=placed tick={ticks} from_m={from:.2}");
            }
            Ok(Followed::Pulled(_)) => {}
            Err(error) => log_line!("online version=1 event=refused what=follow error={:?}", error.0),
        }
        target.controls
    }

    /// After the shared tick, with the player's car in its slot: note
    /// contacts and send the own car. `packet` is the AI's wish to reverse
    /// when the AI drives it.
    pub(crate) fn ticked(&mut self, multi: &mut MultiRuntime, controls: Controls, packet: Option<bool>) {
        let tick = multi.cars[0].ticks;
        let time = tick as f64 * f64::from(DELTA);
        let touched = multi.contact_pairs().iter().any(|&(a, b)| a == OTHER || b == OTHER);
        if touched {
            self.counts[2] += 1;
            self.remote.touch(time);
        }
        // Also after its owner has left: from there on it is where the AI steers.
        if self.left {
            self.remote.history.clear();
        }
        self.remote.show_steering(&mut multi.cars[OTHER], DELTA);
        self.share_contacts(multi, tick as u32);
        if !self.placed && let Err(error) = clear_ghost(multi, OTHER) {
            log_line!("online version=1 event=refused what=ghost error={:?}", error.0);
        }
        if self.damage {
            self.exchange_damage(multi, tick as u32, time);
        }
        if time >= self.next {
            self.next = (self.next + 1. / RATE).max(time - f64::from(DELTA));
            let state = State {
                direct: packet.is_some(),
                reverse: packet == Some(true),
                ..State::of(&multi.cars[0], controls)
            };
            self.recent.push_front((tick as u32, state));
            self.recent.truncate(STATES);
            self.link.send_car(self.recent.iter().copied().collect());
            self.exchange();
        }
        if let Some(trace) = &mut self.trace {
            // The host's car is car 0 for both sides.
            let own = usize::from(!self.link.is_host());
            for (i, car) in multi.cars.iter().take(2).enumerate() {
                let s = State::of(car, Controls::default());
                let _ = write!(trace, "{tick}\t{}\t{}", i ^ own, u8::from(i == 0));
                for v in s.position().iter().chain(&s.pose[2][..3]).chain(&s.linear) {
                    let _ = write!(trace, "\t{v:.4}");
                }
                let _ = write!(trace, "\t{}", u8::from(touched));
                for v in wheel_figures(car) {
                    let _ = write!(trace, "\t{v:.4}");
                }
                let _ = writeln!(trace);
            }
        }
    }

    /// Tell the other game how hard its car was pushed here, and give the own
    /// one the push that only the other game saw.
    fn share_contacts(&mut self, multi: &mut MultiRuntime, tick: u32) {
        self.shared.note(multi, 0, OTHER, tick);
        if tick.is_multiple_of(2)
            && let Some(contact) = self.shared.tell(tick)
        {
            self.link.send_contact(contact);
            self.exchange();
        }
        std::mem::take(&mut self.link.contacts).into_iter().for_each(|c| self.shared.hear(c));
        if !self.share || self.left || (0..=OTHER).any(|i| multi.retirement(i).is_some()) {
            return;
        }
        match self.shared.settle(multi, 0, OTHER, tick) {
            Ok(change) if change >= 0.05 => {
                let [here, there, most] = self.shared.last();
                log_line!("online version=1 event=push tick={tick} here={here:.2} there={there:.2} most={most:.2} given={change:.2}");
            }
            Ok(_) => {}
            Err(error) => log_line!("online version=1 event=refused what=push error={:?}", error.0),
        }
    }

    /// Tell what is broken on the own car, and break the same on the other
    /// one that its owner told.
    fn exchange_damage(&mut self, multi: &mut MultiRuntime, tick: u32, time: f64) {
        let own = Condition::of(&multi.cars[0]);
        let news = self.reported.as_ref().is_none_or(|told| own.differs_in_parts(told));
        if news || time >= self.report {
            if news && self.reported.is_some() {
                log_line!("online version=1 event=damage car=own tick={tick} {}", damage_text(&own));
            }
            self.report = time + REPORT;
            self.link.send_condition(tick, own.clone());
            self.reported = Some(own);
        }
        if let Some((told, condition)) = self.link.condition.as_ref().filter(|(_, c)| self.theirs.as_ref() != Some(c)) {
            if self.theirs.as_ref().is_some_and(|now| condition.differs_in_parts(now)) {
                log_line!(
                    "online version=1 event=damage car=other tick={tick} told={told} {}",
                    damage_text(condition)
                );
            }
            self.theirs = Some(condition.clone());
        }
        if let Some(condition) = &self.theirs
            && let Err(error) = multi.take_condition(OTHER, condition)
        {
            log_line!("online version=1 event=refused what=condition error={:?}", error.0);
        }
    }

    /// The other player's name, once both sides have met.
    fn name(&self) -> Option<String> {
        shown_name(&self.link.theirs.as_ref()?.name)
    }

    /// The other car's result, once, for the standings.
    pub(crate) fn result(&mut self) -> Option<Event> {
        self.result.filter(|_| !matches!(self.stage, Stage::Calling | Stage::Met)).inspect(|_| self.result = None)
    }
}

impl Drop for Online {
    /// Tell the other side; it would notice the silence only after a while.
    fn drop(&mut self) {
        self.link.send_event(Event::Left);
        for _ in 0..3 {
            self.exchange();
            std::thread::sleep(Duration::from_millis(110));
        }
        let trip = self.link.clock.trip().unwrap_or_default().map(|t| t * 1000.);
        for (car, condition) in [("own", &self.reported), ("other", &self.theirs)] {
            if let Some(condition) = condition {
                println!("online version=1 event=condition car={car} {}", damage_text(condition));
            }
        }
        println!(
            "online version=1 event=close trip_ms={:.1}/{:.1} placed={} ai_took_over={} touched={} sent={:?} received={:?}",
            trip[0], trip[1], self.counts[0], self.counts[1], self.counts[2], self.wire.sent, self.wire.received
        );
    }
}

/// The standings of the other car come from its owner alone.
pub(crate) fn settle(opponents: &mut Opponents) {
    let Some(event) = opponents.online.as_mut().and_then(|o| o.result()) else {
        return;
    };
    if opponents.standings.over() {
        return;
    }
    match event {
        Event::Finished { seconds } => opponents.standings.finish(OTHER, seconds),
        Event::Out(_) | Event::Left if opponents.standings.status(OTHER) != Status::Racing => {}
        Event::Out(why) => opponents.standings.retire(OTHER, why),
        Event::Left => opponents.standings.retire(OTHER, Out::Retired),
    }
    if opponents.standings.over() {
        for line in opponents.standings.classification(&opponents.names) {
            log_line!("drive_race_result {line}");
        }
    }
}

/// A name as it is shown: without invisible characters that turn or hide text,
/// and no longer than the game takes for the own player.
pub(crate) fn shown_name(name: &str) -> Option<String> {
    let hidden = |c: char| {
        c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    let name: String = name.chars().filter(|c| !hidden(*c)).take(settings::PLAYER_NAME_MAX).collect();
    Some(name.trim().to_owned()).filter(|name| !name.is_empty())
}

/// For the log: status, tyres and wheels, and how many parts hang and are off.
fn damage_text(c: &Condition) -> String {
    use grid_tools::loose_parts::State::{Detached, Loose};
    let count = |state| c.parts.iter().filter(|p| **p == state).count();
    let level = c.levels.iter().max().map_or(0., |l| f32::from(*l) / 255.);
    format!(
        "status={} flat={:04b} lost={:04b} loose={} off={} worst_level={level:.2}",
        c.status, c.flat, c.lost, count(Loose), count(Detached)
    )
}

/// The original's rule for an online race with damage: hits count less.
pub(crate) fn soften_hits(driving: &mut Driving) {
    let other = driving.opponents.as_mut().and_then(|o| o.multi.cars.get_mut(OTHER));
    for car in std::iter::once(&mut driving.runtime).chain(other) {
        if let Some(events) = &mut car.body_events {
            events.impact_scale *= HITS;
        }
    }
}

/// Installed for an online race only.
pub(crate) fn install(app: &mut App) {
    app.add_systems(Last, keep_up);
}

/// Every frame: the connection, the own result, and the game's clock, which
/// follows the common race clock instead of slowing down (catch_up.rs).
fn keep_up(
    mut driving: ResMut<Driving>,
    trial: Option<Res<time_trial::Trial>>,
    fixed: Res<Time<Fixed>>,
    mut time: ResMut<Time<Virtual>>,
) {
    let over = drive_tick::race_frozen(trial.as_deref(), &driving);
    let ticks = driving.runtime.ticks;
    let Some(opponents) = driving.opponents.as_mut() else {
        return;
    };
    let Some(online) = opponents.online.as_mut() else {
        return;
    };
    online.exchange();
    if let Some(name) = online.name().filter(|name| opponents.names[OTHER] != *name) {
        opponents.names[OTHER] = name;
    }
    if !online.told {
        let event = match opponents.standings.status(0) {
            Status::Finished => opponents.standings.finished(0).map(|seconds| Event::Finished { seconds }),
            Status::Out(why) => Some(Event::Out(why)),
            _ => None,
        };
        if let Some(event) = event {
            online.told = true;
            online.link.send_event(event);
            log_line!("online version=1 event=sent what={event:?} tick={ticks}");
        }
    }
    let done = ticks as f64 * f64::from(DELTA) + fixed.overstep().as_secs_f64();
    let running = |t: &f64| *t > 0. && ticks > 0 && !over;
    if online.slow > 1. {
        // Slowed down, every frame has its tick (GRID_WINDOW_TICKS_PER_FRAME=1)
        // and waits for it.
        while online.race_time().filter(running).is_some_and(|t| t < done) {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    let behind = online.race_time().filter(running).map(|t| t - done);
    let rate = match behind {
        Some(late) if online.slow == 1. || late > 0.1 => speed(late),
        _ => 1.,
    };
    time.set_max_delta(Duration::from_secs_f64(STEP / f64::from(rate)));
    time.set_relative_speed(rate);
    let now = online.now();
    let slow = !online.told && behind.is_some_and(|late| online.pace.too_slow(late, now));
    settle(opponents);
    if slow {
        log_line!("online version=1 event=too_slow tick={ticks}");
        driving.notices.push("This computer is too slow for an online race".into());
        post_race::finalize_standings(&mut driving, trial.as_deref(), Some(Out::Retired));
    }
}

/// The speed of the game's clock for a race that is `behind` seconds late: a
/// little faster or slower for the drift of a frame, up to four times as fast
/// after a stop.
fn speed(behind: f64) -> f32 {
    if behind > 0.1 { (1.2 + (behind - 0.1) * 10.).min(4.) as f32 } else { (1. + behind * 2.).clamp(0.5, 1.2) as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_comes_back_and_a_wrong_one_names_no_file() {
        let team = Design::parse("simple_01.pssg,10ff00,203040,ffffff,07").unwrap();
        for look in [
            Look { livery: 3, ..Default::default() },
            Look { hero: true, number: Number::parse("88").ok(), ..Default::default() },
            Look { team: Some(team), number: Number::parse("7").ok(), ..Default::default() },
        ] {
            assert_eq!(Look::read(&look.write()), look);
            // Longer texts are cut on the way.
            assert!(look.write().len() <= 96);
        }
        for pattern in ["C:x.pssg", "..", "..pssg", "a b.pssg", "x.txt", ".pssg"] {
            assert_eq!(Look::read(&format!("livery=200;team={pattern},10ff00,203040,ffffff")), Look::default(), "{pattern}");
        }
        assert_eq!(Look::read(""), Look::default());
    }

    #[test]
    fn a_name_from_outside_is_cleaned() {
        assert_eq!(shown_name(" Женя \u{202e}K. "), Some("Женя K.".into()));
        assert_eq!(shown_name("\u{200b} \u{feff}"), None);
        assert_eq!(shown_name(&"x".repeat(90)).unwrap().len(), settings::PLAYER_NAME_MAX);
    }

    /// Two games meet and start: from then on both use the masses of an online
    /// session, not those of a race against the computer.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT and private GRID_CONTACT_DIRECTIONS"]
    fn both_games_start_with_the_online_masses() {
        let run = || {
            let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
            let table = std::fs::read(std::env::var_os("GRID_CONTACT_DIRECTIONS").unwrap()).unwrap();
            let route = Route::default();
            let multi = MultiRuntime::lacetti_on(&root, &route, &["slot_00", "slot_01"], &table, None).unwrap();
            assert_eq!(multi.rival_mass, grid_world::rival_mass::RACE);
            // A free port, for a moment nobody's.
            let place = std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
            let mut games = [Side::Host(place), Side::Join(place)].map(|side| {
                let setup = Setup::new(side, &root, &route, &CarModel::default(), 1, &Assists::default(), &[&table]).unwrap();
                (Online::open(setup).unwrap(), multi.clone(), true)
            });
            let begin = Instant::now();
            while games.iter().any(|g| g.2) {
                assert!(begin.elapsed().as_secs() < 30, "they do not start");
                for (online, multi, waits) in games.iter_mut().filter(|g| g.2) {
                    *waits = online.waits(multi);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            for (_, multi, _) in &games {
                assert_eq!(multi.rival_mass, grid_world::rival_mass::ONLINE);
            }
        };
        std::thread::Builder::new().stack_size(64 << 20).spawn(run).unwrap().join().unwrap();
    }

    /// Frames of 10 to 40 ms with one stop of 1.5 s: the ticks stay with the
    /// clock, in steps too small to see, and the stop is made up.
    #[test]
    fn the_race_follows_the_common_clock() {
        let (mut wall, mut game, mut worst, mut since) = (0f64, 0f64, 0f64, 0f64);
        let mut rate = 1f32;
        for n in 0..3000 {
            let frame = if n == 1000 { 1.5 } else { 0.01 + 0.03 * f64::from(n * 7 % 11) / 10. };
            wall += frame;
            game += (frame * f64::from(rate)).min(STEP);
            rate = speed(wall - game);
            if n == 1000 {
                since = wall;
            }
            if n < 1000 || wall - since > 2. {
                worst = worst.max((wall - game).abs());
                assert!((0.95..1.05).contains(&rate), "{n} {rate}");
            }
        }
        assert!(worst < 0.02, "{worst}");
    }
}
