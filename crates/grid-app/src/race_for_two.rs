//! Race Day's race for two (row 871, docs/ONLINE_RACE_PLAN.md section 9): one
//! player hosts a race on Race Options, the other one joins it by address on
//! the first page. Nothing listens before the host opens Race Options, and
//! nobody is called before the other player presses Continue on an address.
//! The other side only says which of this game's own cars and circuits to take
//! and how many laps; its name is shown, and nothing else of it is used.

use super::*;
use grid_tools::{
    net_lobby::{self, Lobby},
    net_message::Terms,
    source_vehicle::assists::mechanical_damage::Damage,
};
use std::net::{IpAddr, SocketAddr};

/// `[event] type` of the two entries.
pub(super) const HOST: &str = "online_host";
pub(super) const JOIN: &str = "online_join";
/// The longest `A.B.C.D:PORT`.
const ADDRESS_MAX: usize = 21;
/// After this long without an answer the page says so, s.
const PATIENCE: f64 = 4.;

/// What the host chose.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Offer {
    route: String,
    car: String,
    laps: u32,
    damage: bool,
    heat: grid_tools::heat::Options,
}

/// The race both agreed on, as `[game]` lines.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Go {
    pub side: &'static str,
    pub address: SocketAddr,
    /// The host lets only the player in who was in the room.
    pub guest: Option<IpAddr>,
}

/// The race for two as the page shows it; the connection is in [`Room`].
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Two {
    /// The host's address as the joining player types it.
    pub address: String,
    /// The joining player pressed Continue on it.
    calling: bool,
    /// Where this computer waits, as the other player types it.
    here: String,
    other: Option<net_lobby::Other>,
    pub ready: bool,
    pub offer: Option<Offer>,
    trouble: Option<String>,
    unanswered: bool,
    /// Where the host listens.
    port: u16,
    /// Something was typed in this frame: its keys are no menu keys.
    pub typed: bool,
    /// Both are ready: to the race.
    pub go: Option<Go>,
}

impl Two {
    pub(super) fn new(address: String, trouble: Option<String>) -> Self {
        Self { address, trouble, ..Self::default() }
    }

    pub(super) fn hang_up(&mut self) {
        *self = Self::new(std::mem::take(&mut self.address), None);
    }

    pub(super) fn failed(&mut self, why: &str) {
        self.hang_up();
        self.trouble = Some(why.into());
    }

    /// Somebody is there and may be told that this player is ready.
    pub(super) fn somebody(&self) -> bool {
        self.other.is_some()
    }

    fn other_name(&self) -> String {
        self.other.as_ref().and_then(|other| crate::online::shown_name(&other.name))
            .unwrap_or_else(|| "The other player".into())
    }

    /// The race's profile with the host's damage, tyre temperature and brake
    /// fade, for both.
    pub(super) fn with_rules(&self, race: &str) -> String {
        let Some(offer) = &self.offer else { return race.into() };
        let on = |option: bool| Some(if option { "on" } else { "off" }.to_string());
        let race = crate::settings::with_keys(race, "drive", &[
            ("realistic_tyres", on(offer.heat.tyres)),
            ("realistic_brakes", on(offer.heat.brakes)),
        ]);
        let line = format!("damage={}", if offer.damage { "realistic" } else { "off" });
        crate::settings::with_items(&race, "assists", &["damage", "realistic_damage"], line)
    }
}

impl Catalog {
    /// The two entries, last in the list: every car of Time Trial on every
    /// circuit whose grid has two places.
    pub(super) fn add_race_for_two(&mut self) {
        let Some(mut base) = self.find("time_trial").cloned() else { return };
        base.layouts.retain(|layout| layout.slots >= 2);
        if base.layouts.is_empty() || base.cars.is_empty() {
            return;
        }
        // Every livery that some discipline offers for a car.
        let mut liveries: BTreeMap<String, Vec<LiveryRow>> = BTreeMap::new();
        for (car, rows) in self.stock_liveries.values().flatten() {
            let all = liveries.entry(car.clone()).or_default();
            for row in rows {
                if !all.iter().any(|(old, _)| *old == row.0) {
                    all.push(row.clone());
                }
            }
        }
        for rows in liveries.values_mut() {
            rows.sort_by_key(|(livery, _)| match livery {
                Livery::Number(n) => *n,
                Livery::Hero => 1000,
                Livery::Team => 1001,
            });
        }
        for (key, label) in [(HOST, "Host a Race for Two"), (JOIN, "Join a Race for Two")] {
            self.stock_liveries.insert(key.into(), liveries.clone());
            self.types.push(EventType { kind: Kind::Two, key: key.into(), label: label.into(), ..base.clone() });
        }
    }
}

impl Menu {
    pub(super) fn hosts(&self) -> bool {
        self.choice.key == HOST
    }

    pub(super) fn joins(&self) -> bool {
        self.choice.key == JOIN
    }

    pub(super) fn for_two(&self) -> bool {
        self.hosts() || self.joins()
    }

    /// Whether the cursor may stand on a row. The joining player does not
    /// choose what the host chooses.
    pub(super) fn usable(&self, row: Row) -> bool {
        match row {
            Row::Address => self.joins() && self.page == Page::Selection,
            Row::OtherPlayer => false,
            Row::Car | Row::Location | Row::Route | Row::Laps => !self.joins(),
            _ => true,
        }
    }

    /// Left and right do not change this row: the host's choice, a name, an
    /// address, which is typed, or a row that only opens something.
    pub(super) fn fixed(&self, index: usize) -> bool {
        self.page != Page::DriverAids
            && self.rows().get(index).is_some_and(|row| matches!(row, Row::Address | Row::Update | Row::Replays | Row::MoreTracks) || !self.usable(*row))
    }

    /// Continue on the first page: whether Race Options may open.
    pub(super) fn may_continue(&mut self) -> bool {
        if !self.joins() || self.two.offer.is_some() {
            return true;
        }
        if net_lobby::address(&self.two.address).is_some() {
            if !self.two.calling {
                self.two.hang_up();
                self.two.calling = true;
            }
        } else {
            self.two.failed("Type the host's address first, such as 192.168.1.20");
            self.cursor = self.rows().iter().position(|r| *r == Row::Address).unwrap_or(0);
        }
        false
    }

    fn open_selection(&mut self) {
        if self.page != Page::Selection {
            self.page = Page::Selection;
            self.cursor = self.selection_cursor.min(self.rows().len() - 1);
        }
    }

    /// The values of the rows that the host fills for the joining player.
    pub(super) fn not_known_yet(&self, row: Row) -> bool {
        self.joins() && self.two.offer.is_none() && matches!(row, Row::Car | Row::Location | Row::Route | Row::Laps)
    }

    pub(super) fn address_row(&self) -> (String, String) {
        if self.hosts() {
            return ("Your Address".into(), self.two.here.clone());
        }
        let typing = self.page == Page::Selection && self.rows().get(self.cursor) == Some(&Row::Address);
        let text = &self.two.address;
        let value = match (typing, text.is_empty()) {
            (true, _) => format!("{text}_"),
            (false, true) => "-".into(),
            (false, false) => text.clone(),
        };
        ("Host's Address".into(), value)
    }

    pub(super) fn other_row(&self) -> (String, String) {
        let value = match &self.two.other {
            None => "Waiting".into(),
            Some(other) if other.ready => format!("{} - Ready", self.two.other_name()),
            Some(_) => self.two.other_name(),
        };
        ("Other Player".into(), value)
    }

    /// The words under the page.
    pub(super) fn help_for_two(&self) -> String {
        let two = &self.two;
        if let Some(trouble) = &two.trouble {
            return trouble.clone();
        }
        let name = two.other_name();
        match (self.page == Page::Selection, self.hosts()) {
            (true, true) => "Continue opens the race for the other player.".into(),
            (true, false) if two.offer.is_some() && two.somebody() => format!("{name} waits for you."),
            (true, false) if two.unanswered => "No answer yet. Is the host's page open, and nobody else there?".into(),
            (true, false) if two.calling => "Calling ...".into(),
            (true, false) => "Type the address that the host's page shows.".into(),
            (false, true) if two.other.is_none() => format!(
                "The other player needs this address and will see it. Over the internet it is your public address, \
                 and your router must forward UDP port {}; or both of you use a virtual network (VPN).",
                self.two.port,
            ),
            (false, false) if two.other.is_none() => "The host does not answer.".into(),
            (false, _) if two.ready => format!("Ready. Waiting for {name}."),
            (false, _) => "The race starts when both have pressed Go To Race.".into(),
        }
    }

    /// Take the race that the host offers. A car or a route that this game
    /// does not have ends the call.
    fn take_offer(&mut self, terms: &Terms) {
        let offer = Offer {
            route: terms.route.clone(),
            car: terms.car.clone(),
            laps: u32::from(terms.laps),
            damage: terms.damage,
            heat: terms.heat,
        };
        if self.two.offer.as_ref() == Some(&offer) {
            return;
        }
        let known = self.catalog.find(JOIN).is_some_and(|t| {
            t.cars.contains(&offer.car) && t.layouts.iter().any(|l| l.route == offer.route)
        });
        if !known || !(1..=MAX_LAPS).contains(&offer.laps) {
            self.two.failed("This game does not have the host's car or track");
            return;
        }
        if self.choice.car != offer.car {
            self.choice.livery = Livery::Number(0);
        }
        self.choice.route.clone_from(&offer.route);
        self.choice.car.clone_from(&offer.car);
        self.choice.laps = offer.laps;
        self.two.offer = Some(offer);
        self.catalog.validate_livery(&mut self.choice);
    }
}

/// The open connection of the page.
#[derive(Resource)]
pub(super) struct Room {
    open: Option<(Wish, Lobby)>,
    /// Where this computer waits as a host.
    here: SocketAddr,
    begin: std::time::Instant,
    /// When the call began, s.
    since: f64,
    name: String,
}

/// What the page wants to be connected to.
#[derive(Clone, PartialEq)]
enum Wish {
    Host(Offer),
    Join(SocketAddr),
}

impl Room {
    pub(super) fn new(name: Option<&str>) -> Self {
        Self { open: None, here: Self::here(), begin: std::time::Instant::now(), since: 0., name: name.unwrap_or_default().into() }
    }

    /// Where this computer waits. Checks bind to this machine alone:
    /// `GRID_ONLINE_HERE=127.0.0.1:45000`.
    fn here() -> SocketAddr {
        crate::dev::var("GRID_ONLINE_HERE")
            .ok()
            .and_then(|text| net_lobby::address(&text))
            .unwrap_or(SocketAddr::from(([0, 0, 0, 0], net_lobby::PORT)))
    }

    /// `here` as the other player types it.
    fn shown(here: SocketAddr) -> String {
        let ip = if here.ip().is_unspecified() { net_lobby::own_address() } else { Some(here.ip()) };
        match ip {
            Some(ip) if here.port() == net_lobby::PORT => ip.to_string(),
            Some(ip) => SocketAddr::new(ip, here.port()).to_string(),
            None => "No network".into(),
        }
    }

    fn enter(&self, wish: &Wish) -> std::io::Result<Lobby> {
        let program = env!("CARGO_PKG_VERSION");
        match wish {
            Wish::Host(offer) => Lobby::host(self.here, Terms {
                program: program.into(),
                route: offer.route.clone(),
                car: offer.car.clone(),
                laps: offer.laps.min(255) as u8,
                files: 0,
                damage: offer.damage,
                share: crate::online::shares_touches(),
                heat: offer.heat,
                aids: String::new(),
                name: self.name.clone(),
                look: String::new(),
            }),
            Wish::Join(there) => {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
                Lobby::join(*there, program, &self.name, now.subsec_nanos() ^ std::process::id())
            }
        }
    }
}

fn wish(menu: &Menu) -> Option<Wish> {
    if menu.two.go.is_some() {
        return None;
    }
    if menu.hosts() && menu.page != Page::Selection {
        let c = &menu.choice;
        let damage = menu.aids.values.damage != Damage::Off;
        return Some(Wish::Host(Offer { route: c.route.clone(), car: c.car.clone(), laps: c.laps, damage, heat: menu.heat }));
    }
    (menu.joins() && menu.two.calling).then(|| net_lobby::address(&menu.two.address).map(Wish::Join)).flatten()
}

/// Letters of an address go to its row while the cursor is there.
fn type_address(menu: &mut Menu, keys: &mut MessageReader<bevy::input::keyboard::KeyboardInput>) {
    use bevy::input::{ButtonState, keyboard::KeyCode};
    let here = menu.joins() && menu.page == Page::Selection && menu.exit_prompt.is_none()
        && menu.rows().get(menu.cursor) == Some(&Row::Address);
    if !here {
        keys.clear();
        return;
    }
    let mut text = menu.two.address.clone();
    for key in keys.read().filter(|key| key.state == ButtonState::Pressed) {
        if key.key_code == KeyCode::Backspace {
            text.pop();
            menu.two.typed = true;
        }
        for c in key.text.as_deref().unwrap_or_default().chars() {
            if (c.is_ascii_digit() || c == '.' || c == ':') && text.len() < ADDRESS_MAX {
                text.push(c);
                menu.two.typed = true;
            }
        }
    }
    if text != menu.two.address {
        menu.two.hang_up();
        menu.two.address = text;
        menu.two.typed = true;
    }
}

/// Every frame before the page's own input: typing, and the connection.
pub(super) fn talk(
    mut menu: ResMut<Menu>,
    mut room: ResMut<Room>,
    mut keys: MessageReader<bevy::input::keyboard::KeyboardInput>,
) {
    type_address(&mut menu, &mut keys);
    if !menu.for_two() {
        room.open = None;
        if menu.two != Two::new(menu.two.address.clone(), None) {
            menu.two.hang_up();
        }
        return;
    }
    let now = room.begin.elapsed().as_secs_f64();
    let wish = wish(&menu);
    if room.open.as_ref().map(|(open, _)| open) != wish.as_ref() {
        room.open = None;
        room.since = now;
        if let Some(wish) = wish {
            match room.enter(&wish) {
                Ok(lobby) => {
                    if matches!(wish, Wish::Host(_)) {
                        menu.two.hang_up();
                        menu.two.here = Room::shown(room.here);
                        menu.two.port = room.here.port();
                    }
                    log_line!("race_for_two version=1 event=open side={}", if menu.hosts() { "host" } else { "join" });
                    room.open = Some((wish, lobby));
                }
                Err(error) => {
                    let port = room.here.port();
                    log_line!("race_for_two version=1 event=failed error={error}");
                    menu.two.failed(&format!("Port {port} of this computer is not free"));
                    menu.open_selection();
                }
            }
        }
    }
    let (since, here) = (room.since, room.here);
    let Some((_, lobby)) = room.open.as_mut() else {
        (menu.two.other, menu.two.ready) = (None, false);
        return;
    };
    lobby.set_ready(menu.two.ready);
    lobby.update(now);
    if menu.joins() {
        if let Some(why) = lobby.refused() {
            let why = why.to_owned();
            log_line!("race_for_two version=1 event=refused why={why:?}");
            menu.two.failed(&why);
            menu.open_selection();
            return;
        }
        if let Some(terms) = lobby.terms().cloned() {
            menu.take_offer(&terms);
        }
        if !menu.two.calling {
            menu.open_selection();
            return;
        }
        menu.two.unanswered = lobby.other().is_none() && now - since > PATIENCE;
    }
    if menu.two.other.is_some() != lobby.other().is_some() {
        log_line!("race_for_two version=1 event=other here={}", lobby.other().is_some());
    }
    menu.two.ready = lobby.ready();
    menu.two.other = lobby.other().cloned();
    if lobby.goes(now) {
        menu.two.go = if menu.hosts() {
            Some(Go { side: "online_host", address: here, guest: lobby.other_ip() })
        } else {
            net_lobby::address(&menu.two.address).map(|address| Go { side: "online_join", address, guest: None })
        };
        // The race takes the port.
        room.open = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu(key: &str) -> Menu {
        let mut catalog = Catalog::build(None, &Labels::default(), &|_| true, |_, _| 20, |_| Some((Course::Circuit, 20)));
        catalog.add_race_for_two();
        Menu::new(catalog, &Choice { key: key.into(), ..Choice::default() })
    }

    fn press(f: impl Fn(&mut Nav)) -> Nav {
        let mut nav = Nav::default();
        f(&mut nav);
        nav
    }

    fn terms(menu: &Menu) -> Terms {
        Terms {
            program: "1".into(),
            route: menu.choice.route.clone(),
            car: menu.choice.car.clone(),
            laps: 5,
            files: 0,
            damage: false,
            share: true,
            heat: grid_tools::heat::Options { tyres: true, brakes: false },
            aids: String::new(),
            name: "Anna".into(),
            look: String::new(),
        }
    }

    /// Every other discipline keeps its arrows.
    #[test]
    fn only_a_race_for_two_has_fixed_rows() {
        let mut m = menu(HOST);
        let keys: Vec<String> = m.catalog.types.iter().map(|t| t.key.clone()).filter(|key| key != JOIN).collect();
        for key in keys {
            m.choice.key.clone_from(&key);
            for page in [Page::Selection, Page::Options, Page::DriverAids] {
                m.page = page;
                let any = (0..m.rows().len()).any(|i| m.fixed(i));
                assert_eq!(any, key == HOST && page == Page::Options, "{key} {page:?}");
            }
        }
    }

    /// A row that only opens something: an arrow would promise a choice.
    #[test]
    fn the_replays_and_an_update_have_no_arrows() {
        let mut m = menu(HOST);
        m.choice.key = m.catalog.types.iter().map(|t| t.key.clone()).find(|key| key != JOIN && key != HOST).unwrap();
        (m.page, m.replays, m.more_tracks, m.update_row) = (Page::Selection, true, true, Some("v9".into()));
        let fixed: Vec<Row> = (0..m.rows().len()).filter(|&i| m.fixed(i)).map(|i| m.rows()[i]).collect();
        assert_eq!(fixed, [Row::Update, Row::Replays, Row::MoreTracks]);
    }

    #[test]
    fn the_host_chooses_and_waits_on_race_options() {
        let mut m = menu(HOST);
        assert_eq!(m.rows(), [Row::Discipline, Row::Car, Row::Location, Row::Route, Row::Laps]);
        assert!(wish(&m).is_none(), "nothing listens while choosing");
        m.heat.brakes = true;
        m.step(press(|n| n.select = true));
        assert_eq!(m.rows(), [Row::Address, Row::OtherPlayer, Row::DriverAids, Row::GoToRace]);
        assert!(matches!(wish(&m), Some(Wish::Host(offer)) if offer.heat == m.heat));
        // Nobody is there: Go To Race waits.
        assert_eq!(m.step(press(|n| n.select = true)), None);
        assert!(!m.two.ready);
        m.two.other = Some(net_lobby::Other { name: "Boris".into(), ready: false });
        assert_eq!(m.step(press(|n| n.select = true)), None);
        assert!(m.two.ready);
        assert_eq!(m.other_row().1, "Boris");
        // The cursor stays off the rows that only tell something.
        m.step(press(|n| n.down = true));
        assert_eq!(m.rows()[m.cursor], Row::DriverAids);
        // Back takes the word back first, then leaves the page and closes the room.
        m.step(press(|n| n.back = true));
        assert!(!m.two.ready && m.page == Page::Options);
        m.step(press(|n| n.back = true));
        assert!(m.page == Page::Selection && wish(&m).is_none());
    }

    #[test]
    fn the_joining_player_types_an_address_and_gets_the_race() {
        let labels = Labels::default();
        let mut m = menu(JOIN);
        assert_eq!(m.rows()[..3], [Row::Discipline, Row::Address, Row::Car]);
        assert_eq!(m.view(&labels).rows[2].1, "The host chooses");
        assert_eq!(m.view(&labels).subtitle, "Join a Race for Two");
        assert_eq!(m.plates()[..2], [Some("discipline"), Some("car")], "the address stands on a plate like any row");
        // Without an address Continue leads to its row and calls nobody.
        m.step(press(|n| n.select = true));
        assert_eq!(m.rows()[m.cursor], Row::Address);
        assert!(wish(&m).is_none());
        m.two.address = "127.0.0.1".into();
        m.step(press(|n| n.select = true));
        assert!(wish(&m) == Some(Wish::Join("127.0.0.1:45000".parse().unwrap())));
        assert_eq!(m.page, Page::Selection, "the race is not known yet");
        let offered = terms(&m);
        m.take_offer(&offered);
        assert_eq!(m.choice.laps, 5);
        // The host's rules replace this player's, either way.
        let own = "[assists]\ndamage=realistic\n[drive]\nrealistic_brakes = on\n";
        let mut race = crate::settings::Settings::new();
        race.apply(&m.two.with_rules(own), Path::new(".")).unwrap();
        assert_eq!((race.heat.tyres, race.heat.brakes), (true, false));
        assert!(m.two.with_rules(own).contains("damage=off"));
        assert_ne!(m.view(&labels).rows[2].1, "The host chooses");
        assert!(m.view(&labels).subtitle.ends_with(&m.layout().venue));
        let fixed = |m: &Menu| (0..m.rows().len()).filter(|&i| m.fixed(i)).map(|i| m.rows()[i]).collect::<Vec<_>>();
        assert_eq!(fixed(&m), [Row::Address, Row::Car, Row::Location, Row::Route, Row::Laps]);
        // The host's rows cannot be changed here.
        let before = m.choice.clone();
        m.change(Row::Laps, true);
        m.click(2);
        m.click(2);
        assert_eq!(m.choice, before);
        m.step(press(|n| n.select = true));
        assert_eq!(m.page, Page::Options);
        assert_eq!(fixed(&m), [Row::Address, Row::OtherPlayer]);
    }

    #[test]
    fn a_race_this_game_does_not_have_ends_the_call() {
        let mut m = menu(JOIN);
        (m.two.address, m.two.calling) = ("127.0.0.1".into(), true);
        let before = m.choice.clone();
        let good = terms(&m);
        let (own_car, own_route) = (good.car.as_str(), good.route.as_str());
        for (car, route, laps) in [
            ("../bmw", own_route, 5), ("", own_route, 5), ("bmw", "../../secret", 5), ("bmw", "C:/x", 5),
            (own_car, "", 5), (own_car, own_route, 0), (own_car, own_route, 200),
        ] {
            m.two.calling = true;
            m.take_offer(&Terms { car: car.into(), route: route.into(), laps, ..good.clone() });
            assert!(m.two.offer.is_none() && wish(&m).is_none(), "{car} {route} {laps}");
            assert!(m.help_for_two().contains("does not have"));
        }
        assert_eq!(m.choice, before, "nothing of it is taken over");
    }

    /// The socket is open on the host's Race Options and while a call runs,
    /// and in no other place of Race Day.
    #[test]
    fn the_connection_is_open_only_while_hosting_or_joining() {
        let free = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let here = free.local_addr().unwrap();
        drop(free);
        let mut app = App::new();
        app.add_message::<bevy::input::keyboard::KeyboardInput>()
            .insert_resource(menu(HOST))
            .insert_resource(Room { here, ..Room::new(Some("Anna")) })
            .add_systems(Update, talk);
        let at = |app: &mut App, key: &str, page: Page, calling: bool| {
            {
                let mut m = app.world_mut().resource_mut::<Menu>();
                m.choice.key = key.into();
                m.page = page;
                m.two.address = "127.0.0.1:9".into();
                m.two.calling = calling;
            }
            app.update();
            // Somebody else can have the port while nobody hosts.
            let taken = std::net::UdpSocket::bind(here).is_err();
            (app.world().resource::<Room>().open.is_some(), taken)
        };
        let keys: Vec<String> = app.world().resource::<Menu>().catalog.types.iter().map(|t| t.key.clone()).collect();
        assert!(keys.len() > 3);
        for key in keys.iter().filter(|key| *key != HOST) {
            for page in [Page::Selection, Page::Options, Page::DriverAids] {
                assert_eq!(at(&mut app, key, page, false), (false, false), "{key} {page:?}");
            }
        }
        assert_eq!(at(&mut app, HOST, Page::Selection, false), (false, false));
        assert_eq!(at(&mut app, HOST, Page::Options, false), (true, true));
        assert_eq!(at(&mut app, HOST, Page::DriverAids, false), (true, true));
        assert_eq!(at(&mut app, HOST, Page::Selection, false), (false, false));
        // The joining side opens a socket of its own, not the host's port.
        assert_eq!(at(&mut app, JOIN, Page::Selection, true), (true, false));
        assert_eq!(at(&mut app, "time_trial", Page::Selection, true), (false, false));
        // Once both go, the race takes over.
        app.world_mut().resource_mut::<Menu>().two.go = Some(Go { side: "online_host", address: here, guest: None });
        assert_eq!(at(&mut app, HOST, Page::Options, false), (false, false));
    }

    #[test]
    fn the_profile_names_the_side_and_reads_back() {
        let m = menu(HOST);
        let text = race_profile(Kind::Two, &m.choice, 0);
        let text = crate::settings::with_keys(&text, "game", &[
            ("online_host", Some("127.0.0.1:45000".into())), ("online_guest", Some("127.0.0.1".into())),
        ]);
        let mut read = crate::settings::Settings::new();
        read.apply(&text, Path::new(".")).unwrap();
        assert_eq!(read.online, Some((true, "127.0.0.1:45000".into())));
        assert_eq!(read.online_guest, Some("127.0.0.1".parse().unwrap()));
        assert_eq!((read.opponents, read.laps), (None, Some(3)));
    }

    /// Real key events: digits and dots go in, letters do not, Backspace takes
    /// one out, and only the address row listens.
    #[test]
    fn the_keyboard_writes_the_address() {
        use bevy::input::{ButtonState, keyboard::{Key, KeyCode, KeyboardInput}};
        let mut app = App::new();
        app.add_message::<KeyboardInput>()
            .insert_resource(menu(JOIN))
            .insert_resource(Room::new(Some("Boris")))
            .add_systems(Update, talk);
        let type_keys = |app: &mut App, text: &str| {
            for c in text.chars() {
                let (key_code, text) = if c == '<' { (KeyCode::Backspace, None) } else { (KeyCode::KeyA, Some(c.to_string().into())) };
                for state in [ButtonState::Pressed, ButtonState::Released] {
                    app.world_mut().write_message(KeyboardInput {
                        key_code, logical_key: Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified),
                        state, text: text.clone(), repeat: false, window: Entity::PLACEHOLDER,
                    });
                }
            }
            app.update();
            app.world().resource::<Menu>().two.address.clone()
        };
        assert_eq!(type_keys(&mut app, "192"), "", "the cursor is on another row");
        let row = app.world().resource::<Menu>().rows().iter().position(|r| *r == Row::Address).unwrap();
        app.world_mut().resource_mut::<Menu>().cursor = row;
        assert_eq!(type_keys(&mut app, "192.168.x1.29<0"), "192.168.1.20");
        assert_eq!(type_keys(&mut app, ":45001"), "192.168.1.20:45001");
        assert!(app.world().resource::<Room>().open.is_none(), "nobody is called while typing");
    }

    /// The way from Go To Race to the race and back to the page, through the
    /// files on disk.
    #[test]
    fn both_sides_start_the_race_and_find_the_address_again() {
        let dir = std::env::temp_dir().join(format!("grid-race-for-two-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (key, side, host) in [(HOST, "online_host", true), (JOIN, "online_join", false)] {
            let saving = Saving { game_root: dir.clone(), settings: dir.join("settings.ini"), profile: dir.join(PROFILE) };
            std::fs::write(&saving.settings, "[game]\nplayer_name = Anna\n").unwrap();
            let mut m = menu(key);
            m.two.address = "127.0.0.1:45000".into();
            let address: SocketAddr = "127.0.0.1:45000".parse().unwrap();
            m.two.go = Some(Go { side, address, guest: host.then(|| address.ip()) });
            go(&saving, Kind::Two, &m.choice, m.aids.values, true, &m.catalog, &m.two).unwrap();
            let read = |file: &Path| {
                let mut s = crate::settings::Settings::new();
                s.apply(&std::fs::read_to_string(file).unwrap(), &dir).unwrap();
                s
            };
            assert_eq!(read(&saving.profile).online, Some((host, "127.0.0.1:45000".into())));
            let kept = read(&saving.settings);
            assert_eq!(kept.player_name.as_deref(), Some("Anna"));
            assert!(kept.event.contains(&("address".into(), "127.0.0.1:45000".into())), "{:?}", kept.event);
            assert_eq!(saved(&kept.event), m.choice);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
