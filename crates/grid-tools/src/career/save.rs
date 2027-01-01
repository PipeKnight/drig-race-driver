//! The port's own career save (AUTHORED, docs/CAREER_RESEARCH.md §9.4): a
//! versioned UTF-8 text document, one `key value…` line per field, ended by
//! an FNV-1a 64 checksum of the lines before it. The original's encrypted
//! container (docs §9) is not reused.
//!
//! Database rows are referred to by their database ids, as the original
//! does.
use std::collections::BTreeSet;

use super::data::Region;
use super::state::{Career, GarageScene, HiredTeamMate, MINOR_SLOTS, OffRoad, OwnedCar, SeasonEntry, SeasonTotals, TeamLivery};

pub const MAGIC: &str = "grid-career";
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "career save: {}", self.0)
    }
}

impl std::error::Error for Error {}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn entry_text(e: &SeasonEntry) -> String {
    match e {
        SeasonEntry::Event(id) => format!("event {id}"),
        SeasonEntry::DriverOffer(id) => format!("offer {id}"),
    }
}

/// The save document of a career.
pub fn write(c: &Career) -> Result<String, Error> {
    if c.team_name.contains(['\n', '\r']) {
        return Err(Error("team name has a line break".into()));
    }
    let mut lines = vec![format!("{MAGIC} {VERSION}")];
    let mut put = |s: String| lines.push(s);
    put(format!("first_race_done {}", c.first_race_done as u8));
    if c.off_road != OffRoad::Unasked {
        put(format!("off_road {}", c.off_road as u8));
    }
    if let Some(presented) = &c.presented {
        let flags = |key: &str, licences: bool| {
            presented.iter().filter(|s| s.licence().is_some() == licences).fold(key.to_owned(), |line, s| line + " " + s.flag())
        };
        put(flags("presented", false));
        if c.licence_scenes {
            put(flags("licence_scenes", true));
        }
    }
    let o = c.race_options;
    let damage = if o.realistic_damage { "" } else { " 0" };
    put(format!("race_options {} {} {}{damage}", o.star_level, o.pro_mode as u8, o.head_camera as u8));
    put(format!("money {}", c.money));
    put(format!(
        "reputation {}",
        c.reputation.map(|r| r.to_string()).join(" ")
    ));
    if let Some(region) = c.last_licence_region {
        put(format!("last_licence_region {}", region.key()));
    }
    put(format!("season_number {}", c.season_number));
    put(format!("team_founded {}", c.team_founded as u8));
    put(format!("team_name {}", c.team_name));
    if let Some(l) = c.team_livery {
        let [a, b, d] = l.colours;
        put(format!("team_livery {} {a} {b} {d} {}", l.pattern, l.number));
    }
    let owned = c.cars.iter().map(|car| ("car", car)).chain(c.parked_cars.iter().map(|car| ("parked_car", car)));
    for (key, car) in owned {
        put(format!(
            "{key} {} {} {} {} {} {:?} {:?} {}{}",
            car.vehicle_id,
            car.livery,
            car.race_wins,
            car.event_wins,
            car.major_crashes,
            car.odometer_m,
            car.carry.wash_m,
            car.carry.terminal_damage,
            car.carry.deformation.map_or(String::new(), |d| format!(" {}", crate::career::carry::snapshot_hex(&d)))
        ));
        // Its own line: the car line ends in an optional part.
        if car.paid != 0 {
            put(format!("{key}_paid {}", car.paid));
        }
    }
    if let Some(t) = &c.team_mate {
        put(format!("team_mate {} {}", t.driver_id, t.winnings_percentage));
    }
    put(format!("team_mate_spending {}", c.team_mate_spending));
    put(format!("season_earnings {}", c.season_earnings));
    put(format!("season_event_wins {}", c.season_event_wins));
    put(format!("season_reputation {}", c.season_reputation));
    let p = c.previous_totals;
    put(format!("previous_totals {} {} {}", p.event_wins, p.money, p.reputation));
    for o in &c.sponsor_offers {
        put(format!("sponsor_offer {o}"));
    }
    for o in &c.sponsors_seen {
        put(format!("sponsor_seen {o}"));
    }
    if let Some(o) = c.major_sponsor {
        put(format!("major_sponsor {o}"));
    }
    for (i, o) in c.minor_sponsors.iter().enumerate() {
        if let Some(o) = o {
            put(format!("minor_sponsor {i} {o}"));
        }
    }
    for (e, pot) in &c.reputation_pots {
        put(format!("reputation_pot {e} {pot}"));
    }
    for o in &c.completed_offers {
        put(format!("completed_offer {o}"));
    }
    if let Some([us, europe, japan]) = c.offer_slots {
        put(format!("offer_slots {us} {europe} {japan}"));
    }
    if !c.team_mate_pool.is_empty() {
        let ids: Vec<String> = c.team_mate_pool.iter().map(i32::to_string).collect();
        put(format!("team_mate_pool {}", ids.join(" ")));
    }
    for (e, pos) in &c.event_results {
        put(format!("event_result {e} {pos}"));
    }
    for (e, wins) in &c.event_wins {
        put(format!("event_win {e} {wins}"));
    }
    for e in &c.season {
        put(format!("season {}", entry_text(e)));
    }
    for e in &c.previous_season {
        put(format!("previous_season {}", entry_text(e)));
    }
    put(format!("lemans_refused {}", c.lemans_refused as u8));
    for r in 0..4 {
        if c.guests_due[r] || c.guests_raced[r] {
            put(format!("guests {r} {} {}", c.guests_due[r] as u8, c.guests_raced[r] as u8));
        }
    }
    for (vehicle, livery) in &c.mod_liveries {
        put(format!("mod_livery {vehicle} {livery}"));
    }
    for e in &c.head_to_heads {
        put(format!("head_to_head {e}"));
    }
    if let Some(car) = c.car_won {
        put(format!("car_won {car}"));
    }
    put(format!("game_completed {}", c.game_completed as u8));
    for name in &c.films_seen {
        put(format!("film_seen {name}"));
    }
    for (layout, n) in &c.layout_races {
        put(format!("layout_races {layout} {n}"));
    }
    put(format!("races_won {}", c.races_won));
    put(format!("races_lost {}", c.races_lost));
    if c.wrecked_races > 0 {
        put(format!("wrecked_races {}", c.wrecked_races));
    }
    // The leaderboards in full, as the original's save (0x64A660) [V].
    let lb = &c.leaderboards;
    put(format!("lb_counter {}", lb.counter));
    if let Some(best) = lb.best_driver {
        put(format!("lb_best_driver {best}"));
    }
    for (key, list) in [("lb_driver", &lb.drivers), ("lb_team", &lb.teams)] {
        for e in list {
            put(format!("{key} {} {} {} {}", e.id, e.value, e.rank, e.change));
        }
    }
    let g = &c.guide;
    for (message, n) in &g.played {
        put(format!("guide_played {message} {n}"));
    }
    if (g.balance, g.biggest_win) != (0, 0) {
        put(format!("guide_money {} {}", g.balance, g.biggest_win));
    }
    for (rank, region) in &g.hints {
        put(format!("guide_hint {rank} {region}"));
    }
    for &podium in &g.podiums {
        put(format!("guide_podium {}", podium as u8));
    }
    if g.own_events > 0 {
        put(format!("guide_events {}", g.own_events));
    }
    if let Some(best) = lb.best_team {
        put(format!("lb_best_team {best}"));
    }
    super::ebay::write(&c.ebay, &mut put);
    let mut body = lines.join("\n");
    body.push('\n');
    Ok(sealed(&body))
}

/// The document of these lines: their checksum added.
pub(super) fn sealed(body: &str) -> String {
    format!("{body}checksum {:016x}\n", fnv1a(body.as_bytes()))
}

fn num<T: std::str::FromStr>(s: Option<&str>, key: &str) -> Result<T, Error> {
    s.and_then(|v| v.parse().ok())
        .ok_or_else(|| Error(format!("{key}: bad or missing number")))
}

fn flag(s: Option<&str>, key: &str) -> Result<bool, Error> {
    match s {
        Some("0") => Ok(false),
        Some("1") => Ok(true),
        _ => Err(Error(format!("{key}: expected 0 or 1"))),
    }
}

fn season_entry(kind: Option<&str>, id: Option<&str>, key: &str) -> Result<SeasonEntry, Error> {
    let id = num(id, key)?;
    match kind {
        Some("event") => Ok(SeasonEntry::Event(id)),
        Some("offer") => Ok(SeasonEntry::DriverOffer(id)),
        _ => Err(Error(format!("{key}: expected event or offer"))),
    }
}

/// Reads a save document. The checksum and version must match; unknown keys
/// are an error so that a newer save is not silently truncated.
pub fn read(text: &str) -> Result<Career, Error> {
    let body_end = text
        .rfind("checksum ")
        .ok_or_else(|| Error("no checksum".into()))?;
    let (body, tail) = text.split_at(body_end);
    let stored = u64::from_str_radix(tail["checksum ".len()..].trim(), 16)
        .map_err(|_| Error("bad checksum".into()))?;
    if fnv1a(body.as_bytes()) != stored {
        return Err(Error("checksum mismatch".into()));
    }
    let mut lines = body.lines();
    let mut head = lines.next().unwrap_or("").split(' ');
    if head.next() != Some(MAGIC) {
        return Err(Error("not a career save".into()));
    }
    let version: u32 = num(head.next(), "version")?;
    if version != VERSION {
        return Err(Error(format!("unsupported version {version}")));
    }
    // Saves from before the offer slots have no `offer_slots` line.
    let mut c = Career { offer_slots: None, ..Career::new() };
    let mut first_race = None;
    // Saves from before the garage's scenes, or from before the licences' ones.
    let mut presented: Option<BTreeSet<GarageScene>> = None;
    c.licence_scenes = false;
    for line in lines {
        let (key, rest) = line.split_once(' ').unwrap_or((line, ""));
        let mut f = rest.split(' ');
        match key {
            "presented" | "licence_scenes" => {
                c.licence_scenes |= key == "licence_scenes";
                let presented = presented.get_or_insert_default();
                for flag in f.filter(|flag| !flag.is_empty()) {
                    let scene = GarageScene::ALL.into_iter().find(|s| s.flag() == flag);
                    presented.insert(scene.ok_or_else(|| Error(format!("no garage scene {flag}")))?);
                }
            }
            "first_race_done" => first_race = Some(flag(f.next(), key)?),
            "off_road" => {
                let step: usize = num(f.next(), key)?;
                c.off_road = *OffRoad::ALL.get(step).ok_or_else(|| Error(format!("{key}: no step {step}")))?;
            }
            "race_options" => {
                c.race_options = super::state::RaceOptions {
                    star_level: num(f.next(), key)?,
                    pro_mode: flag(f.next(), key)?,
                    head_camera: flag(f.next(), key)?,
                    // Written only when it is off.
                    realistic_damage: f.next().map_or(Ok(true), |v| flag(Some(v), key))?,
                };
                if c.race_options.star_level > 5 {
                    return Err(Error(format!("{key}: difficulty outside 0 to 5")));
                }
            }
            "money" => c.money = num(f.next(), key)?,
            "reputation" => {
                for r in &mut c.reputation {
                    *r = num(f.next(), key)?;
                }
            }
            "last_licence_region" => {
                c.last_licence_region = Some(Region::from_key(rest)
                    .filter(|region| matches!(region, Region::Europe | Region::UnitedStates | Region::Japan))
                    .ok_or_else(|| Error(format!("{key}: invalid promotion region")))?);
            }
            "season_number" => c.season_number = num(f.next(), key)?,
            "team_founded" => c.team_founded = flag(f.next(), key)?,
            "team_name" => c.team_name = rest.to_owned(),
            // Older saves end after the livery: a car with no history.
            "car" | "parked_car" => (if key == "car" { &mut c.cars } else { &mut c.parked_cars }).push(OwnedCar {
                vehicle_id: num(f.next(), key)?,
                livery: num(f.next(), key)?,
                race_wins: f.next().map_or(Ok(0), |v| num(Some(v), key))?,
                event_wins: f.next().map_or(Ok(0), |v| num(Some(v), key))?,
                major_crashes: f.next().map_or(Ok(0), |v| num(Some(v), key))?,
                odometer_m: f.next().map_or(Ok(0.0), |v| num(Some(v), key))?,
                paid: 0,
                carry: crate::career::carry::Carry {
                    wash_m: f.next().map_or(Ok(0.0), |v| num(Some(v), key))?,
                    terminal_damage: f.next().map_or(Ok(0), |v| num(Some(v), key))?,
                    // Saves before the snapshot (row 144) end at the count.
                    deformation: f
                        .next()
                        .map(|v| crate::career::carry::snapshot_from_hex(v).ok_or_else(|| Error(format!("{key}: bad deformation snapshot"))))
                        .transpose()?,
                },
            }),
            // The car of the line before.
            "car_paid" | "parked_car_paid" => {
                let cars = if key == "car_paid" { &mut c.cars } else { &mut c.parked_cars };
                cars.last_mut().ok_or_else(|| Error(format!("{key}: no car before it")))?.paid = num(f.next(), key)?;
            }
            "team_mate" => {
                c.team_mate = Some(HiredTeamMate {
                    driver_id: num(f.next(), key)?,
                    winnings_percentage: num(f.next(), key)?,
                })
            }
            "team_mate_spending" => c.team_mate_spending = num(f.next(), key)?,
            "season_earnings" => c.season_earnings = num(f.next(), key)?,
            "team_livery" => {
                c.team_livery = Some(TeamLivery {
                    pattern: num(f.next(), key)?,
                    colours: [num(f.next(), key)?, num(f.next(), key)?, num(f.next(), key)?],
                    number: num(f.next(), key)?,
                })
            }
            "season_event_wins" => c.season_event_wins = num(f.next(), key)?,
            "season_reputation" => c.season_reputation = num(f.next(), key)?,
            "previous_totals" => {
                c.previous_totals = SeasonTotals {
                    event_wins: num(f.next(), key)?,
                    money: num(f.next(), key)?,
                    reputation: num(f.next(), key)?,
                }
            }
            "sponsor_offer" => c.sponsor_offers.push(num(f.next(), key)?),
            "sponsor_seen" => {
                c.sponsors_seen.insert(num(f.next(), key)?);
            }
            "major_sponsor" => c.major_sponsor = Some(num(f.next(), key)?),
            "minor_sponsor" => {
                let slot: usize = num(f.next(), key)?;
                if slot >= MINOR_SLOTS {
                    return Err(Error(format!("minor sponsor slot {slot}")));
                }
                c.minor_sponsors[slot] = Some(num(f.next(), key)?);
            }
            "reputation_pot" => {
                let e = num(f.next(), key)?;
                c.reputation_pots.insert(e, num(f.next(), key)?);
            }
            "completed_offer" => {
                c.completed_offers.insert(num(f.next(), key)?);
            }
            "offer_slots" => c.offer_slots = Some([num(f.next(), key)?, num(f.next(), key)?, num(f.next(), key)?]),
            "team_mate_pool" => c.team_mate_pool = f.map(|v| num(Some(v), key)).collect::<Result<_, _>>()?,
            "event_result" => {
                let e = num(f.next(), key)?;
                c.event_results.insert(e, num(f.next(), key)?);
            }
            "event_win" => {
                let e = num(f.next(), key)?;
                c.event_wins.insert(e, num(f.next(), key)?);
            }
            "season" => c.season.push(season_entry(f.next(), f.next(), key)?),
            "previous_season" => c
                .previous_season
                .push(season_entry(f.next(), f.next(), key)?),
            "lemans_refused" => c.lemans_refused = flag(f.next(), key)?,
            "mod_livery" => {
                let vehicle = num(f.next(), key)?;
                c.mod_liveries.insert(vehicle, num(f.next(), key)?);
            }
            "guests" => {
                let r: usize = num(f.next(), key)?;
                if r >= 4 {
                    return Err(Error(format!("{key}: rank {r} out of range")));
                }
                c.guests_due[r] = flag(f.next(), key)?;
                c.guests_raced[r] = flag(f.next(), key)?;
            }
            "head_to_head" => {
                c.head_to_heads.insert(num(f.next(), key)?);
            }
            "car_won" => c.car_won = Some(num(f.next(), key)?),
            "game_completed" => c.game_completed = flag(f.next(), key)?,
            "film_seen" => {
                c.films_seen.insert(f.next().ok_or_else(|| Error("film_seen: no name".into()))?.to_owned());
            }
            "layout_races" => {
                let layout = num(f.next(), key)?;
                c.layout_races.insert(layout, num(f.next(), key)?);
            }
            "races_won" => c.races_won = num(f.next(), key)?,
            "races_lost" => c.races_lost = num(f.next(), key)?,
            "wrecked_races" => c.wrecked_races = num(f.next(), key)?,
            "lb_counter" => c.leaderboards.counter = num(f.next(), key)?,
            "lb_best_driver" => c.leaderboards.best_driver = Some(num(f.next(), key)?),
            "lb_best_team" => c.leaderboards.best_team = Some(num(f.next(), key)?),
            "guide_played" => {
                let message = f.next().unwrap_or("").to_string();
                c.guide.played.insert(message, num(f.next(), key)?);
            }
            "guide_money" => {
                c.guide.balance = num(f.next(), key)?;
                c.guide.biggest_win = num(f.next(), key)?;
            }
            "guide_hint" => {
                let rank = num(f.next(), key)?;
                c.guide.hints.insert((rank, num(f.next(), key)?));
            }
            "guide_podium" => c.guide.podiums.push(flag(f.next(), key)?),
            "guide_events" => c.guide.own_events = num(f.next(), key)?,
            "lb_driver" | "lb_team" => {
                let e = super::leaderboard::Entry {
                    id: num(f.next(), key)?,
                    value: num(f.next(), key)?,
                    rank: num(f.next(), key)?,
                    change: num(f.next(), key)?,
                };
                if key == "lb_driver" {
                    c.leaderboards.drivers.push(e);
                } else {
                    c.leaderboards.teams.push(e);
                }
            }
            "" => {}
            other => {
                if !super::ebay::read(&mut c.ebay, other, rest).map_err(Error)? {
                    return Err(Error(format!("unknown key {other}")));
                }
            }
        }
    }
    c.first_race_done = first_race.unwrap_or_else(|| c.has_progress());
    c.presented = presented;
    c.ebay.loaded();
    Ok(c)
}

/// Writes a save atomically: a temporary file next to `path`, then rename.
pub fn store(path: &std::path::Path, c: &Career) -> Result<(), Box<dyn std::error::Error>> {
    let text = write(c)?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn load(path: &std::path::Path) -> Result<Career, Box<dyn std::error::Error>> {
    Ok(read(&grid_formats::game_fs::read_to_string(path)?)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seen_films_round_trip_and_older_saves_have_none() {
        let mut c = Career::new();
        let without = write(&c).unwrap();
        assert!(!without.contains("film_seen") && read(&without).unwrap().films_seen.is_empty());
        c.films_seen.extend(["Drift_GP".to_owned(), "Stock_Car".to_owned()]);
        assert_eq!(read(&write(&c).unwrap()).unwrap().films_seen, c.films_seen);
    }

    #[test]
    fn event_wins_round_trip_and_older_saves_have_none() {
        let mut c = Career::new();
        let without = write(&c).unwrap();
        assert!(!without.contains("event_win "));
        assert!(read(&without).unwrap().event_wins.is_empty());
        c.event_wins.insert(7, 3);
        let text = write(&c).unwrap();
        assert!(text.contains("\nevent_win 7 3\n"), "{text}");
        assert_eq!(read(&text).unwrap(), c);
    }

    /// Each car keeps its price, wherever it stands, and an older save has none.
    #[test]
    fn what_a_car_cost_survives_a_save() {
        let car = |vehicle_id, paid| OwnedCar {
            vehicle_id, livery: 0, race_wins: 0, event_wins: 0, major_crashes: 0, odometer_m: 0., paid, carry: Default::default(),
        };
        let mut c = Career::new();
        c.cars = vec![car(1, 0), car(2, 28_000), car(3, 0)];
        c.parked_cars = vec![car(4, 12_000)];
        let text = write(&c).unwrap();
        assert!(text.contains("\ncar_paid 28000\ncar 3 ") && text.contains("\nparked_car_paid 12000\n"), "{text}");
        assert_eq!(read(&text).unwrap(), c);
        assert!(read(&sealed("grid-career 1\ncar_paid 5\n")).is_err());
    }

    /// A car of the extra content waits outside the garage while it is not sold.
    #[test]
    fn a_car_that_is_not_sold_now_is_kept_aside_and_comes_back() {
        let vehicle = |id, purchasable| (id, crate::career::data::Vehicle {
            id, stem: format!("car{id}"), region: None, class_id: 1, purchasable, purchase_price: 10, sale_price: 5,
            can_enter_le_mans: false, max_maintained_dirt: 0., max_maintained_scratches: 0., max_maintained_dents: 0.,
        });
        let mut cat = crate::career::Catalogue { vehicles: [vehicle(1, true), vehicle(2, true)].into(), ..Default::default() };
        let mut c = Career::new();
        c.money = 20;
        c.buy_car(&cat, 2).unwrap();
        c.buy_car(&cat, 1).unwrap();
        let both = c.clone();
        c.park_cars(&cat);
        assert_eq!(c, both);
        let off = crate::career::Catalogue { vehicles: [vehicle(1, true)].into(), ..Default::default() };
        c.park_cars(&off);
        let ids = |cars: &[OwnedCar]| cars.iter().map(|c| c.vehicle_id).collect::<Vec<_>>();
        assert_eq!((ids(&c.cars), ids(&c.parked_cars)), (vec![1], vec![2]));
        let text = write(&c).unwrap();
        assert!(text.contains("\nparked_car 2 "), "{text}");
        let mut c = read(&text).unwrap();
        cat.vehicles.get_mut(&2).unwrap().purchasable = false;
        c.park_cars(&cat);
        assert_eq!(ids(&c.parked_cars), [2]);
        cat.vehicles.get_mut(&2).unwrap().purchasable = true;
        c.park_cars(&cat);
        assert_eq!((ids(&c.cars), ids(&c.parked_cars)), (vec![1, 2], vec![]));
        assert!(!write(&c).unwrap().contains("parked_car"));
    }

    /// A save from before the first race and the race options: a career under
    /// way is past its first race, an untouched one starts with it.
    #[test]
    fn older_saves_know_whether_the_first_race_is_over() {
        let old = |c: &Career| {
            let text = write(c).unwrap();
            let body = &text[..text.rfind("checksum ").unwrap()];
            let body: String = body
                .lines()
                .filter(|l| !l.starts_with("first_race_done") && !l.starts_with("race_options"))
                .map(|l| format!("{l}\n"))
                .collect();
            read(&format!("{body}checksum {:016x}\n", fnv1a(body.as_bytes()))).unwrap()
        };
        let mut c = Career::new();
        assert!(!old(&c).first_race_done);
        c.money = 100;
        assert!(old(&c).first_race_done);
        // Written now, the flag is what it is, and the options come back.
        c.race_options = super::super::state::RaceOptions { star_level: 5, pro_mode: true, head_camera: true, ..Default::default() };
        assert!(write(&c).unwrap().contains("\nrace_options 5 1 1\n"));
        assert_eq!(read(&write(&c).unwrap()).unwrap(), c);
        c.race_options.realistic_damage = false;
        assert_eq!(read(&write(&c).unwrap()).unwrap(), c);
    }

    /// A save from the day the garage's scenes came knows no licences' scenes.
    #[test]
    fn older_saves_do_not_know_the_licence_scenes() {
        let mut c = Career::new();
        c.scene_shown(GarageScene::FirstGarage);
        c.scene_shown(GarageScene::EuropePro);
        let text = write(&c).unwrap();
        assert!(text.contains("\npresented first_garage\nlicence_scenes europe_pro\n"), "{text}");
        assert_eq!(read(&text).unwrap(), c);
        let body = text[..text.rfind("checksum ").unwrap()].replace("licence_scenes europe_pro\n", "");
        let old = read(&format!("{body}checksum {:016x}\n", fnv1a(body.as_bytes()))).unwrap();
        assert!(!old.licence_scenes && old.scene_seen(GarageScene::FirstGarage) && !old.scene_seen(GarageScene::EuropePro));
    }

    /// A save written before the carry (row 144) ends its car line at the
    /// odometer: the car reads back clean.
    #[test]
    fn an_older_car_line_reads_with_no_carried_wear() {
        let mut c = Career::new();
        c.cars.push(OwnedCar {
            vehicle_id: 43,
            livery: 1,
            race_wins: 2,
            event_wins: 1,
            major_crashes: 0,
            odometer_m: 1500.0,
            paid: 0,
            carry: crate::career::carry::Carry { wash_m: 900.25, terminal_damage: 3, deformation: Some([0x88; grid_world::deformation_snapshot::BYTES]) },
        });
        let text = write(&c).unwrap();
        let body = &text[..text.rfind("checksum ").unwrap()];
        let hex = "88".repeat(grid_world::deformation_snapshot::BYTES);
        assert!(body.contains(&format!("car 43 1 2 1 0 1500.0 900.25 3 {hex}\n")), "{body}");
        assert_eq!(read(&text).unwrap(), c);
        // A save before the snapshot ends at the terminal-damage count.
        let no_snapshot = body.replace(&format!(" {hex}"), "");
        let no_snapshot = format!("{no_snapshot}checksum {:016x}\n", fnv1a(no_snapshot.as_bytes()));
        let back = read(&no_snapshot).unwrap();
        assert_eq!(back.cars[0].carry.deformation, None);
        assert_eq!(back.cars[0].carry.terminal_damage, 3);
        let bad = body.replace(&format!(" {hex}"), " 88");
        assert!(read(&format!("{bad}checksum {:016x}\n", fnv1a(bad.as_bytes()))).is_err());
        let old = body.replace(&format!(" 900.25 3 {hex}\n"), "\n");
        let old = format!("{old}checksum {:016x}\n", fnv1a(old.as_bytes()));
        let back = read(&old).unwrap();
        assert_eq!(back.cars[0].carry, Default::default());
        assert_eq!(back.cars[0].odometer_m, 1500.0);
    }
}
