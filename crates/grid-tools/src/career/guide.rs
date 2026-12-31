//! The guide's voice in the menus: which line a page speaks
//! (docs/CAREER_GUIDE_SPEECH.md, backlog row 747). The lines and their
//! limits are data: the speech states of `system/states.bin` name messages
//! of `audio/eventSpeech.bin` ([`crate::speech::Manager::post`] plays them).
use super::data::{Catalogue, OfferObjective, Region};
use super::state::{Career, Payout};
use grid_formats::binxml;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// What the guide remembers between pages; part of the career save.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    /// Times each message was played: the original saves every count
    /// (0x437B50, read back by 0x437C60) [V].
    pub played: BTreeMap<String, u16>,
    /// `speech_last_money_milestone`: the highest balance so far, in the
    /// player's currency [V 0x53E850].
    pub balance: i64,
    /// `speech_biggest_event_win` [V 0x530B50].
    pub biggest_win: i64,
    /// Ranks (id) and regions (id) whose head-to-head hint was given
    /// (`speech_podium_rank_%01d_tier_%01d`) [V 0x529090].
    pub hints: BTreeSet<(i32, i32)>,
    /// The last three events, newest last: on the podium or not (race
    /// history +0x1D8) [V 0x60A960; a retired event counts as off it].
    pub podiums: Vec<bool>,
    /// Own events entered (profile +0xC8, 0x5E94A0) [V].
    pub own_events: u32,
}

impl Memory {
    /// Records a finished (0-based place) or retired (`None`) event.
    pub fn finished(&mut self, place: Option<usize>) {
        self.podiums.push(place.is_some_and(|p| p < 3));
        let old = self.podiums.len().saturating_sub(3);
        self.podiums.drain(..old);
    }
}

/// One speech state of `states.bin`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// The element name: the state's class.
    pub class: String,
    attributes: BTreeMap<String, String>,
    /// `Milestones/milestone` (value, speech), in file order.
    milestones: Vec<(i64, String)>,
}

impl State {
    fn text(&self, key: &str) -> &str {
        self.attributes.get(key).map_or("", String::as_str)
    }
    fn number<T: std::str::FromStr>(&self, key: &str) -> Option<T> {
        self.text(key).trim().parse().ok()
    }
    /// The page waits until the line has ended (`StateBlockingSpeechTrigger`) [V].
    pub fn blocking(&self) -> bool {
        self.class == "StateBlockingSpeechTrigger"
    }
    /// The voice stops when the page is left [V 0x57EF30].
    pub fn stops_on_exit(&self) -> bool {
        self.text("stopOnExit") == "true"
    }
}

/// What the page that opens knows and the career does not.
#[derive(Clone, Copy, Debug, Default)]
pub struct Moment<'a> {
    /// `currency.name_string_id` of the profile's nationality and its rate.
    pub currency: Option<(&'a str, f32)>,
    /// The Race Events page's tier.
    pub tier: Option<i32>,
    /// The Select Car page's event.
    pub event: Option<i32>,
    /// The rank ids of the team mate before and after hiring.
    pub mates: Option<(Option<i32>, i32)>,
    /// The Rewards pages' event.
    pub reward: Option<Reward<'a>>,
    /// The bracket's round is over: the player won it.
    pub bracket: Option<bool>,
}

/// The event behind the Rewards pages.
#[derive(Clone, Copy, Debug)]
pub struct Reward<'a> {
    pub payout: &'a Payout,
    /// The own-team event.
    pub event: Option<i32>,
    /// The driver offer's objective, and whether it was met.
    pub offer: Option<(OfferObjective, bool)>,
    /// The player's place was the first.
    pub first: bool,
    /// Sponsor objectives met, the team mate's included.
    pub sponsors_met: u32,
    /// The event's reputation gave a licence.
    pub licence: bool,
}

/// The speech states by id.
#[derive(Clone, Debug, Default)]
pub struct Guide(BTreeMap<String, State>);

impl Guide {
    pub fn load(root: &Path) -> Result<Self, String> {
        let path = root.join("system/states.bin");
        let bytes = grid_formats::game_fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&bytes)
    }
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let doc = binxml::read(bytes).map_err(|e| format!("states: {e:?}"))?;
        let mut states = BTreeMap::new();
        for e in &doc.elements {
            // The speech classes by name; `IBNonQueueingSpeech` is a button.
            if !(e.name.starts_with("State") && e.name.contains("Speech")) {
                continue;
            }
            let attributes: BTreeMap<String, String> =
                e.attributes.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            let Some(id) = attributes.get("id").cloned() else { continue };
            let mut milestones = Vec::new();
            for list in e.children.clone().filter(|&c| doc.elements[c].name == "Milestones") {
                for m in doc.elements[list].children.clone() {
                    let get = |key: &str| doc.elements[m].attributes.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
                    if let (Some(value), Some(speech)) =
                        (get("value").and_then(|v| v.trim().parse().ok()), get("speech"))
                    {
                        milestones.push((value, speech.to_string()));
                    }
                }
            }
            states.insert(id, State { class: e.name.to_string(), attributes, milestones });
        }
        Ok(Self(states))
    }
    pub fn state(&self, id: &str) -> Option<&State> {
        self.0.get(id)
    }
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// The message the state `id` posts when its page opens; `None`: it says
    /// nothing. Updates what the guide remembers, as the original does on
    /// entering the state.
    pub fn line(&self, id: &str, cat: &Catalogue, career: &mut Career, moment: &Moment) -> Option<String> {
        let s = self.state(id)?;
        let speech = || Some(s.text("speech").to_string());
        let alternative = || Some(s.text("alternative_speech").to_string());
        let line = match s.class.as_str() {
            "StateSpeechTrigger" | "StateBlockingSpeechTrigger" | "StateSpeechDescribeLivery" => speech(),
            // 0x5863C0, 0x57EF60.
            "StateSpeechMainMenuWelcome" => {
                if !career.first_race_done {
                    None
                } else if career.team_name.is_empty() {
                    alternative()
                } else {
                    speech()
                }
            }
            // 0x58E0C0.
            "StateCurrencySpeechTrigger" => {
                moment.currency.map(|(name, _)| format!("{}{name}", s.text("speech")))
            }
            // 0x58E1B0.
            "StateSeasonSpeechTrigger" => Some(match career.season_number {
                n if n < 6 => format!("{}{n}", s.text("speech")),
                _ => format!("{}Other", s.text("speech")),
            }),
            // 0x586560: the sponsor hint goes first.
            "StateSpeechCareerMenu" => {
                let every = s.number::<u32>("triggerEvery").unwrap_or(0).max(1);
                let entered = career.guide.own_events;
                if career.has_empty_sponsor_slot() {
                    alternative()
                } else if career.overall_rank(cat) > 0 && entered > 0 && entered.is_multiple_of(every) {
                    speech()
                } else {
                    None
                }
            }
            // 0x508060; the levels are 1-based in the data (0x508010).
            "StatePreEventOptionsSpeech" => {
                let level = career.race_options.star_level as i32 + 1;
                let all = |podium: bool| career.guide.podiums.len() == 3 && career.guide.podiums.iter().all(|&p| p == podium);
                if all(true) && level < s.number("maximumSuggestedDifficulty").unwrap_or(5) {
                    speech()
                } else if all(false) && level > s.number("minimumSuggestedDifficulty").unwrap_or(1) {
                    alternative()
                } else {
                    None
                }
            }
            // 0x5240D0. [I] The compared driver value (+0x18) is the rank.
            "StateNewDriverSpeechTrigger" => match moment.mates? {
                (None, _) => Some(s.text("firstTimeSpeech").to_string()),
                (Some(old), new) if old <= new => alternative(),
                _ => speech(),
            },
            // 0x529090.
            "StateCareerPodiumSpeech" => {
                let tier = cat.tier(moment.tier?)?;
                let key = (tier.rank_id, tier.region.id());
                (career.tier_near_head_to_head(cat, tier.id) && career.guide.hints.insert(key)).then(speech).flatten()
            }
            // 0x521730.
            "StateReputationScreenSpeech" => {
                let r = moment.reward?;
                let below: f32 = s.number("triggerWhenBelow").unwrap_or(0.);
                let share = r.event.and_then(|e| career.reputation_share(cat, e)).unwrap_or(1.);
                // The flag `presented_first_garage` [I: the first race is behind].
                (share < below && !r.licence && career.first_race_done).then(speech).flatten()
            }
            "StateLicenseSpeechTrigger" => self.near_licence(s, cat, career, moment.reward?),
            "StateTriggerRewardsBankAccountSpeech" => self.bank(s, cat, career, moment),
            // 0x5567D0.
            "StateVehicleSelectSpeech" => {
                let event = cat.event(moment.event?)?;
                let owned = event.vehicles.iter().any(|v| career.cars.iter().any(|c| c.vehicle_id == *v));
                (!owned).then(speech).flatten()
            }
            // 0x57EF80 [I]: the last one is the International head-to-head.
            "StateVehicleUnlockSpeechTrigger" => {
                if career.game_completed { alternative() } else { speech() }
            }
            // 0x513EA0.
            "StateSpeechKnockoutTreeTrigger" => {
                if moment.bracket? { speech() } else { alternative() }
            }
            "StateDriverLeaderboardSpeech" => career.leaderboards.driver_speech().map(str::to_string),
            "StateTeamLeaderboardSpeech" => career.leaderboards.team_speech().map(str::to_string),
            _ => None,
        };
        line.filter(|l| !l.is_empty() && l != "UNUSED")
    }

    /// 0x5217C0: close to the region's next licence, else the first place of
    /// the Driver Rankings.
    fn near_licence(&self, s: &State, cat: &Catalogue, career: &mut Career, r: Reward) -> Option<String> {
        let region = r.payout.region?;
        // [I] A knockout gives no word about the licence.
        let bracket = r.event.and_then(|e| cat.event(e)).is_some_and(|e| super::knockout::is_knockout(e.competition_format_id));
        if !bracket && !matches!(region, Region::International | Region::LeMans) {
            let next = career.rank(cat, region) + 1;
            if next < 3
                && let Some(rank) = cat.ranks.get(next)
            {
                let share = career.reputation[region as usize] as f32 / rank.reputation_to_unlock.max(1) as f32;
                if s.number::<f32>("encourageWhenAboveFraction").unwrap_or(1.) <= share {
                    return Some(format!("near_{}_{}", region.key(), ["rookie", "pro", "expert"][next]));
                }
            }
        }
        let boards = &mut career.leaderboards;
        if boards.player_place() == Some(0) && boards.best_driver.is_some_and(|b| b != 0) {
            boards.best_driver = Some(0);
            return Some("Leaderboard_Driver_Top".into());
        }
        None
    }

    /// Not the original's: what the guide says on the way back from a retired own event, where it
    /// is silent there. `None` unless extra content is on (docs/EXTRA_SPEECH.md).
    pub fn extra_after_event(&self, career: &Career, moment: &Moment) -> Option<&'static str> {
        crate::extra_content::cut_content().then(|| Self::after_retirement(career, moment)).flatten()
    }

    fn after_retirement(career: &Career, moment: &Moment) -> Option<&'static str> {
        let retired = moment.reward.is_some_and(|r| r.event.is_some() && r.payout.position.is_none());
        retired.then(|| crate::speech::extra::RETIRED[usize::from(career.race_options.star_level > 0)])
    }

    /// 0x542E70.
    fn bank(&self, s: &State, cat: &Catalogue, career: &mut Career, moment: &Moment) -> Option<String> {
        let r = moment.reward?;
        let won = r.first && r.offer.is_none_or(|(_, met)| met);
        // [I] The two test objectives (the flags +0x1D and +0x1E by the
        // in-memory kinds 5 and 6): alone on the track.
        let alone = matches!(r.offer, Some((OfferObjective::TimeTrial | OfferObjective::SpeedTest, _)));
        let suffix = if won && alone { s.text("onlyCompetitorSuffix") } else { "" };
        if career.team_founded && career.team_name.is_empty() {
            return Some(s.text("startingTeam").to_string());
        }
        // 0x53E850: the highest milestone at or below the balance.
        let rate = moment.currency.map_or(1., |(_, rate)| rate);
        let balance = (career.money as f64 * f64::from(rate) + 0.5) as i64;
        if balance > career.guide.balance {
            let before = std::mem::replace(&mut career.guide.balance, balance);
            if let Some((value, speech)) = s.milestones.iter().rev().find(|(v, _)| *v <= balance)
                && before < *value
            {
                return Some(speech.clone());
            }
        }
        // 0x530B50: kept without a team as well, spoken only with one.
        let paid = r.payout.money();
        if won && paid > career.guide.biggest_win {
            career.guide.biggest_win = paid;
            if career.team_founded {
                return Some(format!("{}{suffix}", s.text("biggestWinEver")));
            }
        }
        if r.offer.is_none() && r.sponsors_met == 0 && career.sponsors_are_weak(cat) {
            return Some(s.text("lowRankedSponsors").to_string());
        }
        won.then(|| format!("{}{suffix}", s.text("genericWin")))
    }
}

impl Career {
    /// 0x586640: more sponsors signed than placed, with a slot free.
    pub fn has_empty_sponsor_slot(&self) -> bool {
        let placed = usize::from(self.major_sponsor.is_some()) + self.minor_sponsors.iter().flatten().count();
        self.sponsor_offers.len() > placed && placed <= self.minor_sponsors.len()
    }

    /// 0x4E77A0: a tier of six events (the head-to-head apart [I]) with at
    /// least four of them won.
    fn tier_near_head_to_head(&self, cat: &Catalogue, tier: i32) -> bool {
        let events: Vec<i32> = cat.events.values().filter(|e| e.tier_id == tier && !e.head_to_head).map(|e| e.id).collect();
        events.len() == 6 && events.iter().filter(|e| self.event_results.get(e) == Some(&0)).count() >= 4
    }

    /// 0x4CA6D0: what is left of an event's reputation pot, 0 to 1.
    fn reputation_share(&self, cat: &Catalogue, event: i32) -> Option<f32> {
        let e = cat.event(event).filter(|e| !e.head_to_head)?;
        let left = *self.reputation_pots.get(&event).unwrap_or(&e.reputation_pot);
        Some(if left <= 0 { 0. } else { (left as f32 / e.reputation_pot.max(1) as f32).min(1.) })
    }

    /// 0x521CE0: every sponsor on the car is of a rank below the career's,
    /// and one of the career's rank is waiting. [I] Without one on the car
    /// the first part holds.
    fn sponsors_are_weak(&self, cat: &Catalogue) -> bool {
        let rank = self.overall_rank(cat) as i32;
        let of = |offer: i32| {
            let event = cat.event(cat.sponsor_offer(offer)?.event_id)?;
            Some(cat.tier(event.tier_id)?.rank_id - 1)
        };
        let placed = self.major_sponsor.iter().chain(self.minor_sponsors.iter().flatten());
        placed.copied().filter_map(of).all(|r| r < rank)
            && self.available_sponsors(cat).into_iter().any(|o| of(o) == Some(rank))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech::{Line, Manager, Params, Rules};

    fn root() -> std::path::PathBuf {
        std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT").into()
    }

    #[test]
    fn three_events_decide_the_difficulty_hint() {
        let mut m = Memory::default();
        for place in [None, Some(0), Some(2), Some(1)] {
            m.finished(place);
        }
        assert_eq!(m.podiums, [true; 3]);
        m.finished(Some(3));
        assert_eq!(m.podiums, [true, true, false]);
    }

    /// Extra content is off in the tests: a retirement stays silent, as in the original. The
    /// line itself depends on the event's result and on whether an easier level is left.
    #[test]
    fn a_retired_event_has_an_extra_line_only_with_extra_content() {
        let mut career = Career::new();
        let (retired, finished) = (Payout::default(), Payout { position: Some(0), ..Default::default() });
        let moment = |payout, event| Moment {
            reward: Some(Reward { payout, event, offer: None, first: false, sponsors_met: 0, licence: false }),
            ..Default::default()
        };
        assert_eq!(Guide::default().extra_after_event(&career, &moment(&retired, Some(1))), None);
        for (level, line) in [(0, "End_Event_Retired_Easy"), (2, "extra_End_Event_Retired_Hard")] {
            career.race_options.star_level = level;
            assert_eq!(Guide::after_retirement(&career, &moment(&retired, Some(1))), Some(line));
            // Finished, a driver offer, or no event at all.
            assert_eq!(Guide::after_retirement(&career, &moment(&finished, Some(1))), None);
            assert_eq!(Guide::after_retirement(&career, &moment(&retired, None)), None);
            assert_eq!(Guide::after_retirement(&career, &Moment::default()), None);
        }
    }

    /// Every rule against the shipped states, messages and sounds.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_guide_speaks_the_shipped_lines() {
        let (guide, cat) = (Guide::load(&root()).unwrap(), Catalogue::load(&root()).unwrap());
        let rules = std::sync::Arc::new(Rules::load(&root()).unwrap());
        let mut c = Career::new();
        let none = Moment::default();
        let pounds = Moment { currency: Some(("pounds_sterling", 1.)), ..none };
        assert_eq!(guide.ids().count(), 33);
        assert!(guide.state("speech_intro_driver_offers").unwrap().blocking());
        assert!(guide.state("speech_knockout_tree").unwrap().stops_on_exit());
        let mut spoken = BTreeSet::new();
        let mut say = |id: &str, c: &mut Career, m: &Moment| {
            let line = guide.line(id, &cat, c, m);
            if let Some(line) = &line {
                assert!(rules.message(line).is_some(), "{id}: {line} is no message");
                spoken.insert(line.clone());
            }
            line.unwrap_or_default()
        };

        // The plain ones.
        for id in guide.ids() {
            if ["StateSpeechTrigger", "StateBlockingSpeechTrigger"].contains(&guide.state(id).unwrap().class.as_str()) {
                assert_ne!(say(id, &mut c, &none), "", "{id}");
            }
        }
        // The main menu and the first garage.
        assert_eq!(say("trigger_speech_enter_main_menu", &mut c, &none), "");
        c.first_race_done = true;
        assert_eq!(say("trigger_speech_enter_main_menu", &mut c, &none), "MainMenu_Welcome");
        assert_eq!(say("trigger_after_first_race_speech", &mut c, &pounds), "FirstObjective_pounds_sterling");
        c.team_founded = true;
        c.team_name = "Team".into();
        assert_eq!(say("trigger_speech_enter_main_menu", &mut c, &none), "MainMenu_Welcome_With_Team");

        // GRID World's menu: every fifth own event above rookie, a free sponsor slot first.
        c.guide.own_events = 5;
        assert_eq!(say("speech_career_menu", &mut c, &none), "");
        c.reputation[0] = cat.ranks[1].reputation_to_unlock;
        assert_eq!(say("speech_career_menu", &mut c, &none), "Driver_Offers_Reminder");
        c.guide.own_events = 6;
        assert_eq!(say("speech_career_menu", &mut c, &none), "");
        c.sponsor_offers = vec![1];
        assert_eq!(say("speech_career_menu", &mut c, &none), "Available_Sponsors_Empty_Slots");
        c.sponsor_offers.clear();

        // Race Options.
        c.guide.podiums = vec![true; 3];
        c.race_options.star_level = 1;
        assert_eq!(say("speech_event_options_guidance", &mut c, &none), "Event_Options_Too_Easy");
        c.race_options.star_level = 4;
        assert_eq!(say("speech_event_options_guidance", &mut c, &none), "");
        c.guide.podiums = vec![false; 3];
        assert_eq!(say("speech_event_options_guidance", &mut c, &none), "Event_Options_Too_Hard");
        c.race_options.star_level = 0;
        assert_eq!(say("speech_event_options_guidance", &mut c, &none), "");

        // Team mates, seasons, the bracket.
        let mates = |old, new| Moment { mates: Some((old, new)), ..none };
        assert_eq!(say("speech_new_driver_hired", &mut c, &mates(None, 1)), "Team_Mate_First");
        assert_eq!(say("speech_new_driver_hired", &mut c, &mates(Some(1), 2)), "Team_Mate_Better");
        assert_eq!(say("speech_new_driver_hired", &mut c, &mates(Some(2), 1)), "Team_Mate_Worse");
        c.season_number = 5;
        assert_eq!(say("speech_new_season", &mut c, &none), "Begin_Season_5");
        c.season_number = 6;
        assert_eq!(say("speech_new_season", &mut c, &none), "Begin_Season_Other");
        for (won, line) in [(true, "Knock_Out_Player_Won"), (false, "Knock_Out_Player_Lost")] {
            assert_eq!(say("speech_knockout_tree", &mut c, &Moment { bracket: Some(won), ..none }), line);
        }

        // Race Events: once per tier, after four of its six events.
        let tier = Moment { tier: Some(1), ..none };
        let events: Vec<i32> = cat.events.values().filter(|e| e.tier_id == 1 && !e.head_to_head).map(|e| e.id).collect();
        assert_eq!(events.len(), 6);
        c.event_results.extend(events[..3].iter().map(|&e| (e, 0)));
        assert_eq!(say("speech_suggest_head_2_head", &mut c, &tier), "");
        c.event_results.insert(events[3], 0);
        assert_eq!(say("speech_suggest_head_2_head", &mut c, &tier), "Suggest_Head_to_Head");
        assert_eq!(say("speech_suggest_head_2_head", &mut c, &tier), "");

        // Select Car.
        let event = Moment { event: Some(events[0]), ..none };
        assert_eq!(say("speech_no_owned_vehicles", &mut c, &event), "No_Vehicle_For_Event");

        // Rewards: the licence, the pot, the bank account.
        let payout = Payout { region: Some(Region::Europe), prize: 5000, ..Payout::default() };
        let base = Reward { payout: &payout, event: Some(events[0]), offer: None, first: true, sponsors_met: 1, licence: false };
        let reward = |r| Moment { reward: Some(r), ..pounds };
        c.reputation[0] = cat.ranks[1].reputation_to_unlock - 1;
        assert_eq!(say("speech_license_unlocks", &mut c, &reward(base)), "near_europe_pro");
        c.reputation[0] = 0;
        assert_eq!(say("speech_license_unlocks", &mut c, &reward(base)), "");
        assert_eq!(say("speech_little_rep_remains", &mut c, &reward(base)), "");
        c.reputation_pots.insert(events[0], 1);
        assert_eq!(say("speech_little_rep_remains", &mut c, &reward(base)), "End_Event_No_Rep_Remains");
        assert_eq!(say("speech_little_rep_remains", &mut c, &reward(Reward { licence: true, ..base })), "");
        c.money = 99_000;
        assert_eq!(say("speech_bank_account_reward", &mut c, &reward(base)), "End_Event_Win_Money");
        assert_eq!(say("speech_bank_account_reward", &mut c, &reward(base)), "End_Event_Win");
        c.money = 260_000;
        assert_eq!(say("speech_bank_account_reward", &mut c, &reward(base)), "End_Event_Earn_250k");
        let lost = Reward { first: false, ..base };
        assert_eq!(say("speech_bank_account_reward", &mut c, &reward(lost)), "");
        let test = Reward { event: None, offer: Some((OfferObjective::TimeTrial, true)), ..base };
        assert_eq!(say("speech_bank_account_reward", &mut c, &reward(test)), "End_Event_Win_No_Competition");
        // A better sponsor waits while nothing on the car paid.
        let first = cat.events.values().find(|e| e.tier_id == 1 && !e.sponsor_offers.is_empty()).unwrap();
        c.sponsor_offers = vec![first.sponsor_offers[0].id];
        let unpaid = Reward { sponsors_met: 0, ..lost };
        assert_eq!(say("speech_bank_account_reward", &mut c, &reward(unpaid)), "End_Event_Weak_Sponsors");
        c.team_name.clear();
        assert_eq!(say("speech_bank_account_reward", &mut c, &reward(base)), "Starting_Team_choose_name");

        // Each spoken line has its sounds.
        for line in &spoken {
            let speech = &rules.bank.speeches[rules.messages[rules.message(line).unwrap()].speech.unwrap()];
            for file in speech.long.iter().chain(&speech.variations) {
                let sound = Line { message: String::new(), folder: speech.folder.clone(), file: file.clone(), pa: false };
                assert!(sound.path(&root(), "en").is_file(), "{line}: {file}");
            }
        }
    }

    /// The front end's manager: the player's name, then the line; an introduction only once,
    /// also after the counts went through the save.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn a_posted_line_plays_after_the_name_and_an_introduction_once() {
        let rules = std::sync::Arc::new(Rules::load(&root()).unwrap());
        let run = |m: &mut Manager| {
            let mut played = Vec::new();
            for _ in 0..120 {
                let out = m.frame(1. / 60., &Params::default(), false, false, &|l| l.path(&root(), "en").is_file());
                played.extend(out.play.map(|l| format!("{}/{}", l.folder, l.file)));
            }
            assert!(!m.busy());
            played
        };
        let mut m = Manager::new(rules.clone(), 1);
        m.set_guide_player_name(Some("M_46"));
        assert!(!m.post("Reward_Head_To_Head_Won_Final"), "the data names a message it does not have");
        assert!(m.post("FirstObjective_yen"));
        assert!(m.busy());
        let played = run(&mut m);
        assert_eq!(played[0], "Names_Player/man/Man_Hello_M_46");
        assert!(played.len() == 2 && played[1].starts_with("00_garage/"), "{played:?}");
        assert!(!m.post("FirstObjective_yen"));

        let mut c = Career::new();
        c.guide.played = m.totals().map(|(name, n)| (name.to_string(), n)).collect();
        c.guide.finished(Some(0));
        c.guide.hints.insert((1, 2));
        c.guide.balance = 7;
        c.guide.own_events = 3;
        c.leaderboards.best_team = Some(4);
        let c = super::super::save::read(&super::super::save::write(&c).unwrap()).unwrap();
        assert_eq!((c.guide.podiums.as_slice(), c.guide.own_events, c.leaderboards.best_team), (&[true][..], 3, Some(4)));
        let mut again = Manager::new(rules, 2);
        c.guide.played.iter().for_each(|(name, n)| again.set_total(name, *n));
        assert!(!again.post("FirstObjective_yen"));
        assert!(again.post("MainMenu_Welcome"));
        again.silence();
        assert_eq!(run(&mut again), Vec::<String>::new());
    }
}
