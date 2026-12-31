//! Runs of the original's career, recorded in the night of 27 December 2026,
//! replayed through the port's rules: the same offers and events in the same
//! order must leave the same bank, reputation, offer slots, team mates and
//! rankings as the original's save (docs/CAREER_RESEARCH.md §16). The
//! rankings, 500 drivers and 250 teams, are compared by a digest of the
//! save's bytes.
use super::leaderboard::{Entry, PLAYER};
use super::rules::Flashbacks;
use super::*;
use Entrant::Player as P;

fn catalogue() -> Catalogue {
    let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"));
    Catalogue::load(&root).unwrap()
}

/// FNV-1a of a list as `REWARDS_SAVE` keeps it: id, value, place, change.
fn digest(list: &[Entry]) -> u64 {
    list.iter()
        .flat_map(|e| {
            let mut row = Vec::with_capacity(14);
            row.extend(e.id.to_le_bytes());
            row.extend(e.value.to_le_bytes());
            row.extend(e.rank.to_le_bytes());
            row.extend(e.change.to_le_bytes());
            row
        })
        .fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3))
}

#[track_caller]
fn rankings(c: &Career, drivers: u64, teams: u64) {
    let lb = &c.leaderboards;
    let found = (digest(&lb.drivers), digest(&lb.teams));
    assert!(found == (drivers, teams), "{found:016x?}, player {:?}, team {:?}", lb.player(), lb.player_team());
}

/// The two eBay pages of the recording: the seeds behind the shown history,
/// and the livery and ground of each picture.
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn ebay_offers_look_as_recorded() {
    let cat = catalogue();
    for (seed, vehicle, shown, liveries, behind) in [
        (13141, 3, [(67, 25058., 30, 4), (70, 18760., 8, 1), (71, 23217., 18, 3)], ["ply_00", "ply_01", "ply_00"], [2, 5, 7]),
        (61849, 43, [(61, 18056., 2, 0), (84, 30156., 20, 1), (80, 23520., 7, 2)], ["bos_02", "bos_00", "bos_03"], [4, 7, 3]),
    ] {
        let mut rng = crate::series::Mt::new(seed);
        let offers: Vec<_> = (0..3).map(|_| ebay::generate(&cat, &mut rng, vehicle, true, None, None)).collect();
        assert_eq!(offers.iter().map(|o| (o.events, o.miles, o.event_wins, o.major_crashes)).collect::<Vec<_>>(), shown);
        assert_eq!(offers.iter().map(|o| cat.sale_pictures.livery(o).unwrap()).collect::<Vec<_>>(), liveries);
        assert_eq!(ebay::grounds(&offers), behind);
    }
}

/// The recordings' settings: Normal, every aid on.
fn normal() -> RaceSettings {
    RaceSettings {
        star_level: 1,
        traction_control: true,
        steering_assist: true,
        braking_assist: true,
        ..RaceSettings::default()
    }
}

/// A race the player ends in the 0-based place `pos` of twelve with every
/// flashback left.
fn race(pos: usize, undamaged: bool) -> RaceResult {
    let mut race = state::result(&(1..12).map(|driver| Entrant::Ai { driver, team: driver }).collect::<Vec<_>>());
    race.order.insert(pos, Classified { entrant: P, finished: true, undamaged });
    race.flashbacks = Some(Flashbacks { used: 0, maximum: 4 });
    race
}

fn new_career(cat: &Catalogue) -> Career {
    let mut c = Career::new();
    c.ensure_leaderboards(cat);
    c
}

/// Run B: the team from 5,000,000, then Bilstein Festival Milano won.
fn first_event(cat: &Catalogue) -> Career {
    let mut c = new_career(cat);
    assert!(c.add_money(cat, 5_000_000));
    assert_eq!((c.money, c.team_mate_pool.len()), (4_960_000, 131));
    rankings(&c, 0xb4b60996433a66a4, 0xbc80a2adea957911);
    let p = apply_event(cat, &mut c, 27, &[race(0, true), race(0, true)], &normal()).unwrap();
    assert_eq!((p.prize, p.team_win_bonus, p.flashback_bonus, p.reputation()), (20_000, 20_000, 6_000, 18_000));
    assert_eq!((c.money, &c.sponsor_offers[..]), (5_006_000, &[97, 96, 23][..]));
    assert_eq!(c.major_sponsor, Some(23));
    rankings(&c, 0x88edc989d1ae7223, 0xf8eae0d672c329fa);
    c
}

/// Runs A and F: three offers of the US slot, the second one retired from,
/// with money added in between; and the first one founding the team itself.
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn driver_offers_pay_and_move_on_as_recorded() {
    let cat = catalogue();
    let mut c = new_career(&cat);
    rankings(&c, 0xb4b60996433a66a4, 0x2d2cbb9e5043a0dc);
    assert_eq!(c.driver_offers_shown(&cat), [2, 15, 25]);
    let mut founded_by_pay = c.clone();

    let p = apply_driver_offer(&cat, &mut c, 2, true, &[race(2, true)], &normal()).unwrap();
    assert_eq!((p.driver_offer_wages, p.driver_offer_bonus, p.flashback_bonus), (4_000, 1_000, 3_000));
    assert_eq!((p.reputation(), c.money, c.season_earnings), (203, 8_000, 0));
    assert_eq!(c.driver_offers_shown(&cat), [12, 15, 25]);
    rankings(&c, 0xde914e8194c69c84, 0x2d2cbb9e5043a0dc);

    c.money = 39_500;
    let mut retired = race(11, true);
    retired.order[11].finished = false;
    let p = apply_driver_offer(&cat, &mut c, 12, false, &[retired], &normal()).unwrap();
    assert_eq!((p.money(), p.reputation(), c.money), (0, 0, 39_500));
    assert_eq!(c.driver_offers_shown(&cat), [5, 15, 25]);
    rankings(&c, 0x0b0ee856b76f318c, 0x2d2cbb9e5043a0dc);

    assert!(c.add_money(&cat, 40_000));
    let p = apply_driver_offer(&cat, &mut c, 5, true, &[race(2, true)], &normal()).unwrap();
    assert_eq!((p.money(), p.reputation(), c.money, c.season_earnings), (7_500, 135, 47_000, 7_500));
    assert_eq!((c.offer_slots, &c.season[..]), (Some([3, 0, 0]), &[SeasonEntry::DriverOffer(5)][..]));
    rankings(&c, 0xc8ce2da894d7685d, 0x57c17e2845974ffd);

    let c = &mut founded_by_pay;
    c.money = 39_500;
    let p = apply_driver_offer(&cat, c, 2, true, &[race(2, true)], &normal()).unwrap();
    assert!(p.team_founded && c.season.is_empty());
    assert_eq!((c.money, c.season_earnings, c.team_mate_pool.len()), (7_500, 0, 131));
    rankings(c, 0xde914e8194c69c84, 0xbc80a2adea957911);
}

/// Runs B and L: two events won, the Pro licence of Europe, a team mate and
/// the end of the season.
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn events_a_licence_and_a_season_end_go_as_recorded() {
    let cat = catalogue();
    let mut c = first_event(&cat);
    // The recorder's own changes to the original's save.
    c.reputation[Region::Europe as usize] = 79_500;
    c.season = vec![SeasonEntry::Event(27); 3];
    c.lemans_refused = true;
    let p = apply_event(&cat, &mut c, 7, &[race(0, true), race(1, false)], &normal()).unwrap();
    assert_eq!((p.prize, p.sponsor_money, p.team_win_bonus, p.flashback_bonus), (30_000, 5_000, 20_000, 6_000));
    assert_eq!((c.reputation[0], c.season_earnings), (97_500, 107_000));
    assert_eq!(c.sponsor_offers, [97, 96, 23, 65, 64, 5]);
    assert_eq!((c.licences(&cat), c.team_mate_pool.len()), (1, 175));
    rankings(&c, 0xbc9b9de8b00e3b7a, 0xd7972b1bd0fe1b00);

    c.hire_driver(&cat, 234).unwrap();
    assert_eq!((c.money, c.team_mate_pool.len()), (5_006_000 + 61_000, 174));
    assert!(c.end_season(&cat));
    assert_eq!((c.season_number, c.offer_slots, c.season_earnings), (2, Some([1; 3]), 0));
    rankings(&c, 0xbc9b9de8b00e3b7a, 0x223991e6868aa2e4);

    // A replaced team mate can be hired again, last in the list.
    let next = c.team_mate_pool[0];
    c.hire(next, 0, 0).unwrap();
    assert_eq!((c.team_mate_pool.len(), c.team_mate_pool.last()), (174, Some(&234)));
}

/// Run S: a second place with one of two sponsors content.
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn a_second_place_goes_as_recorded() {
    let cat = catalogue();
    let mut c = first_event(&cat);
    c.place_sponsor(96, Some(0)).unwrap();
    let mut races = [race(1, false), race(1, false)];
    // The winner's team stays ahead of the player's.
    for r in &mut races {
        r.order.truncate(3);
    }
    let p = apply_event(&cat, &mut c, 7, &races, &normal()).unwrap();
    assert_eq!((p.prize, p.sponsor_money, p.team_win_bonus, p.money()), (25_500, 4_000, 0, 35_500));
    assert_eq!((p.reputation(), &p.new_sponsor_offers[..]), (14_400, &[65, 64][..]));
    rankings(&c, 0x7e40e4ffdd702ddc, 0xf5e3de411ecdc047);
}

/// Run J: a head-to-head won.
#[test]
#[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
fn a_head_to_head_goes_as_recorded() {
    let cat = catalogue();
    let mut c = first_event(&cat);
    let lost = apply_event(&cat, &mut c.clone(), 69, &[race(1, true)], &normal()).unwrap();
    assert_eq!((lost.money(), lost.reputation()), (0, 0));
    // The major sponsor's goal is met, but he does not pay.
    let p = apply_event(&cat, &mut c, 69, &[race(0, true)], &normal()).unwrap();
    assert_eq!((p.prize, p.flashback_bonus, p.reputation()), (500_000, 3_000, 0));
    assert_eq!((c.season_earnings, c.season.len()), (549_000, 2));
    assert_eq!(c.leaderboards.teams[78].id, PLAYER);
    rankings(&c, 0xba5403199ccdf9fa, 0x62eef751c711a345);
}
