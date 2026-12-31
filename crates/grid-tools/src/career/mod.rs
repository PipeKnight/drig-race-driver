//! The original's career ("GRID World"): catalogue, state, results and
//! saves (docs/CAREER_RESEARCH.md).
pub mod carry;
pub mod currency;
pub mod data;
pub mod ebay;
pub mod field;
pub mod guide;
pub mod intro;
pub mod knockout;
pub mod leaderboard;
pub mod music;
pub mod podium;
pub mod reputation;
pub mod rules;
pub mod save;
pub mod state;
pub mod team_mates;

pub use data::{Catalogue, Event, LiveryChoices, Region};
pub use rules::{Classified, Entrant, Flashbacks, RaceResult, RaceSettings};
pub use state::{
    OffRoad, RaceOptions,
    Career, GarageScene, LeaderboardHire, Payout, Prize, SeasonEntry, SeasonState, SeasonTotals, SponsorPay, TeamLivery, apply_driver_offer,
    apply_event, apply_event_in_classes, apply_knockout, apply_retired_event,
};

#[cfg(test)]
mod recorded;

#[cfg(test)]
mod tests {
    use super::data::*;
    use super::*;
    use std::collections::BTreeMap;

    const P: Entrant = Entrant::Player;
    const T: Entrant = Entrant::TeamMate;
    fn ai(n: i32) -> Entrant {
        Entrant::Ai {
            driver: n,
            team: 100 + n,
        }
    }

    /// The last four of 16 have no points: they share a place, the player
    /// first [V: event 46, 31 December 2026].
    #[test]
    fn places_without_points_are_one_place() {
        let mut order: Vec<_> = (1..16).map(|d| Entrant::Ai { driver: d, team: d }).collect();
        order.push(Entrant::Player);
        let table = rules::placed(&[20, 18, 16, 14, 12, 10, 8, 6, 5, 4, 3, 2], &order);
        assert_eq!((table[12].entrant, table[12].points), (Entrant::Player, 0));
        assert_eq!(table.iter().map(|s| s.rank).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 12, 12, 12]);
    }

    /// A knockout pays the place in the tree, whatever its races say.
    #[test]
    fn a_knockout_pays_the_place_in_its_tree() {
        let cat = tiny();
        let ai = |d: i32| Entrant::Ai { driver: d, team: d };
        let race = RaceResult {
            order: [Entrant::Player, ai(1)].map(|entrant| Classified { entrant, finished: true, undamaged: true }).to_vec(),
            flashbacks: None,
        };
        let pay = |place: usize| {
            let mut order: Vec<_> = (1..8).map(ai).collect();
            order.insert(place, Entrant::Player);
            let mut career = Career::new();
            let payout = apply_knockout(&cat, &mut career, 7, std::slice::from_ref(&race), &plain(), &order).unwrap();
            assert_eq!(career.event_results.get(&7), Some(&place));
            (payout.position, payout.prize)
        };
        assert_eq!([0, 1, 3, 7].map(pay), [(Some(0), 30_000), (Some(1), 25_500), (Some(3), 19_500), (Some(7), 12_000)]);
    }

    fn race(id: i32) -> EventRace {
        EventRace {
            id,
            track_model_id: 1,
            laps: 3,
            time_limit_seconds: 0,
            order_index: 0,
            player_grid_position_base: 1,
            player_grid_position_range: 0,
            base_results: Vec::new(),
        }
    }

    fn event(id: i32, tier_id: i32, head_to_head: bool) -> Event {
        Event {
            id,
            name: format!("e{id}"),
            tier_id,
            discipline_id: 24,
            discipline: "Touring_Car".into(),
            podium_picture: String::new(),
            competition_format_id: 1,
            head_to_head,
            use_lemans_selection: false,
            order_index: id,
            num_competitions: 2,
            percentage_towards_completion: 2,
            // Event 7 bmw_si_tour [D].
            prize_money_for_first: if head_to_head { 500000 } else { 30000 },
            money_fractions: vec![
                1.0, 0.85, 0.75, 0.65, 0.6, 0.5, 0.45, 0.4, 0.35, 0.3, 0.25, 0.2, 0.15, 0.1, 0.075,
                0.05, 0.025, 0.01,
            ],
            money_string_id: 5,
            reputation_pot: if head_to_head { 0 } else { 40000 },
            reputation_pot_min: 100,
            points_id: 6,
            sponsor_id: 0,
            minor_sponsor_id: 0,
            player_livery_number: None,
            teammate_livery_number: None,
            races: vec![race(1), race(2)],
            vehicles: vec![9],
            sponsor_offers: (1..=3)
                .map(|p| SponsorOffer {
                    id: id * 10 + p,
                    event_id: id,
                    sponsor_id: p,
                    objective: if p == 1 {
                        SponsorObjective::FinishNoDamage
                    } else {
                        SponsorObjective::FinishingPlace
                    },
                    objective_details: 3,
                    position_to_unlock: p,
                    money_reward: [3000, 2150, 1350][p as usize - 1],
                })
                .collect(),
            drivers: (1..=12).map(|d| EventDriver { driver_id: d, livery_id: 100 + d }).collect(),
        }
    }

    /// A small catalogue with the shipped values of the tables used.
    fn tiny() -> Catalogue {
        let ranks = [("rookie", 0), ("pro", 80000), ("expert", 250000), ("international", 1000000)]
            .iter()
            .enumerate()
            .map(|(i, (n, r))| Rank {
                id: i as i32 + 1,
                name: (*n).into(),
                reputation_to_unlock: *r,
            })
            .collect();
        let tier = |id, rank_id, region, offers| Tier {
            id,
            name: format!("t{id}"),
            rank_id,
            region,
            driver_offers: offers,
            order_index: 0,
        };
        let mut events = BTreeMap::new();
        for e in [event(7, 1, false), event(34, 1, false), event(69, 1, true), event(78, 14, true)] {
            events.insert(e.id, e);
        }
        let mut difficulties = Vec::new();
        for rank_id in 1..=4 {
            for star in 0..6 {
                difficulties.push(Difficulty {
                    id: (rank_id - 1) * 6 + star + 1,
                    rank_id,
                    star_level: star,
                    ai_ratio: 1.0,
                    available_flashbacks: 5 - star,
                    flashback_bonus: 3000,
                    rep_bonus_factor: [-0.2, -0.1, 0.0, 0.1, 0.2, 0.3][star as usize],
                });
            }
        }
        let offer = DriverOffer {
            id: 12,
            tier_id: 21,
            event_id: 22,
            team_id: 91,
            vehicle_livery_id: 201,
            vehicle_id: Some(10),
            livery: "lac_02".into(),
            order_index: 1,
            per_race_wage: 4500,
            objective: OfferObjective::FinishingPlace,
            objective_finishing_place: 3,
            objective_team_id: 0,
            objective_money_bonus: 1500,
            objective_reputation_bonus: 150,
            intro_speech: "driverofferintro_11".into(),
            target_times: Vec::new(),
            target_speeds_mph: Vec::new(),
            races: vec![race(1), race(2), race(3)],
        };
        Catalogue {
            ranks,
            tiers: vec![
                tier(1, 1, Region::Europe, false),
                tier(2, 2, Region::Europe, false),
                tier(14, 4, Region::International, false),
                tier(21, 1, Region::UnitedStates, true),
            ],
            events,
            vehicles: BTreeMap::from([(
                43,
                Vehicle {
                    id: 43,
                    stem: "bos".into(),
                    region: Some(Region::UnitedStates),
                    class_id: 1,
                    purchasable: true,
                    purchase_price: 55000,
                    sale_price: 30000,
                    can_enter_le_mans: false,
                    max_maintained_dirt: 0.,
                    max_maintained_scratches: 0.,
                    max_maintained_dents: 0.,
                },
            )]),
            sponsors: BTreeMap::new(),
            off_road_offer: None,
            driver_offers: BTreeMap::from([(12, offer)]),
            teams: BTreeMap::new(),
            team_types: BTreeMap::from([(5, 2)]),
            drivers: (1..=12)
                .map(|i| {
                    (
                        i,
                        Driver {
                            id: i,
                            first_name: format!("D{i}"),
                            surname: String::new(),
                            team_id: if i <= 2 { 5 } else { 100 + (i + 1) / 2 },
                            skill: i as f32 / 12.0,
                            virtual_performance: 0.5,
                        },
                    )
                })
                .collect(),
            liveries: BTreeMap::new(),
            venues: BTreeMap::from([(1, 6), (2, 6), (3, 7)]),
            named_slots: Vec::new(),
            legends: BTreeMap::from([(7, vec![data::EventLegend { driver_id: 50, wins: 2 }])]),
            team_mates: Vec::new(),
            hireable: vec![Hireable {
                driver_id: 8,
                first_name: "Ann".into(),
                surname: "Example".into(),
                rank_id: 1,
                region_id: 1,
                signing_fee: 10000,
                winnings_percentage: 20,
                skill: 0.6,
                team_id: 0,
            }],
            fee_ranges: vec![(0, 10000), (10000, 50000)],
            difficulties,
            reputation_fractions: vec![
                0.5, 0.4, 0.3, 0.2, 0.17, 0.14, 0.12, 0.1, 0.08, 0.06, 0.05, 0.04, 0.03, 0.02, 0.01,
            ],
            points: BTreeMap::from([(6, vec![20, 18, 16, 14, 12, 10, 8, 6, 5, 4, 3, 2])]),
            team_win_rewards: BTreeMap::from([(1, 20000), (2, 150000), (3, 1000000), (4, 3000000)]),
            head_to_head_rewards: BTreeMap::new(),
            initial_vehicle_id: 43,
            start_money: 40000,
            assist_rewards: AssistRewards::default(),
            currency_rates: vec![1.0, 2.0, 1.5, 230.0],
            ebay: super::ebay::Settings::default(),
            ..Catalogue::default()
        }
    }

    /// Star level 2 (factor 0) with every aid on: no reputation bonus.
    fn plain() -> RaceSettings {
        RaceSettings {
            star_level: 2,
            traction_control: true,
            steering_assist: true,
            braking_assist: true,
            ..RaceSettings::default()
        }
    }

    fn founded() -> Career {
        let mut c = Career::new();
        c.team_founded = true;
        c
    }

    fn result(order: &[Entrant]) -> RaceResult {
        state::result(order)
    }

    #[test]
    fn prize_and_reputation_follow_the_worked_examples() {
        let c = tiny();
        let e = c.event(7).unwrap();
        let money: Vec<i64> = [0, 1, 4, 14, 15, 17, 18].map(|p| rules::prize(e, p)).to_vec();
        assert_eq!(money, [30000, 25500, 18000, 2250, 1500, 300, 0]);
        let rep: Vec<i64> = [0, 1, 4, 14, 15]
            .map(|p| rules::reputation_base(&c.reputation_fractions, 40000, p))
            .to_vec();
        assert_eq!(rep, [20000, 16000, 6800, 400, 0]);
        assert_eq!(rules::teammate_share(25500, 20), 20400);
    }

    #[test]
    fn bonus_factor_counts_assists_and_difficulty() {
        let c = tiny();
        // Star 2, TC/steering/braking aids off, manual gears: 5+5+5+5 = 20.
        let s = RaceSettings {
            star_level: 2,
            manual_gears: true,
            ..RaceSettings::default()
        };
        let f = rules::bonus_factor(&c, 1, &s);
        assert!((f - 0.2).abs() < 1e-6, "{f}");
        assert_eq!(rules::reputation_bonus(20000, f), 4000);
        // Star 5, pro mode, head camera, all aids off, manual: 80 points;
        // realistic damage adds nothing.
        let hard = RaceSettings {
            star_level: 5,
            head_camera_only: true,
            pro_mode: true,
            manual_gears: true,
            realistic_damage: true,
            ..RaceSettings::default()
        };
        let f = rules::bonus_factor(&c, 2, &hard);
        assert_eq!(rules::reputation_bonus(40000, f), 32000);
        // It adds its 5 points with extra content.
        let extras = Catalogue { extras: true, ..c.clone() };
        assert_eq!(rules::reputation_bonus(40000, rules::bonus_factor(&extras, 2, &hard)), 34000);
        let normal = RaceSettings { realistic_damage: false, ..hard };
        assert_eq!(rules::bonus_factor(&extras, 2, &normal), f);
        // Star 0 with every aid on: -20 points.
        let easy = RaceSettings {
            star_level: 0,
            ..plain()
        };
        assert!((rules::bonus_factor(&c, 1, &easy) + 0.2).abs() < 1e-6);
        assert_eq!(rules::bonus_factor(&c, 1, &plain()), 0.0);
    }

    #[test]
    fn standings_share_ranks_on_equal_points() {
        let races = [result(&[P, ai(1), ai(2)]), result(&[ai(1), P, ai(2)])];
        let table = rules::standings(&[20, 18, 16], &races);
        assert_eq!(table[0].points, 38);
        assert_eq!(table[0].rank, 0);
        assert_eq!(table[1].points, 38);
        assert_eq!(table[1].rank, 0);
        assert_eq!(table[2].rank, 1);
        assert_eq!(table[2].races, 2);
        // The player stands first on equal points, whoever won first; the
        // others stand as they first came in.
        let races = [result(&[ai(2), ai(1), P, ai(3)]), result(&[ai(1), ai(2), ai(3), P])];
        let order: Vec<_> = rules::standings(&[20, 18, 16, 16], &races).iter().map(|s| s.entrant).collect();
        assert_eq!(order, [ai(2), ai(1), P, ai(3)]);
        let races = [result(&[ai(1), P]), result(&[P, ai(1)])];
        assert_eq!(rules::standings(&[20, 18], &races)[0].entrant, P);
    }

    #[test]
    fn class_position_counts_the_players_class_and_wins_its_ties() {
        // Two races: P and ai(2) tie on 38 points, ai(1) of another class
        // scores more.
        let table = rules::standings(
            &[20, 18, 16],
            &[result(&[ai(1), P, ai(2)]), result(&[ai(1), ai(2), P])],
        );
        let class_of = |e: Entrant| Some(if e == ai(1) { 2 } else { 1 });
        assert_eq!(rules::class_position(&table, P, &class_of), Some(0));
        assert_eq!(rules::class_position(&table, ai(2), &class_of), Some(1));
        assert_eq!(rules::class_position(&table, ai(1), &class_of), Some(0));
        let one_class = |_| None;
        assert_eq!(rules::class_position(&table, P, &one_class), Some(1));
        assert_eq!(rules::class_position(&table, T, &class_of), None);
    }

    #[test]
    fn each_finished_race_pays_the_flashback_bonus_for_unused_flashbacks() {
        let cat = tiny();
        let fb = |used| Some(Flashbacks { used, maximum: 3 });
        let mut first = result(&[P, ai(1)]);
        first.flashbacks = fb(1);
        let mut second = result(&[ai(1), P]);
        second.flashbacks = fb(0);
        second.order[1].finished = false;
        let mut plain_races = [first.clone(), second.clone()];
        for r in &mut plain_races {
            r.flashbacks = None;
        }
        let mut without = founded();
        let base = apply_event(&cat, &mut without, 7, &plain_races, &plain()).unwrap();
        let mut c = founded();
        let p = apply_event(&cat, &mut c, 7, &[first.clone(), second], &plain()).unwrap();
        // Star 2: 3 flashbacks, award 3000; 1 used -> 2 * 3000 / 3; the
        // unfinished race pays none.
        assert_eq!(p.flashback_bonus, 2000);
        assert_eq!(p.money(), base.money() + 2000);
        assert_eq!(c.money, without.money + 2000);
        assert_eq!(c.season_earnings, without.season_earnings + 2000);
        // A driver offer pays it too (0x678BD0 / 0x678EE0 call 0x652200).
        let mut c = founded();
        first.flashbacks = fb(0);
        let p = apply_driver_offer(&cat, &mut c, 12, false, &[first], &plain()).unwrap();
        assert_eq!(p.flashback_bonus, 3000);
    }

    #[test]
    fn circuit_dnf_keeps_the_row_but_does_not_count_towards_payout() {
        let cat = tiny();
        let rival = ai(1);
        let mut dnf = result(&[rival, P]);
        dnf.order[1].finished = false;
        let finish = result(&[P, rival]);
        let event = cat.event(7).unwrap();
        let points = &cat.points[&event.points_id];
        for (races, expected_points, counted, expected_position) in [
            ([dnf.clone(), dnf.clone()], 0, 0, None),
            ([finish, dnf], 20, 1, Some(1)),
        ] {
            let rows = rules::event_standings(&cat, event.id, points, &races);
            let player = rows.iter().find(|row| row.entrant == P).unwrap();
            assert_eq!((player.points, player.races, player.wins), (expected_points, counted, counted));
            let mut career = founded();
            let payout = apply_event(&cat, &mut career, event.id, &races, &plain()).unwrap();
            assert_eq!(payout.position, expected_position);
            assert_eq!(career.event_results.get(&event.id).copied(), expected_position);
            assert_eq!(payout.prize, expected_position.map_or(0, |pos| rules::prize(event, pos)));
            if expected_position.is_none() {
                assert_eq!((payout.money(), payout.reputation()), (0, 0));
            }
        }
    }

    /// Recorded: a drift battle gives a retired driver no points, a derby
    /// gives every wreck those of its place, and a Drift GP pays the player
    /// who is out.
    #[test]
    fn only_a_derby_and_a_knockout_count_a_car_that_is_out() {
        let mut cat = tiny();
        let mut race = result(&[ai(1), P]);
        race.order[1].finished = false;
        let id = cat.event(7).unwrap().id;
        let points = cat.points[&cat.event(id).unwrap().points_id].clone();
        for format in 1..=8 {
            cat.events.get_mut(&id).unwrap().competition_format_id = format;
            let rows = rules::event_standings(&cat, id, &points, std::slice::from_ref(&race));
            let player = rows.iter().find(|row| row.entrant == P).unwrap();
            let counted = matches!(format, 2 | 4 | 6 | 7);
            assert_eq!((player.points, player.races), if counted { (points[1], 1) } else { (0, 0) }, "{format}");
        }
    }

    #[test]
    fn event_wins_climb_the_hall_of_fame() {
        let cat = tiny();
        let mut career = founded();
        let win = [result(&[P, ai(1)]), result(&[P, ai(1)])];
        let line = |driver_id, wins| state::FameLine { driver_id, wins };
        let table = |c: &Career| state::hall_of_fame(&cat, 7, c.event_wins.get(&7).copied().unwrap_or(0));
        assert_eq!(table(&career), [line(Some(50), 2)]);
        // A lost event does not count.
        apply_event(&cat, &mut career, 7, &[result(&[ai(1), P]), result(&[ai(1), P])], &plain()).unwrap();
        assert!(career.event_wins.is_empty());
        // The first win adds the player, the second overtakes on equal wins,
        // the third keeps the place.
        for (wins, moved, first) in [(1, true, Some(50)), (2, true, None), (3, false, None)] {
            apply_event(&cat, &mut career, 7, &win, &plain()).unwrap();
            assert_eq!(career.event_wins[&7], wins);
            assert_eq!(state::hall_of_fame_moved(&cat, 7, wins), moved, "win {wins}");
            assert_eq!(table(&career)[0].driver_id, first, "win {wins}");
        }
        // An event without legends has no table.
        assert!(state::hall_of_fame(&cat, 99, 5).is_empty());
        assert!(!state::hall_of_fame_moved(&cat, 99, 1));
    }

    #[test]
    fn retiring_the_event_keeps_earned_race_bonuses_without_a_placement() {
        let cat = tiny();
        let mut career = founded();
        let mut race = result(&[P, ai(1)]);
        race.flashbacks = Some(Flashbacks { used: 1, maximum: 3 });
        let payout = apply_retired_event(&cat, &mut career, 7, &[race], &plain()).unwrap();

        assert_eq!(payout.position, None);
        assert_eq!(payout.prize, 0);
        assert_eq!(payout.reputation(), 0);
        assert_eq!(payout.team_win_bonus, 0);
        assert_eq!(payout.flashback_bonus, 2000);
        assert!(!career.event_results.contains_key(&7));
    }

    #[test]
    fn an_event_pays_prize_reputation_sponsors_and_drains_the_pot() {
        let cat = tiny();
        let mut c = founded();
        let races = [result(&[P, ai(1)]), result(&[P, ai(1)])];
        let p = apply_event(&cat, &mut c, 7, &races, &plain()).unwrap();
        assert_eq!(p.position, Some(0));
        assert_eq!(p.prize, 30000);
        assert_eq!(p.reputation(), 20000);
        assert_eq!(p.team_win_bonus, 20000);
        // Third place's offer first, as recorded.
        assert_eq!(p.new_sponsor_offers, [73, 72, 71]);
        assert_eq!(c.money, 50000);
        assert_eq!(c.reputation[Region::Europe as usize], 20000);
        assert_eq!(c.reputation_pots[&7], 20000);
        // The first offers put the best one (most money) in Major.
        assert_eq!(c.major_sponsor, Some(71));
        assert_eq!(c.minor_sponsors, [None; state::MINOR_SLOTS]);

        // Sponsors: 71 in the major slot (pays double), 72 minor.
        c.place_sponsor(71, None).unwrap();
        c.place_sponsor(72, Some(0)).unwrap();
        let p = apply_event(&cat, &mut c, 7, &races, &plain()).unwrap();
        assert_eq!(p.sponsor_money, 2 * (3000 * 2 + 2150));
        assert_eq!(p.reputation_base, 10000);
        assert_eq!(c.reputation_pots[&7], 10000);
        assert!(p.new_sponsor_offers.is_empty());

        // The pot never falls below reputation_pot_min.
        for _ in 0..12 {
            apply_event(&cat, &mut c, 7, &races, &plain()).unwrap();
        }
        assert_eq!(c.reputation_pots[&7], 100);
    }

    /// The extra sponsor of an off-road past comes with the first others, once.
    #[test]
    fn an_off_road_past_brings_one_sponsor_more() {
        let mut cat = tiny();
        let own = SponsorOffer { id: OFF_ROAD_OFFER, money_reward: 9000, ..cat.sponsor_offer(73).unwrap().clone() };
        cat.off_road_offer = Some(own);
        let win = [result(&[P, ai(1)]), result(&[P, ai(1)])];
        let lost = [result(&[ai(1), ai(2), ai(3), ai(4), P]), result(&[ai(1), ai(2), ai(3), ai(4), P])];
        for (extras, past) in [(true, OffRoad::Unasked), (true, OffRoad::No), (false, OffRoad::Yes)] {
            cat.extras = extras;
            let mut c = Career { off_road: past, ..founded() };
            assert_eq!(apply_event(&cat, &mut c, 7, &win, &plain()).unwrap().new_sponsor_offers, [73, 72, 71]);
            assert_eq!(c.off_road, past);
        }
        for past in [OffRoad::Yes, OffRoad::Noted] {
            cat.extras = true;
            let mut c = Career { off_road: past, ..founded() };
            assert!(apply_event(&cat, &mut c, 7, &lost, &plain()).unwrap().new_sponsor_offers.is_empty());
            assert_eq!(c.off_road, past, "no sponsor yet, so none more");
            let p = apply_event(&cat, &mut c, 7, &win, &plain()).unwrap();
            assert_eq!(p.new_sponsor_offers, [73, 72, 71, OFF_ROAD_OFFER]);
            // The original's rule still puts the best of the event's own on the car.
            assert_eq!((c.major_sponsor, c.off_road), (Some(71), OffRoad::Sponsor));
            c.place_sponsor(OFF_ROAD_OFFER, Some(0)).unwrap();
            assert_eq!(save::read(&save::write(&c).unwrap()).unwrap(), c);
            assert!(apply_event(&cat, &mut c, 7, &win, &plain()).unwrap().new_sponsor_offers.is_empty());
            // Without extra content the car keeps it.
            cat.extras = false;
            assert_eq!(cat.sponsor_offer(OFF_ROAD_OFFER).unwrap().money_reward, 9000);
        }
        // Each step has its number in the save, and each line leads on.
        for (step, past) in OffRoad::ALL.into_iter().enumerate() {
            assert_eq!(past as usize, step);
            assert!(past.line().is_none_or(|(_, next)| next as usize == step + 1));
        }
        assert!(!save::write(&founded()).unwrap().contains("off_road"));
    }

    /// The sponsor designer (F808): the available list best first, place,
    /// swap, clear, and the best-sponsor fill only with nothing placed.
    #[test]
    fn sponsor_designer_slots_place_swap_and_clear() {
        let cat = tiny();
        let mut c = founded();
        c.sponsor_offers.extend([72, 73, 71]);
        let money = |o: i32| cat.sponsor_offer(o).unwrap().money_reward;
        let avail = c.available_sponsors(&cat);
        assert_eq!(avail.len(), 3);
        assert!(avail.windows(2).all(|w| money(w[0]) >= money(w[1])), "best first");
        assert_eq!(c.apply_best_sponsor(&cat), Some(avail[0]));
        assert_eq!(c.slot_sponsor(0), Some(avail[0]));
        assert_eq!(c.apply_best_sponsor(&cat), None, "only with nothing placed");
        assert!(!c.available_sponsors(&cat).contains(&avail[0]));

        // Replace: the slot's old offer becomes available again.
        c.place_in_slot(avail[1], 0).unwrap();
        assert_eq!(c.slot_sponsor(0), Some(avail[1]));
        assert!(c.available_sponsors(&cat).contains(&avail[0]));
        // Swap with an empty slot moves it; with a filled one exchanges.
        c.swap_sponsor_slots(0, 3);
        assert_eq!((c.slot_sponsor(0), c.slot_sponsor(3)), (None, Some(avail[1])));
        c.place_in_slot(avail[2], 0).unwrap();
        c.swap_sponsor_slots(3, 0);
        assert_eq!((c.slot_sponsor(0), c.slot_sponsor(3)), (Some(avail[1]), Some(avail[2])));
        assert_eq!(c.minor_sponsors[2], Some(avail[2]));
        c.clear_sponsor_slot(3);
        assert_eq!(c.slot_sponsor(3), None);
        assert!(c.place_in_slot(avail[0], state::SPONSOR_SLOTS).is_err());
    }

    #[test]
    fn the_teammate_shares_prize_and_sponsor_money() {
        let cat = tiny();
        let mut c = founded();
        c.money = 100000;
        c.hire(8, 10000, 20).unwrap();
        assert_eq!(c.money, 90000);
        c.sponsor_offers.push(72);
        c.place_sponsor(72, Some(3)).unwrap();
        // Player 4th, teammate 2nd: only the teammate meets "top 3".
        let races = [result(&[ai(1), T, ai(2), P])];
        let p = apply_event(&cat, &mut c, 7, &races, &plain()).unwrap();
        assert_eq!(p.position, Some(3));
        assert_eq!(p.team_mate_prize, 20400);
        assert_eq!(p.sponsor_money, 2150);
        assert_eq!(p.team_win_bonus, 20000, "18 + 14 points beat 20");
        assert!(p.new_sponsor_offers.is_empty());
    }

    #[test]
    fn driver_offer_money_founds_the_team() {
        let cat = tiny();
        let mut c = Career::new();
        let three = vec![result(&[P, ai(1)]); 3];
        let p = apply_driver_offer(&cat, &mut c, 12, true, &three, &plain()).unwrap();
        assert_eq!(p.driver_offer_wages, 13500);
        assert_eq!(p.driver_offer_bonus, 1500);
        assert_eq!(c.reputation[Region::UnitedStates as usize], 150);
        assert!(!c.team_founded);
        assert!(c.season.is_empty(), "seasons start with the team");
        apply_driver_offer(&cat, &mut c, 12, true, &three, &plain()).unwrap();
        let p = apply_driver_offer(&cat, &mut c, 12, false, &three, &plain()).unwrap();
        assert!(p.team_founded);
        assert!(c.team_founded);
        // 15000 + 15000 + 13500 - 40000.
        assert_eq!(c.money, 3500);
        assert_eq!(c.cars[0].vehicle_id, 43);
        // The offer whose money founds the team is not counted, neither as
        // a race of the season nor in its earnings [V recorded].
        assert!(c.season.is_empty());
        assert_eq!(c.season_earnings, 0);
        apply_driver_offer(&cat, &mut c, 12, false, &[], &Default::default()).unwrap();
        assert_eq!(c.season, [SeasonEntry::DriverOffer(12)]);
    }

    #[test]
    fn sponsors_pay_per_race_for_player_and_teammate() {
        let cat = tiny();
        let mut c = founded();
        c.sponsor_offers = vec![71, 72];
        c.place_sponsor(71, None).unwrap();
        c.place_sponsor(72, Some(2)).unwrap();
        // 71 finish undamaged (major, 3000 x2), 72 top 3 (2150).
        c.team_mate = Some(state::HiredTeamMate {
            driver_id: 8,
            winnings_percentage: 20,
        });
        let pay = c.sponsor_pay(&cat, &result(&[ai(1), ai(2), P, ai(3), T]));
        assert_eq!(pay.len(), 2);
        assert_eq!((pay[0].offer_id, pay[0].major, pay[0].money), (71, true, 12000));
        assert!(pay[0].player_met && pay[0].teammate_met);
        assert_eq!((pay[1].offer_id, pay[1].player_met, pay[1].teammate_met), (72, true, false));
        assert_eq!(pay[1].money, 2150);
    }

    #[test]
    fn hiring_waits_for_the_first_licence() {
        let cat = tiny();
        let mut c = founded();
        c.money = 50000;
        assert!(!c.can_hire(&cat));
        assert!(c.hire_driver(&cat, 8).is_err());
        c.reputation[Region::Europe as usize] = 80000;
        assert!(c.can_hire(&cat));
        let any = team_mates::Search::default();
        assert!(c.team_mate_search(&cat, &any).is_empty(), "no licence, no drivers");
        c.ensure_leaderboards(&cat);
        assert_eq!(c.team_mate_search(&cat, &any).len(), 1);
        c.hire_driver(&cat, 8).unwrap();
        assert_eq!(c.money, 40000);
        assert_eq!(c.team_mate.as_ref().unwrap().winnings_percentage, 20);
        assert!(c.team_mate_search(&cat, &any).is_empty(), "the current one is left out");
    }

    #[test]
    fn the_leaderboard_hire_button_follows_licence_rank_and_money() {
        let cat = tiny();
        let mut c = founded();
        c.money = 5000;
        // No team mate slot yet: greyed for everybody.
        assert_eq!(c.leaderboard_hire(&cat, 8), LeaderboardHire::Unavailable);
        c.reputation[Region::Europe as usize] = 80000;
        assert_eq!(c.leaderboard_hire(&cat, leaderboard::PLAYER), LeaderboardHire::Unavailable);
        // Not in the hireable pool.
        assert_eq!(c.leaderboard_hire(&cat, 64), LeaderboardHire::Rejected);
        assert_eq!(c.leaderboard_hire(&cat, 8), LeaderboardHire::InsufficientFunds);
        c.money = 10000;
        assert_eq!(c.leaderboard_hire(&cat, 8), LeaderboardHire::Hire);
        // A driver above the player's rank in his region turns it down.
        let mut pro = cat.clone();
        pro.hireable[0].rank_id = 3;
        assert_eq!(c.leaderboard_hire(&pro, 8), LeaderboardHire::Rejected);
        c.reputation[Region::Europe as usize] = 250000;
        assert_eq!(c.leaderboard_hire(&pro, 8), LeaderboardHire::Hire);
        let mut lost = cat.clone();
        lost.hireable[0].region_id = 9;
        assert_eq!(c.leaderboard_hire(&lost, 8), LeaderboardHire::Rejected);
        c.ensure_leaderboards(&cat);
        c.hire_driver(&cat, 8).unwrap();
        assert_eq!(c.leaderboard_hire(&cat, 8), LeaderboardHire::Unavailable, "already the team mate");
        // The popup line: drawn 1..3 until every licence is held, then 1.
        assert_eq!(c.rejection_line(&cat, |_, hi| hi - 1), 3);
        c.reputation[Region::UnitedStates as usize] = 1000000;
        assert_eq!(c.licence_countdown(&cat), 0);
        assert_eq!(c.rejection_line(&cat, |_, _| unreachable!()), 1);
    }

    #[test]
    fn the_driver_leaderboard_speech_marks_milestones_and_big_climbs() {
        let mut lb = leaderboard::Leaderboards::default();
        let at = |lb: &mut leaderboard::Leaderboards, place: u32| {
            lb.drivers = vec![leaderboard::Entry { id: leaderboard::PLAYER, value: 0, rank: place, change: 0 }];
            lb.driver_speech()
        };
        assert_eq!(at(&mut lb, 120), None, "the first visit only stores the place");
        assert_eq!(at(&mut lb, 116), None, "a gain of 4 is too small");
        assert_eq!(at(&mut lb, 110), Some("Leaderboard_Driver_Climbing"));
        assert_eq!(at(&mut lb, 112), None, "falling back keeps the best");
        assert_eq!(lb.best_driver, Some(110));
        assert_eq!(at(&mut lb, 49), Some("Leaderboard_Driver_Top_50"));
        assert_eq!(at(&mut lb, 30), Some("Leaderboard_Driver_Climbing"), "inside the top 50 already");
        assert_eq!(at(&mut lb, 26), None);
        assert_eq!(at(&mut lb, 5), Some("Leaderboard_Driver_Top_10"), "the nearest milestone wins");
        assert_eq!(at(&mut lb, 0), Some("Leaderboard_Driver_Top"));
        assert_eq!(at(&mut lb, 0), None);
        lb.drivers.clear();
        assert_eq!(lb.driver_speech(), None, "no player entry yet");
    }

    #[test]
    fn races_are_drawn_by_order_then_by_layout_count_venues_first() {
        let cat = tiny();
        let pool = |tm: i32, order: i32| EventRace {
            track_model_id: tm,
            order_index: order,
            ..race(tm)
        };
        // Layouts 1 and 2 share venue 6, layout 3 is venue 7.
        let p = [pool(1, 2), pool(2, 1), pool(3, 3)];
        let ids = |v: Vec<EventRace>| v.iter().map(|r| r.track_model_id).collect::<Vec<_>>();
        let none = BTreeMap::new();
        assert_eq!(ids(field::draw_races(&cat, &p, 2, true, &none)), [2, 3]);
        // A repeat: fewest races first, venues first, then fill.
        let counts = BTreeMap::from([(2, 1), (3, 1)]);
        assert_eq!(ids(field::draw_races(&cat, &p, 2, false, &counts)), [1, 3]);
        assert_eq!(ids(field::draw_races(&cat, &p, 3, false, &counts)), [1, 3, 2]);
    }

    #[test]
    fn the_player_team_takes_over_a_non_key_team() {
        let cat = tiny();
        let mut c = founded();
        let mut rng = crate::series::Mt::new(7);
        let f = field::field(&cat, &c, field::Entry::Event(7), 999, &mut rng);
        assert_eq!(f.len(), 12);
        assert_eq!((f[0].entrant, f[0].livery_id), (Entrant::Player, 999));
        assert!((102..=107).contains(&f[0].team_id), "{}", f[0].team_id);
        // The key team's cars (drivers 1 and 2) stay.
        for d in [1, 2] {
            assert!(f.iter().any(|x| x.driver_id == Some(d)));
        }
        // With a team mate: both take one team's two cars; a team mate who
        // is an event driver gives his seat to a legend.
        c.team_mate = Some(state::HiredTeamMate {
            driver_id: 3,
            winnings_percentage: 20,
        });
        let mut rng = crate::series::Mt::new(7);
        let f = field::field(&cat, &c, field::Entry::Event(7), 999, &mut rng);
        assert_eq!(f.len(), 12);
        let mate = f.iter().find(|x| x.entrant == Entrant::TeamMate).unwrap();
        assert_eq!(mate.team_id, f[0].team_id);
        assert_eq!(mate.livery_id, 999, "in the player's model and livery");
        let legend_or_overwritten = f.iter().any(|x| x.driver_id == Some(50)) || f[0].team_id == 102;
        assert!(legend_or_overwritten);
        assert!(f.iter().filter(|x| x.driver_id == Some(3)).count() == 1, "only as the team mate");
    }

    /// The guest group (Ravenwest in the shipped data): due after the first
    /// finished event of a rank, then on `_hero` cars of one normal team in
    /// the rank's own-team events until a field had the team's car.
    #[test]
    fn the_guest_group_races_hero_cars_until_its_team_has_raced() {
        let mut cat = tiny();
        cat.team_types.insert(1, 3);
        for (id, skill) in [(20, 1.0), (21, 0.9)] {
            cat.drivers.insert(
                id,
                Driver {
                    id,
                    first_name: format!("G{id}"),
                    surname: String::new(),
                    team_id: 1,
                    skill,
                    virtual_performance: 0.5,
                },
            );
        }
        // Livery 100 + d is vehicle d; vehicles 7 to 10 (teams 104 and 105)
        // have a hero livery 900 + d after a plain one 800 + d.
        for d in 1..=12 {
            cat.liveries.insert(100 + d, (d, format!("car{d}_01")));
        }
        for d in 7..=10 {
            cat.liveries.insert(800 + d, (d, format!("car{d}_02")));
            cat.liveries.insert(900 + d, (d, format!("car{d}_hero")));
        }
        assert_eq!(cat.guest_group(), (1, vec![20, 21]));
        assert_eq!(cat.hero_livery(8), Some(908));
        assert_eq!(cat.hero_livery(3), None);
        let mut c = founded();
        let guests = |c: &Career, seed| {
            let mut rng = crate::series::Mt::new(seed);
            field::field(&cat, c, field::Entry::Event(7), 999, &mut rng)
                .into_iter()
                .filter(|x| x.team_id == 1)
                .collect::<Vec<_>>()
        };
        assert!(!c.guests_due_in(&cat, 7));
        assert!(guests(&c, 1).is_empty());
        // The first finished rank 1 event makes the group due.
        c.update_guests(&cat, 1, &[result(&[P, ai(3)])]);
        assert_eq!(c.guests_due, [true, false, false, false]);
        assert!(c.guests_due_in(&cat, 7));
        assert!(!c.guests_due_in(&cat, 78), "rank 4 event");
        for seed in 0..12 {
            let g = guests(&c, seed);
            assert_eq!(g.iter().map(|x| x.driver_id).collect::<Vec<_>>(), [Some(20), Some(21)], "seed {seed}");
            for x in &g {
                assert_eq!(x.entrant, Entrant::Ai { driver: x.driver_id.unwrap(), team: 1 });
                assert!((907..=910).contains(&x.livery_id), "hero livery: {}", x.livery_id);
            }
            // Both took one team's cars: 104 (vehicles 7, 8) or 105 (9, 10).
            let team_of = |l: i32| (l - 900 + 1) / 2 + 100;
            assert_eq!(team_of(g[0].livery_id), team_of(g[1].livery_id), "seed {seed}");
        }
        // A finished rank 1 event without the team's car changes nothing;
        // one with it ends the guest appearances of the rank.
        c.update_guests(&cat, 1, &[result(&[P, ai(3)])]);
        assert!(c.guests_due_in(&cat, 7));
        let raven = Entrant::Ai { driver: 20, team: 1 };
        c.update_guests(&cat, 1, &[result(&[P, raven])]);
        assert_eq!(c.guests_raced, [true, false, false, false]);
        assert!(!c.guests_due_in(&cat, 7));
        assert!(guests(&c, 1).is_empty());
    }

    #[test]
    fn a_race_offer_puts_the_player_in_the_offer_team() {
        let mut cat = tiny();
        let o = cat.driver_offers.get_mut(&12).unwrap();
        o.event_id = 7;
        o.team_id = 5;
        let c = Career::new();
        let mut rng = crate::series::Mt::new(1);
        let f = field::field(&cat, &c, field::Entry::Offer(12), 201, &mut rng);
        assert_eq!(f.len(), 12);
        assert_eq!((f[0].entrant, f[0].team_id), (Entrant::Player, 5));
        // Driver 1 (lowest index of team 5) is replaced; driver 2 stays.
        assert!(!f.iter().any(|x| x.driver_id == Some(1)));
        assert!(f.iter().any(|x| x.driver_id == Some(2) && x.team_id == 5));
    }

    #[test]
    fn the_grid_places_the_player_then_ranks_by_skill() {
        let cat = tiny();
        let c = founded();
        let mut rng = crate::series::Mt::new(3);
        let f = field::field(&cat, &c, field::Entry::Event(7), 999, &mut rng);
        let g = field::grid(&cat, &f, None, 12, 0, &mut rng);
        assert_eq!(g.len(), 12);
        assert_eq!(g[11], 0, "player at the back");
        let mut seen = g.clone();
        seen.sort_unstable();
        assert_eq!(seen, (0..12).collect::<Vec<_>>());
        // The most skilled drivers start near the front.
        let pos = |d: i32| g.iter().position(|&i| f[i].driver_id == Some(d));
        if let (Some(fast), Some(slow)) = (pos(12), pos(1)) {
            assert!(fast < slow);
        }
    }

    #[test]
    fn a_driven_offer_moves_its_slot_on() {
        let cat = tiny();
        let mut c = Career::new();
        assert_eq!(c.driver_offers_shown(&cat), [12]);
        // Missed or not, the next one comes, after the last the first again;
        // time trials take their turn like races [V 0x651920].
        let mut cat = cat;
        for (id, order_index, objective) in [(16, 2, OfferObjective::TimeTrial), (17, 3, OfferObjective::BeatRival)] {
            let offer = DriverOffer { id, order_index, objective, ..cat.driver_offers[&12].clone() };
            cat.driver_offers.insert(id, offer);
        }
        for next in [16, 17, 12] {
            let id = c.driver_offers_shown(&cat)[0];
            apply_driver_offer(&cat, &mut c, id, false, &[], &Default::default()).unwrap();
            assert_eq!(c.driver_offers_shown(&cat), [next]);
        }
        // An older save has no slots: the first offer not driven yet.
        let old = save::write(&c).unwrap();
        let old: Vec<&str> = old.lines().filter(|l| !l.starts_with("offer_slots") && !l.starts_with("completed_offer 17") && !l.starts_with("checksum")).collect();
        let mut old = save::read(&save::sealed(&(old.join("\n") + "\n"))).unwrap();
        assert_eq!(old.driver_offers_shown(&cat), [17]);
        old.ensure_leaderboards(&cat);
        assert_eq!(old.offer_slots, Some([3, 0, 0]));
        // A new licence starts the region's list from its first offer.
        c.offer_slots = Some([2, 0, 0]);
        let mut races = founded();
        races.offer_slots = Some([2, 2, 2]);
        races.reputation[Region::Europe as usize] = 79_999;
        apply_event(&cat, &mut races, 7, &[result(&[P])], &plain()).unwrap();
        assert_eq!(races.offer_slots, Some([2, 0, 2]));
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn a_new_career_shows_one_offer_per_region() {
        let cat = catalogue();
        let mut c = Career::new();
        assert_eq!(c.driver_offers_shown(&cat), [2, 15, 25]);
        // The second rookie offer of Europe is a time trial [D].
        c.offer_slots = Some([9, 1, 0]);
        assert_eq!(c.driver_offers_shown(&cat), [14, 16, 25]);
        // Every slot can go round: the lists have no gaps.
        for tier in cat.tiers.iter().filter(|t| t.driver_offers) {
            let mut order: Vec<i32> = cat.driver_offers.values().filter(|o| o.tier_id == tier.id).map(|o| o.order_index).collect();
            order.sort_unstable();
            assert_eq!(order, (0..order.len() as i32).collect::<Vec<_>>(), "tier {}", tier.id);
        }
        let bmw = &cat.driver_offers[&23];
        assert_eq!(cat.vehicles[&bmw.vehicle_id.unwrap()].stem, "bmw");
        assert_eq!(bmw.races.len(), 1);
    }

    #[test]
    fn ranks_licences_and_garages_follow_reputation() {
        let cat = tiny();
        let mut c = founded();
        assert_eq!((c.licences(&cat), c.garages(&cat)), (0, 1));
        c.reputation[Region::Europe as usize] = 80000;
        assert_eq!(c.rank(&cat, Region::Europe), 1);
        assert_eq!((c.licences(&cat), c.garages(&cat)), (1, 2));
        assert!(c.tier_open(&cat, 2));
        c.reputation[Region::Japan as usize] = 250000;
        c.reputation[Region::UnitedStates as usize] = 80000;
        assert_eq!((c.licences(&cat), c.garages(&cat)), (4, 3));
        assert_eq!(c.overall_rank(&cat), 2);
        assert!(!c.tier_open(&cat, 14));
        // International by the total of all regions, Le Mans included.
        c.reputation[Region::LeMans as usize] = 590000;
        assert_eq!(c.total_reputation(), 1000000);
        assert_eq!(c.overall_rank(&cat), 3);
        assert_eq!(c.rank(&cat, Region::Europe), 3);
        assert_eq!(c.licences(&cat), 7);
        assert!(c.tier_open(&cat, 14));
    }

    /// The podium's boxes: what each asks for, and what its events offer.
    #[test]
    fn the_podium_shows_what_each_licence_opens() {
        let mut cat = tiny();
        cat.events.get_mut(&34).unwrap().vehicles = vec![43];
        for (id, slot) in [(7, 0), (34, 4)] {
            cat.events.get_mut(&id).unwrap().order_index = slot;
        }
        let mut c = founded();
        c.reputation[Region::Europe as usize] = 35_600;
        let boxes = c.podium(&cat);
        assert_eq!(boxes.iter().map(podium::PodiumBox::name).collect::<Vec<_>>(), ["rookie_2", "pro_2", "international"]);
        let [rookie, pro, last] = boxes.as_slice() else { panic!() };
        assert_eq!((rookie.open, pro.open, last.open), (true, false, false));
        // The International box does not say what it asks for.
        assert_eq!((rookie.required, pro.required, last.required), (None, Some(44_400), None));
        assert_eq!(rookie.slates.iter().map(|s| s.slot).collect::<Vec<_>>(), ["top_left", "bottom_left"]);
        // New it costs 55,000; a used one on eBay may be cheaper.
        let used = c.ebay.clone().cheapest(&cat, 43).unwrap();
        assert!(used < 55_000);
        assert_eq!(rookie.slates[1].label, podium::Label::From(used));
        assert!(rookie.rival.as_ref().is_some_and(|r| !r.open && !r.won && r.prize == 500_000));
        c.money = 60_000;
        c.buy_car(&cat, 43).unwrap();
        assert_eq!(c.podium(&cat)[0].slates[1].label, podium::Label::New);
        c.event_results.insert(34, 2);
        let entered = &c.podium(&cat)[0].slates[1];
        assert_eq!((entered.label, entered.best), (podium::Label::None, Some(2)));
    }

    #[test]
    fn last_licence_follows_recent_promotions_and_round_trips() {
        let cat = tiny();
        let mut career = founded();
        assert_eq!(career.licences_held(&cat), 3);
        assert_eq!(career.last_licence_key(&cat).as_deref(), Some("license_rookie"));
        career.reputation[Region::Japan as usize] = 250000;
        career.reputation[Region::Europe as usize] = 79999;
        assert_eq!(career.last_licence_key(&cat).as_deref(), Some("license_expert_japan"));

        apply_event(&cat, &mut career, 7, &[result(&[P, T])], &plain()).unwrap();
        let mut loaded = save::read(&save::write(&career).unwrap()).unwrap();
        assert_eq!(loaded.licences_held(&cat), 6);
        assert_eq!(loaded.last_licence_key(&cat).as_deref(), Some("license_pro_europe"));

        loaded.last_licence_region = None;
        assert_eq!(loaded.last_licence_key(&cat), None, "two promoted regions have no known order");
        loaded.reputation[Region::LeMans as usize] = 1_000_000;
        assert_eq!(loaded.licences_held(&cat), 10);
        assert_eq!(loaded.last_licence_key(&cat).as_deref(), Some("license_international"));
    }

    #[test]
    fn a_season_is_four_events_and_le_mans() {
        let cat = tiny();
        let mut c = founded();
        let races = [result(&[ai(1), P])];
        let before = c.money;
        for _ in 0..3 {
            apply_event(&cat, &mut c, 34, &races, &plain()).unwrap();
        }
        assert_eq!(c.season_state(), SeasonState::Running);
        apply_event(&cat, &mut c, 34, &races, &plain()).unwrap();
        assert_eq!(c.season_state(), SeasonState::LeMansPending);
        assert!(!c.end_season(&cat));
        // Season's Earnings: every payout of the season, cleared at its end.
        assert!(c.money > before);
        assert_eq!(c.season_earnings, c.money - before);
        // Second places: no event win; reputation counts every payout.
        let totals = c.season_totals();
        assert_eq!(totals.event_wins, 0);
        assert_eq!(totals.reputation, c.total_reputation());
        assert!(totals.reputation > 0);
        c.refuse_lemans();
        assert_eq!(c.season_state(), SeasonState::Ended);
        assert!(c.end_season(&cat));
        assert_eq!(c.previous_totals, totals);
        assert_eq!(c.season_totals(), SeasonTotals::default());
        assert_eq!(c.season_earnings, 0);
        assert_eq!(c.season_number, 2);
        assert_eq!(c.previous_season.len(), 4);
        assert!(c.season.is_empty());
    }

    #[test]
    fn head_to_head_opens_after_winning_the_tier() {
        let cat = tiny();
        let mut c = founded();
        let win = [result(&[P, ai(1)])];
        assert!(!c.event_open(&cat, 69));
        apply_event(&cat, &mut c, 7, &win, &plain()).unwrap();
        assert!(!c.event_open(&cat, 69));
        apply_event(&cat, &mut c, 34, &win, &plain()).unwrap();
        assert!(c.event_open(&cat, 69));
        let before = c.total_reputation();
        let p = apply_event(&cat, &mut c, 69, &win, &plain()).unwrap();
        assert_eq!(p.prize, 500000);
        assert!(p.head_to_head && p.position == Some(0));
        assert_eq!(c.total_reputation(), before);
        assert!(!c.game_completed);
        assert!(p.unlocked_cars.is_empty(), "a Europe head-to-head unlocks nothing");
        c.head_to_heads.insert(78);
        let lost = [result(&[ai(1), P])];
        let p = apply_event(&cat, &mut c, 78, &lost, &plain()).unwrap();
        assert!(p.unlocked_cars.is_empty() && c.cars.is_empty());
        // Ninja stays locked until the International head-to-head is won.
        assert_eq!(c.unlocked_difficulties(&cat), 5);
        let p = apply_event(&cat, &mut c, 78, &win, &plain()).unwrap();
        assert!(c.game_completed);
        assert_eq!(c.unlocked_difficulties(&cat), 6);
        // The International win puts every purchasable car in the garage.
        assert_eq!(p.unlocked_cars, [43]);
        assert_eq!(c.cars.iter().map(|c| c.vehicle_id).collect::<Vec<_>>(), [43]);
        let p = apply_event(&cat, &mut c, 78, &win, &plain()).unwrap();
        assert!(p.unlocked_cars.is_empty(), "owned cars stay as they are");
    }

    /// The prize table is an extra: off, a win pays as the original; on, the
    /// first win gives the car and its scene, or the sum when the car is there.
    #[test]
    fn the_first_win_over_a_rival_gives_the_car_with_extra_content_only() {
        let mut cat = tiny();
        cat.head_to_head_rewards = BTreeMap::from([(69, (43, 750_000))]);
        let (win, lost) = ([result(&[P, ai(1)])], [result(&[ai(1), P])]);
        let car_ids = |c: &Career| c.cars.iter().map(|c| c.vehicle_id).collect::<Vec<_>>();
        let mut c = founded();
        let p = apply_event(&cat, &mut c, 69, &win, &plain()).unwrap();
        assert_eq!((p.rival_prize, p.money(), c.car_won), (None, 500_000, None));
        assert!(c.cars.is_empty());

        cat.extras = true;
        let p = apply_event(&cat, &mut c, 69, &win, &plain()).unwrap();
        assert_eq!(p.rival_prize, None, "won before: no prize after the fact");
        let mut c = founded();
        let p = apply_event(&cat, &mut c, 69, &lost, &plain()).unwrap();
        assert_eq!((p.rival_prize, c.car_won), (None, None));
        let p = apply_event(&cat, &mut c, 69, &win, &plain()).unwrap();
        assert_eq!((p.rival_prize, p.money()), (Some(Prize::Car(43)), 500_000));
        assert_eq!((car_ids(&c), c.car_won), (vec![43], Some(43)));
        let back = save::read(&save::write(&c).unwrap()).unwrap();
        assert_eq!(back.car_won, Some(43), "the scene waits in the save");
        c.scene_shown(GarageScene::CarWon);
        assert_eq!(c.car_won, None);
        assert!(!save::write(&c).unwrap().contains("car_won"));
        let p = apply_event(&cat, &mut c, 69, &win, &plain()).unwrap();
        assert_eq!((p.rival_prize, p.money(), car_ids(&c)), (None, 500_000, vec![43]), "once");

        // The team has the car already, on show or set aside.
        for parked in [false, true] {
            let mut c = founded();
            c.money = 60_000;
            c.buy_car(&cat, 43).unwrap();
            if parked {
                std::mem::swap(&mut c.cars, &mut c.parked_cars);
            }
            let before = c.money;
            let p = apply_event(&cat, &mut c, 69, &win, &plain()).unwrap();
            assert_eq!(p.rival_prize, Some(Prize::Money { vehicle_id: 43, amount: 750_000 }));
            assert_eq!((p.money(), c.money - before, c.car_won), (1_250_000, 1_250_000, None));
        }
    }

    /// Every head-to-head has a prize car that the game sells: none is lost when
    /// extra content is turned off. Only two can be won in another model than
    /// the prize; the others pay the sum.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_head_to_head_has_a_prize_car_on_sale() {
        let cat = catalogue();
        let rivals: Vec<_> = cat.events.values().filter(|e| e.head_to_head && cat.head_to_head_rewards.contains_key(&e.id)).collect();
        assert_eq!((rivals.len(), cat.head_to_head_rewards.len()), (10, 10));
        for (car, sum) in cat.head_to_head_rewards.values() {
            assert!(cat.vehicles[car].purchasable && *sum > 0, "{car}");
        }
        let stem = |id: &i32| &cat.vehicles[id].stem;
        let gives = |e: &&&Event| e.vehicles.iter().any(|v| stem(v) != stem(&cat.head_to_head_rewards[&e.id].0));
        assert_eq!(rivals.iter().filter(gives).map(|e| e.id).collect::<Vec<_>>(), [71, 79]);
    }

    #[test]
    fn cars_are_bought_and_sold_at_list_prices() {
        let cat = tiny();
        let mut c = founded();
        c.money = 60000;
        c.buy_car(&cat, 43).unwrap();
        assert_eq!(c.money, 5000);
        assert!(c.buy_car(&cat, 43).is_err());
        assert_eq!(c.sell_car(&cat, 0).unwrap(), 30000);
        assert_eq!(c.money, 35000);
    }

    #[test]
    fn carried_wear_follows_the_owned_car_and_a_sale_drops_it() {
        let cat = tiny();
        let mut c = founded();
        c.money = 200_000;
        assert!(!c.record_carried_wear(43, 5000., 1), "not owned");
        c.buy_car(&cat, 43).unwrap();
        assert_eq!(c.cars[0].carry, carry::Carry::default(), "a bought car starts clean");
        assert!(c.record_carried_wear(43, 5000., 0));
        assert!(c.record_carried_wear(43, 3000., 1));
        assert_eq!(c.cars[0].carry, carry::Carry { wash_m: 8000., terminal_damage: 1, deformation: None });
        assert!(!c.record_deformation(44, [1; grid_world::deformation_snapshot::BYTES]), "not owned");
        assert!(c.record_deformation(43, [1; grid_world::deformation_snapshot::BYTES]));
        assert_eq!(c.cars[0].carry.deformation, Some([1; grid_world::deformation_snapshot::BYTES]));
        // Washing takes the dirt only.
        c.wash_car(0).unwrap();
        assert_eq!((c.cars[0].carry.wash_m, c.cars[0].carry.terminal_damage), (0., 1));
        assert!(c.cars[0].carry.deformation.is_some() && c.wash_car(1).is_err());
        assert!(!c.can_sell(), "the last car stays");
        c.sell_car(&cat, 0).unwrap();
        c.buy_car(&cat, 43).unwrap();
        assert_eq!(c.cars[0].carry, carry::Carry::default(), "0x5E96F0/0x5E96E0 at the sale");
    }

    #[test]
    fn saves_round_trip_and_reject_tampering() {
        let cat = tiny();
        let mut c = founded();
        c.team_name = "Ravenwest Motorsport".into();
        c.money = 123456;
        c.reputation = [1, 2, 3, 4, 5];
        c.hire(8, 0, 25).unwrap();
        apply_event(&cat, &mut c, 7, &[result(&[P, T])], &plain()).unwrap();
        c.place_sponsor(71, None).unwrap();
        c.place_sponsor(73, Some(6)).unwrap();
        c.completed_offers.insert(12);
        c.previous_season.push(SeasonEntry::DriverOffer(12));
        c.head_to_heads.insert(69);
        c.count_race(24);
        c.count_race(24);
        c.team_livery = Some(TeamLivery {
            pattern: 3,
            colours: [1, 22, 40],
            number: 17,
        });
        c.previous_totals = SeasonTotals {
            event_wins: 2,
            money: 51000,
            reputation: 900,
        };
        c.leaderboards.counter = 3;
        c.leaderboards.best_driver = Some(17);
        assert_eq!(c.guests_due, [true, false, false, false], "event 7 is a rank 1 event");
        c.guests_raced[2] = true;
        c.wrecked_races = 4;
        c.mod_liveries.insert(9, 20);
        c.leaderboards.drivers.push(leaderboard::Entry { id: -2, value: 5, rank: 1, change: -1 });
        c.leaderboards.drivers.push(leaderboard::Entry { id: 64, value: 9, rank: 0, change: 1 });
        c.leaderboards.teams.push(leaderboard::Entry { id: 54, value: 70, rank: 0, change: 0 });
        c.cars.push(state::OwnedCar {
            vehicle_id: 43,
            livery: 2,
            race_wins: 1,
            event_wins: 0,
            major_crashes: 0,
            odometer_m: 0.0,
            paid: 0,
            carry: carry::Carry { wash_m: 12345.5, terminal_damage: 2, deformation: None },
        });
        let text = save::write(&c).unwrap();
        assert!(text.contains(" 12345.5 2\n"), "the carried wear is saved");
        assert!(text.contains("team_livery 3 1 22 40 17
"));
        assert!(text.contains("season_event_wins 1
"), "event 7 won");
        assert!(text.contains("layout_races 24 2\n"));
        assert_eq!(save::read(&text).unwrap(), c);
        let forged = text.replace("money 1", "money 9");
        assert!(save::read(&forged).is_err());
        assert!(save::read("grid-career 2\nchecksum 0\n").is_err());
        c.team_name = "a\nb".into();
        assert!(save::write(&c).is_err());
    }

    fn catalogue() -> Catalogue {
        let root = std::path::PathBuf::from(
            std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"),
        );
        Catalogue::load(&root).unwrap()
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn catalogue_reads_the_career_tables() {
        let c = catalogue();
        let reps: Vec<i64> = c.ranks.iter().map(|r| r.reputation_to_unlock).collect();
        assert_eq!(reps, [0, 80000, 250000, 1000000]);
        assert_eq!(c.start_money, 40000);
        assert_eq!(c.initial_vehicle_id, 43);
        assert_eq!(c.vehicles[&43].stem, "bos");
        // Row 144: the carried cosmetic maxima (0x63D0B0) for every car.
        let mut maxima: BTreeMap<String, usize> = BTreeMap::new();
        for v in c.vehicles.values() {
            for m in [v.max_maintained_dirt, v.max_maintained_scratches, v.max_maintained_dents] {
                assert!(m.is_finite() && m >= 0., "{} {m}", v.stem);
            }
            let key = format!("{} {} {}", v.max_maintained_dirt, v.max_maintained_scratches, v.max_maintained_dents);
            *maxima.entry(key).or_default() += 1;
        }
        eprintln!("career_maintained_maxima vehicles={} dirt_scratches_dents={maxima:?}", c.vehicles.len());
        assert_eq!(c.reputation_fractions.len(), 15);
        assert_eq!(c.reputation_fractions[0], 0.5);
        // Every model that an event allows and the game sells can be bought
        // there: in 11 events a row that is not for sale comes first.
        let mut hidden = 0;
        for event in c.events.values() {
            for v in event.vehicles.iter().filter_map(|id| c.vehicles.get(id)).filter(|v| v.purchasable) {
                assert!(c.event_vehicle(event.id, &v.stem).unwrap().purchasable, "event {} {}", event.id, v.stem);
                let first = event.vehicles.iter().filter_map(|id| c.vehicles.get(id)).find(|other| other.stem == v.stem);
                hidden += usize::from(!first.unwrap().purchasable);
            }
        }
        assert!(hidden >= 11, "{hidden}");
        let bmw = c.event(7).unwrap();
        assert_eq!(bmw.name, "bmw_si_tour");
        assert_eq!(bmw.tier_id, 1);
        assert_eq!(bmw.num_competitions, 2);
        assert_eq!(bmw.prize_money_for_first, 30000);
        assert_eq!(bmw.money_fractions.len(), 18);
        // Two races drawn from a pool of four layouts [D].
        assert_eq!(bmw.races.len(), 4);
        assert!(!bmw.vehicles.is_empty());
        assert_eq!(bmw.money_fractions[1], 0.85);
        assert_eq!(bmw.sponsor_offers.len(), 3);
        assert_eq!(c.events.len(), 71);
        assert_eq!(c.team_mates.len(), 35);
        assert_eq!(c.driver_offers.len(), 76);
        assert_eq!(c.difficulties.len(), 24);
        let offer = &c.driver_offers[&16];
        assert_eq!(offer.target_times, [108.0, 107.0, 106.0, 105.0, 104.0, 103.0]);
        // The hire pool is `driver.can_be_hired` (345 rows) [D, V 0x662850].
        assert_eq!(c.hireable.len(), 345);
        assert_eq!(c.fee_ranges.len(), 7);
        assert_eq!(c.fee_ranges[6], (5000000, 10000000));
        assert_eq!(c.assist_rewards, AssistRewards::default());
        let offers: usize = c.events.values().map(|e| e.sponsor_offers.len()).sum();
        assert_eq!(offers, 156);
        // The shipped events reproduce the worked examples.
        assert_eq!(rules::prize(bmw, 1), 25500);
        let gt2 = c.event(31).unwrap();
        assert_eq!(rules::prize(gt2, 2), 112500);
        assert_eq!(
            rules::reputation_base(&c.reputation_fractions, gt2.reputation_pot, 9),
            4800
        );
        // One head-to-head per regional and international tier.
        for t in c
            .tiers
            .iter()
            .filter(|t| !t.driver_offers && [1, 2, 3, 4].contains(&t.region.id()))
            .filter(|t| t.name != "garage_tier")
        {
            let h2h = c.tier_events(t.id).iter().filter(|e| e.head_to_head).count();
            assert_eq!(h2h, 1, "tier {}", t.name);
        }
    }

    /// bmw_si_tour (DRAW_FIELD worked example): the first entry draws the
    /// Nurburgring Sprint then the GP reverse; the field is its 20
    /// `event_driver` cars, Victor Rossi's (key team) untouched, the player
    /// in one of the 9 other teams.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn bmw_si_tour_draw_and_field_follow_the_original() {
        let cat = catalogue();
        let e = cat.event(7).unwrap();
        let races = field::draw_races(&cat, &e.races, 2, true, &BTreeMap::new());
        let layouts: Vec<i32> = races.iter().map(|r| r.track_model_id).collect();
        assert_eq!(layouts, [24, 99]);
        assert_eq!(races.iter().map(|r| r.laps).collect::<Vec<_>>(), [3, 2]);
        let mut c = Career::new();
        c.team_founded = true;
        let teams = [116, 117, 119, 120, 121, 123, 124, 125, 368];
        for seed in 0..20 {
            let mut rng = crate::series::Mt::new(seed);
            let f = field::field(&cat, &c, field::Entry::Event(7), 140, &mut rng);
            assert_eq!(f.len(), 20);
            assert!(teams.contains(&f[0].team_id), "{}", f[0].team_id);
            assert_eq!(f.iter().filter(|x| x.team_id == 5).count(), 2);
            let g = field::grid(&cat, &f, Some(150), 14, 2, &mut rng);
            let slot = g.iter().position(|&i| i == 0).unwrap();
            assert!(slot == 13 || slot == 14, "player slot {slot}");
        }
        // The guest group: Ravenwest's McKane and Scott (drivers 489, 490)
        // on the BMW (vehicle 9) cars of one team, in bmw_hero (livery 149).
        assert_eq!(cat.guest_group(), (1, vec![489, 490]));
        assert_eq!(cat.hero_livery(9), Some(149));
        let mut g = c.clone();
        g.guests_due = [true; 4];
        assert!(g.guests_due_in(&cat, 7));
        for seed in 0..20 {
            let mut rng = crate::series::Mt::new(seed);
            let f = field::field(&cat, &g, field::Entry::Event(7), 140, &mut rng);
            assert_eq!(f.len(), 20);
            let guests: Vec<(Option<i32>, i32)> =
                f.iter().filter(|x| x.team_id == 1).map(|x| (x.driver_id, x.livery_id)).collect();
            assert_eq!(guests, [(Some(489), 149), (Some(490), 149)], "seed {seed}");
        }
        // Race 2 (pool row 39): Fraga (driver 11) is named to slots 1-3.
        let mut rng = crate::series::Mt::new(5);
        let f = field::field(&cat, &c, field::Entry::Event(7), 140, &mut rng);
        if let Some(i) = f.iter().position(|x| x.driver_id == Some(11)) {
            let g = field::grid(&cat, &f, Some(39), 14, 2, &mut rng);
            assert!(g.iter().position(|&k| k == i).unwrap() < 3);
        }
    }

    /// The Le Mans fields (0x663860) of every selection event, for each of its
    /// cars: named rivals of several classes, the team mate in the flagged
    /// seat, the grid sorted by class.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn le_mans_fields_follow_the_restriction_rows() {
        let cat = catalogue();
        let mut alone = Career::new();
        alone.team_founded = true;
        let mut paired = alone.clone();
        paired.team_mate = Some(state::HiredTeamMate { driver_id: 9, winnings_percentage: 20 });
        let mut events = 0;
        for event in cat.events.values().filter(|e| e.use_lemans_selection) {
            events += 1;
            assert_eq!(field::is_lemans_24(&cat, event), (13..=16).contains(&event.id), "event {}", event.id);
            // The second DBR9 (54) cannot be bought.
            for &vehicle_id in event.vehicles.iter().filter(|&v| cat.vehicles[v].purchasable) {
                assert!(cat.vehicles[&vehicle_id].can_enter_le_mans, "event {} vehicle {vehicle_id}", event.id);
                let own = field::LeMansCar::own(&cat, vehicle_id);
                assert!(cat.liveries[&own.livery_id].1.ends_with("_user"), "vehicle {vehicle_id}");
                let entry = field::Entry::Event(event.id);
                let f = field::lemans_field(&cat, &alone, entry, own);
                assert!((13..=17).contains(&f.len()), "event {} vehicle {vehicle_id}: {} cars", event.id, f.len());
                assert_eq!((f[0].entrant, f[0].livery_id), (Entrant::Player, own.livery_id));
                for c in &f[1..] {
                    let d = &cat.drivers[&c.driver_id.unwrap()];
                    assert!(!d.surname.is_empty() && c.team_id == d.team_id && cat.liveries.contains_key(&c.livery_id));
                }
                // The team mate takes one rival's seat in the player's model.
                let g = field::lemans_field(&cat, &paired, entry, own);
                assert_eq!(g.len(), f.len());
                let changed: Vec<usize> = (0..f.len()).filter(|&i| f[i] != g[i]).collect();
                assert_eq!(changed.len(), 1, "event {} vehicle {vehicle_id}", event.id);
                let mate = &g[changed[0]];
                assert_eq!((mate.entrant, mate.driver_id, mate.livery_id), (Entrant::TeamMate, Some(9), own.livery_id));
                // The grid: classes in order, the player anywhere in theirs.
                let keys = field::lemans_keys(&cat, &g);
                assert!(keys.iter().all(|k| (1..=4).contains(k)), "{keys:?}");
                assert!(keys.iter().any(|k| *k != keys[0]), "several classes");
                let mut slots = std::collections::BTreeSet::new();
                for seed in 0..40 {
                    let grid = field::lemans_grid(&keys, &mut crate::series::Mt::new(seed));
                    assert!(grid.windows(2).all(|w| keys[w[0]] <= keys[w[1]]));
                    let mut seen = grid.clone();
                    seen.sort_unstable();
                    assert_eq!(seen, (0..g.len()).collect::<Vec<_>>());
                    slots.insert(grid.iter().position(|&i| i == 0).unwrap());
                }
                assert!(slots.len() > 1, "event {} vehicle {vehicle_id}: always slot {slots:?}", event.id);
            }
        }
        assert_eq!(events, 8);
        // The driver offers of these events: nobody else in the offer's
        // livery, no own team mate, and a rival team that is on the grid.
        let mut offers = 0;
        for o in cat.driver_offers.values().filter(|o| cat.event(o.event_id).is_some_and(|e| e.use_lemans_selection)) {
            offers += 1;
            let own = field::LeMansCar { vehicle_id: 0, livery_id: 0 };
            let f = field::lemans_field(&cat, &paired, field::Entry::Offer(o.id), own);
            assert!(f.len() >= 13, "offer {}: {} cars", o.id, f.len());
            assert_eq!(f.iter().filter(|c| c.livery_id == o.vehicle_livery_id).count(), 1, "offer {}", o.id);
            assert!(f.iter().all(|c| c.entrant != Entrant::TeamMate));
            if o.objective == OfferObjective::BeatRival {
                assert!(f.iter().any(|c| c.team_id == o.objective_team_id), "offer {}: no rival", o.id);
            }
        }
        assert_eq!(offers, 21);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn le_mans_offers_follow_the_overall_rank_and_livery_tables_load() {
        let cat = catalogue();
        let mut c = founded();
        assert!(c.lemans_offers_shown(&cat).is_empty(), "only while Le Mans is pending");
        for id in [1, 2, 3, 4] {
            c.count_in_season(SeasonEntry::Event(id));
        }
        assert_eq!(c.season_state(), SeasonState::LeMansPending);
        let tiers = |c: &Career| -> Vec<i32> {
            c.lemans_offers_shown(&cat)
                .iter()
                .map(|o| cat.driver_offers[o].tier_id)
                .collect()
        };
        // Rookie: the rank-1 tiers by order_index 0, 1, 2 (tier.tsv: 32, 30, 31).
        assert_eq!(tiers(&c), [32, 30, 31]);
        c.reputation[Region::Europe as usize] = cat.ranks[1].reputation_to_unlock;
        assert_eq!(tiers(&c).len(), 3);
        assert!(tiers(&c).iter().all(|t| cat.tier(*t).unwrap().rank_id == 2));
        // Every offer shown is a Le Mans 24 Hours race.
        for o in c.lemans_offers_shown(&cat) {
            assert_eq!(cat.tier(cat.driver_offers[&o].tier_id).unwrap().region, Region::LeMans);
        }
        let l = &cat.livery_choices;
        assert_eq!((l.patterns.len(), l.colours.len(), l.numbers.len()), (52, 65, 100));
        assert_eq!(l.numbers[0].1, "00");
        assert!(TeamLivery::first(l).is_some());
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn routine_b_pays_the_le_mans_24_hours_by_class_from_the_whole_pot() {
        let cat = catalogue();
        let event = cat.event(13).unwrap();
        assert_eq!(cat.tier(event.tier_id).unwrap().region, Region::LeMans);
        // Five faster cars of another class, then one of the player's.
        let order: Vec<Entrant> = (1..=6).map(ai).chain([P, ai(7)]).collect();
        let class_of = |e: Entrant| Some(if matches!(e, Entrant::Ai { driver: 1..=5, .. }) { 2 } else { 1 });
        let mut c = founded();
        let races = [result(&order)];
        let p = apply_event_in_classes(&cat, &mut c, 13, &races, &plain(), &class_of).unwrap();
        assert_eq!(p.position, Some(1), "second in class, seventh overall");
        assert_eq!(p.prize, rules::prize(event, 1));
        let base = rules::reputation_base(&cat.reputation_fractions, event.reputation_pot, 1);
        assert_eq!(p.reputation_base, base);
        assert_eq!(p.team_win_bonus, 0, "ai(6) leads the class");
        assert!(!c.reputation_pots.contains_key(&13), "routine B keeps the pot");
        // Again: the same pot; and leading the class wins the team bonus.
        let order: Vec<Entrant> = (1..=5).map(ai).chain([P, ai(6), ai(7)]).collect();
        // The run's settings: every aid on, the career's Normal difficulty.
        let normal = RaceSettings { star_level: 1, ..plain() };
        let p = apply_event_in_classes(&cat, &mut c, 13, &[result(&order)], &normal, &class_of).unwrap();
        assert_eq!(p.position, Some(0));
        assert_eq!(
            p.reputation_base,
            rules::reputation_base(&cat.reputation_fractions, event.reputation_pot, 0)
        );
        assert!(p.team_win_bonus > 0);
        // Without classes every car counts in one class.
        let mut a = founded();
        let p = apply_event(&cat, &mut a, 13, &[result(&order)], &plain()).unwrap();
        assert_eq!(p.position, Some(5));
    }

    /// The unattended Le Mans 24 Hours run of Q10 (`local/q10-lemans/run3`):
    /// the player 13th of 17 overall behind three cars of its class (GT2)
    /// was paid as fourth in class, prize 60,000, reputation 10,800 from the
    /// whole pot (base 12,000 at Normal, star level 1: F = -0.1), no team
    /// win, and the save kept no pot entry for event 13.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn le_mans_24_hours_pays_the_q10_run_as_fourth_in_class() {
        let cat = catalogue();
        let event = cat.event(13).unwrap();
        let order: Vec<Entrant> = [1, 2, 3, 5, 4, 7, 8, 15, 9, 11, 12, 6]
            .into_iter()
            .map(ai)
            .chain([P])
            .chain([13, 16, 10, 14].into_iter().map(ai))
            .collect();
        let gt2 = |e: Entrant| match e {
            Entrant::Ai { driver, .. } => [15, 11, 12, 13, 16, 10, 14].contains(&driver),
            _ => true,
        };
        let class_of = |e: Entrant| Some(if gt2(e) { 1 } else { 2 });
        let mut c = founded();
        // The run's settings: every aid on, the career's Normal difficulty.
        let normal = RaceSettings { star_level: 1, ..plain() };
        let p = apply_event_in_classes(&cat, &mut c, 13, &[result(&order)], &normal, &class_of).unwrap();
        eprintln!(
            "event 13: prize_first={} money={:?} pot={} rep={:?} base={} bonus={}",
            event.prize_money_for_first,
            event.money_fractions,
            event.reputation_pot,
            cat.reputation_fractions,
            p.reputation_base,
            p.reputation_bonus
        );
        assert_eq!(p.position, Some(3));
        assert_eq!(p.prize, 60_000);
        assert_eq!(p.team_win_bonus, 0);
        assert_eq!(
            p.reputation_base,
            rules::reputation_base(&cat.reputation_fractions, event.reputation_pot, 3)
        );
        assert_eq!((p.reputation_base, p.reputation_bonus), (12_000, -1_200));
        assert_eq!(p.reputation(), 10_800);
        assert!(!c.reputation_pots.contains_key(&13));
    }

    /// L21 (F1093 left it open): a career from an empty bank, on the money
    /// it earns, through the Le Mans 24 Hours with a hired team mate. Arc 1
    /// takes the first shown driver offer (objective met) until the team is
    /// founded; each season wins four own events (the open event with the
    /// most reputation left in its pot that a car the team owns, or the
    /// cheapest one it can buy, can enter),
    /// hires the cheapest pool driver once a team mate can be hired and
    /// puts them second in every race, then drives the Le Mans 24 Hours
    /// when the team can field a car, else refuses it. Every payout must
    /// add up in the bank, and the team mate's prize must be the team's
    /// share (0x677D87) of the second place.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn a_career_from_an_empty_bank_reaches_le_mans_and_pays_the_teammate_share() {
        let cat = catalogue();
        let mut c = Career::new();
        assert_eq!(c.money, 0);
        let mut earned = 0;
        let mut offers = Vec::new();
        while !c.team_founded {
            let id = *c.driver_offers_shown(&cat).first().expect("a driver offer");
            earned += apply_driver_offer(&cat, &mut c, id, true, &[result(&[P])], &plain()).unwrap().money();
            offers.push(id);
            assert!(offers.len() < 40, "the team is never founded: {offers:?}");
        }
        assert_eq!(c.money, earned - cat.start_money);
        assert!(c.cars.iter().any(|x| x.vehicle_id == cat.initial_vehicle_id));
        eprintln!("arc 1: offers {offers:?} earned {earned}, opening money {}", c.money);
        // The cheapest car of `event` the team owns (price 0) or can buy.
        let car_for = |c: &Career, event: &Event| -> Option<(i32, i64)> {
            event
                .vehicles
                .iter()
                .filter_map(|v| {
                    let owned = c.cars.iter().any(|x| x.vehicle_id == *v);
                    let vehicle = cat.vehicles.get(v)?;
                    if owned {
                        Some((*v, 0))
                    } else {
                        (vehicle.purchasable && vehicle.purchase_price <= c.money).then_some((*v, vehicle.purchase_price))
                    }
                })
                .min_by_key(|&(v, price)| (price, v))
        };
        let mut shares = 0;
        let mut lemans_with_mate = false;
        for season in 1..=6 {
            let opening = c.money;
            let mut trail = Vec::new();
            while c.season_state() == SeasonState::Running {
                let pick = cat
                    .events
                    .values()
                    .filter(|e| {
                        c.event_open(&cat, e.id)
                            && !e.head_to_head
                            && !e.use_lemans_selection
                            && e.competition_format_id == 1
                            && e.num_competitions >= 1
                            && cat.tier(e.tier_id).is_some_and(|t| t.region != Region::LeMans)
                    })
                    .filter_map(|e| car_for(&c, e).map(|car| (e, car)))
                    // As a player would: the event with the most reputation
                    // left in its pot, the lowest id on a tie.
                    .max_by_key(|(e, _)| (c.reputation_pots.get(&e.id).copied().unwrap_or(e.reputation_pot), -e.id));
                let Some((event, (vehicle, price))) = pick else {
                    panic!("season {season}: no open event the team can field with {}", c.money);
                };
                if price > 0 {
                    c.buy_car(&cat, vehicle).unwrap();
                }
                if c.team_mate.is_none() && c.can_hire(&cat) {
                    let pool = cat.hireable.iter().filter(|h| c.team_mate_pool.contains(&h.driver_id));
                    let cheapest = pool.map(|h| (h.driver_id, h.signing_fee)).min_by_key(|&(id, fee)| (fee, id));
                    if let Some((driver, fee)) = cheapest.filter(|&(_, fee)| fee <= c.money / 2) {
                        c.hire_driver(&cat, driver).unwrap();
                        trail.push(format!("hired {driver} for {fee}"));
                    }
                }
                let order: Vec<Entrant> = if c.team_mate.is_some() { vec![P, T, ai(1)] } else { vec![P, ai(1)] };
                let races = vec![result(&order); event.num_competitions as usize];
                let before = c.money;
                let p = apply_event(&cat, &mut c, event.id, &races, &plain()).unwrap();
                assert_eq!(p.position, Some(0), "event {}", event.id);
                assert_eq!(c.money, before + p.money(), "event {}: the bank adds the payout", event.id);
                if let Some(tm) = &c.team_mate {
                    assert_eq!(
                        p.team_mate_prize,
                        rules::teammate_share(rules::prize(event, 1), tm.winnings_percentage),
                        "event {}",
                        event.id
                    );
                    shares += 1;
                }
                trail.push(format!("event {} car {vehicle} (-{price}) +{} -> {}", event.id, p.money(), c.money));
            }
            assert_eq!(c.season_state(), SeasonState::LeMansPending);
            let lemans = cat.event(13).unwrap();
            match car_for(&c, lemans) {
                Some((vehicle, price)) => {
                    if price > 0 {
                        c.buy_car(&cat, vehicle).unwrap();
                    }
                    let order: Vec<Entrant> = if c.team_mate.is_some() { vec![P, T, ai(1)] } else { vec![P, ai(1)] };
                    let races = vec![result(&order); lemans.num_competitions.max(1) as usize];
                    let before = c.money;
                    // Routine B ranks by class: one class for the whole field.
                    let p = apply_event_in_classes(&cat, &mut c, 13, &races, &plain(), &|_| Some(1)).unwrap();
                    assert_eq!(p.position, Some(0), "Le Mans");
                    assert_eq!(c.money, before + p.money(), "Le Mans: the bank adds the payout");
                    assert!(!c.reputation_pots.contains_key(&13), "routine B keeps the pot");
                    if let Some(tm) = &c.team_mate {
                        assert_eq!(
                            p.team_mate_prize,
                            rules::teammate_share(rules::prize(lemans, 1), tm.winnings_percentage)
                        );
                        lemans_with_mate = true;
                    }
                    trail.push(format!("le mans car {vehicle} (-{price}) +{} -> {}", p.money(), c.money));
                }
                None => {
                    c.refuse_lemans();
                    trail.push(format!("le mans refused: no car within {}", c.money));
                }
            }
            eprintln!("season {season}: opening {opening}; {}", trail.join("; "));
            assert_eq!(c.season_state(), SeasonState::Ended);
            assert!(c.end_season(&cat));
            if lemans_with_mate {
                break;
            }
        }
        assert!(shares > 0, "a team mate was never hired");
        assert!(lemans_with_mate, "Le Mans was never driven with a team mate");
    }

    /// The head-to-heads F520 made raceable pay as the original (0x6788D0,
    /// 0x674810): `prize_money_for_first` on every win, nothing on a loss,
    /// no reputation, and the car unlock only in the International region.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn head_to_heads_73_75_77_pay_their_prize_and_78_unlocks_every_car() {
        let cat = catalogue();
        let win = [result(&[P, ai(1)])];
        let lost = [result(&[ai(1), P])];
        for (id, prize) in [(73, 1_000_000), (75, 500_000), (77, 2_500_000)] {
            let event = cat.event(id).unwrap();
            assert!(event.head_to_head);
            assert_eq!(event.prize_money_for_first, prize, "{id}");
            let mut c = founded();
            let p = apply_event(&cat, &mut c, id, &lost, &plain()).unwrap();
            assert_eq!((p.prize, p.position), (0, None), "{id} lost");
            let p = apply_event(&cat, &mut c, id, &win, &plain()).unwrap();
            assert_eq!((p.prize, p.position, p.reputation()), (prize, Some(0), 0), "{id}");
            assert!(p.unlocked_cars.is_empty() && c.cars.is_empty(), "{id}: no unlock outside International");
            let p = apply_event(&cat, &mut c, id, &win, &plain()).unwrap();
            assert_eq!(p.prize, prize, "{id}: every win pays");
            assert_eq!(c.money, 2 * prize);
        }
        let mut c = founded();
        let p = apply_event(&cat, &mut c, 78, &win, &plain()).unwrap();
        let purchasable = cat.vehicles.values().filter(|v| v.purchasable).count();
        assert_eq!(p.unlocked_cars.len(), purchasable);
        assert!(c.game_completed);
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn a_rookie_career_runs_on_the_shipped_data() {
        let cat = catalogue();
        let mut c = Career::new();
        // Arc 1: US rookie driver offers until the team is founded.
        let offers: Vec<i32> = cat
            .driver_offers
            .values()
            .filter(|o| o.tier_id == 21)
            .map(|o| o.id)
            .collect();
        for id in offers.iter().cycle().take(40) {
            apply_driver_offer(&cat, &mut c, *id, true, &[result(&[P])], &plain()).unwrap();
            if c.team_founded {
                break;
            }
        }
        assert!(c.team_founded);
        assert_eq!(c.cars[0].vehicle_id, 43);
        // The open own-team events are the three rookie tiers'.
        let open: Vec<i32> = cat
            .events
            .keys()
            .copied()
            .filter(|&e| c.event_open(&cat, e))
            .collect();
        assert!(open.contains(&7) && open.contains(&18) && open.contains(&38));
        assert!(!open.contains(&69), "head-to-head needs the tier won");
        assert!(!open.contains(&8), "Europe pro needs 80,000");
        let field: Vec<Entrant> = std::iter::once(Entrant::Player).chain((1..12).map(ai)).collect();
        let win = vec![result(&field); 2];
        let p = apply_event(&cat, &mut c, 7, &win, &plain()).unwrap();
        assert_eq!(p.prize, 30000);
        assert_eq!(p.reputation(), 20000);
        assert_eq!(p.new_sponsor_offers.len(), 3);
        let text = save::write(&c).unwrap();
        assert_eq!(save::read(&text).unwrap(), c);
    }
}
