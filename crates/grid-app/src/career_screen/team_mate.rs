//! The Team Mate page (`ScreenTeamMates`, 0x54ECA0; docs/CAREER_SCREEN.md
//! "Team mate and sponsors"): the mate of today with his chart, the search
//! with its three filters, its three results and the question before a hire.
//! Without a mate the page opens on three applicants [D].
use super::*;
use crate::garage_menu::pages::{Pressed, TEAM_MATES as GLYPH, View};
use grid_tools::career::team_mates::{Chart, SHARES, Search, Temper, share_range};

/// The page's items in the order of its choices.
const ITEMS: [&str; 7] = ["pill_current", "pill_result_1", "pill_result_2", "pill_result_3", "fee", "region", "winnings"];
const RESULT: usize = 1;
const FILTER: usize = 4;
const REGIONS_TO_SEARCH: [Option<Region>; 4] = [Some(Region::Europe), Some(Region::UnitedStates), Some(Region::Japan), None];

/// What the page shows of a driver besides his name and terms.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct MateCard {
    /// `favourite_discipline_id`.
    discipline: i32,
    chart: Chart,
}

pub(super) fn cards(db: &grid_formats::database::Database) -> BTreeMap<i32, MateCard> {
    let (Some(drivers), Some(ai)) = (db.table("driver"), db.table("ai_driver")) else { return BTreeMap::new() };
    let tempers: BTreeMap<i32, Temper> = ai.rows()
        .filter_map(|r| Some((r.int("id")?, Temper {
            aggression: r.float("Aggression")?,
            speed_in: r.float("Speed_In")?,
            speed_out: r.float("Speed_Out")?,
            reaction: r.float("Reaction")?,
            variance: r.float("Variance")?,
            mistakes: r.float("Mistakes")?,
        })))
        .collect();
    drivers.rows()
        .filter(|d| d.int("can_be_hired") == Some(1))
        .filter_map(|d| {
            let id = d.int("id")?;
            Some((id, MateCard {
                discipline: d.int("favourite_discipline_id")?,
                chart: Chart::new(id, d.float("skill")?, tempers.get(&d.int("ai_driver_id")?)?),
            }))
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Current,
    Search,
    Results,
}

/// Where the page is.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Desk {
    pub(super) step: Step,
    /// The applicants of a team without a mate, or the driver chosen in the
    /// rankings: no step to go back to.
    first: bool,
    pub(super) results: Vec<i32>,
    /// The glyph's event that leads here.
    event: String,
    /// The hint's button is down: the mate of today beside the results.
    pub(super) comparing: bool,
    /// It was a press on the hint, which nobody holds.
    latched: bool,
}

/// The filters the page opens with, each on its first choice.
pub(super) fn first_search() -> Search {
    Search { fee: Some(0), region: REGIONS_TO_SEARCH[0], share: Some(0) }
}

impl Screen {
    /// Where the page is; it opens on the mate, or on the first applicants.
    pub(super) fn desk(&self) -> Desk {
        if let Some(desk) = &self.mate_desk {
            return desk.clone();
        }
        let first = self.career.team_mate.is_none();
        let results = match first && self.career.can_hire(&self.cat) {
            true => self.found(&Search::default()),
            false => Vec::new(),
        };
        Desk {
            step: if first { Step::Results } else { Step::Current },
            first,
            results,
            event: if first { "first_enter" } else { "enter" }.to_owned(),
            comparing: false,
            latched: false,
        }
    }

    fn found(&self, search: &Search) -> Vec<i32> {
        self.career.team_mate_search(&self.cat, search).iter().map(|h| h.driver_id).collect()
    }

    fn go_to(&mut self, step: Step, event: &str) {
        self.mate_desk = Some(Desk { step, event: event.to_owned(), first: false, comparing: false, latched: false, ..self.desk() });
        self.cursor = 0;
    }

    /// The page opens on one driver, chosen in the Driver Rankings [D].
    pub(super) fn show_applicant(&mut self, driver: i32) {
        self.mate_desk = Some(Desk {
            step: Step::Results,
            first: true,
            results: vec![driver],
            event: "first_enter".to_owned(),
            comparing: false,
            latched: false,
        });
        self.cursor = 0;
    }

    /// Fire and Replace: on to the filters.
    pub(super) fn open_search(&mut self) {
        self.go_to(Step::Search, "search");
    }

    /// Search: on to who was found.
    pub(super) fn run_search(&mut self) {
        let results = self.found(&self.mate_search);
        if results.is_empty() {
            self.message = self.text("team_mate_search_none_found_subtitle", "No drivers met your search criteria.");
            return;
        }
        self.go_to(Step::Results, "results");
        self.mate_desk.as_mut().expect("set by go_to").results = results;
    }

    /// Back within the page; false where it leads out of it.
    pub(super) fn step_back(&mut self) -> bool {
        let desk = self.desk();
        match desk.step {
            Step::Search => self.go_to(Step::Current, "search_cancel"),
            Step::Results if !desk.first => self.go_to(Step::Search, "search"),
            _ => return false,
        }
        true
    }

    /// The hired driver's pill goes up to the mate's place.
    pub(super) fn mate_hired(&mut self, driver: i32) {
        let desk = self.desk();
        let at = desk.results.iter().position(|id| *id == driver);
        let event = match at {
            Some(at) => format!("{}select_{}", if desk.first { "first_" } else { "" }, at + 1),
            None => "enter".to_owned(),
        };
        self.go_to(Step::Current, &event);
    }

    /// Hires a driver of the pool; what he costs may be missing.
    pub(super) fn hire_mate(&mut self, driver: i32) -> Result<(), String> {
        let short = self.cat.hireable.iter().any(|h| h.driver_id == driver && h.signing_fee > self.career.money);
        self.message.clear();
        self.mate_desk = Some(self.desk());
        if short {
            self.message = self.text(
                "team_mate_hire_insufficient_funds_subtitle",
                "You do not have enough money to hire the selected teammate",
            );
            self.cursor = self.result_place(driver);
            self.page = Page::TeamMate;
            return Ok(());
        }
        let before = self.career.team_mate.as_ref().map(|t| t.driver_id);
        self.career.hire_driver(&self.cat, driver)?;
        self.save()?;
        if crate::achievements::career::better_mate(&self.cat, before, Some(driver)) {
            self.earn(&[crate::achievements::Achievement::HireAndFire]);
        }
        log_line!("drive_career version=1 event=hired driver={driver} money={}", self.career.money);
        self.mate_hired(driver);
        self.page = if self.on_way_in { self.landing(Page::Home) } else { Page::TeamMate };
        Ok(())
    }

    /// While the hint's button is held the mate of today stands beside the
    /// results; a press on the hint itself turns it over (AUTHORED).
    pub(super) fn compare(&mut self, actions: &crate::input::Actions, pressed: bool) {
        if self.mate_desk.is_none() {
            self.mate_desk = Some(self.desk());
        }
        let held = actions.down(crate::input::Action::MenuButton4);
        if let Some(desk) = self.mate_desk.as_mut().filter(|desk| !desk.first && desk.step == Step::Results) {
            desk.comparing = if held { true } else if pressed { !desk.comparing } else { desk.comparing && desk.latched };
            desk.latched = !held && (pressed || desk.latched) && desk.comparing;
        }
    }

    /// The place of a result, for the cursor's way back from the question.
    pub(super) fn result_place(&self, driver: i32) -> usize {
        self.desk().results.iter().position(|id| *id == driver).unwrap_or(0)
    }

    /// Steps a filter round its choices.
    pub(super) fn turn_filter(&mut self, action: &Action, back: bool) {
        let turn = |at: usize, choices: usize| (at + if back { choices - 1 } else { 1 }) % choices.max(1);
        let search = &mut self.mate_search;
        match action {
            Action::CycleRegion => {
                let at = REGIONS_TO_SEARCH.iter().position(|r| *r == search.region).unwrap_or(0);
                search.region = REGIONS_TO_SEARCH[turn(at, REGIONS_TO_SEARCH.len())];
            }
            Action::CycleFee => search.fee = Some(turn(search.fee.unwrap_or(0), self.cat.fee_ranges.len())),
            _ => search.share = Some(turn(search.share.unwrap_or(0), SHARES)),
        }
    }

    /// The three filters: the text of each and of its choice.
    fn filters(&self) -> [(String, String, Action); 3] {
        let search = &self.mate_search;
        let fee = search.fee.and_then(|i| self.cat.fee_ranges.get(i)).map_or_else(String::new, |(from, to)| {
            self.text("team_mate_search_fee_combo", "[MIN_FEE] - [MAX_FEE]")
                .replace("[MIN_FEE]", &self.cat.money(*from))
                .replace("[MAX_FEE]", &self.cat.money(*to))
        });
        let region = match search.region {
            Some(Region::Europe) => ("teammate_search_region_europe", "Europe"),
            Some(Region::UnitedStates) => ("teammate_search_region_usa", "USA"),
            Some(Region::Japan) => ("teammate_search_region_japan", "Japan"),
            _ => ("teammate_search_region_any", "Any"),
        };
        let (from, to) = search.share.map_or((0, 100), share_range);
        [
            (self.text("team_mate_search_fee", "Signing On Fee"), fee, Action::CycleFee),
            (self.text("team_mate_search_region", "Region"), self.text(region.0, region.1), Action::CycleRegion),
            (self.text("team_mate_search_winnings_percentage", "% of Winnings"), format!("{from}-{to}%"), Action::CycleShare),
        ]
    }

    /// `$33,000 + 10% of winnings` (0x526220) [D].
    fn terms(&self, h: &grid_tools::career::data::Hireable) -> String {
        format!(
            "{} + {}% {}",
            self.cat.money(h.signing_fee),
            h.winnings_percentage,
            self.text("team_mates_winnings_percentage_description", "of winnings")
        )
    }

    pub(super) fn mate_rows(&self) -> Vec<(String, Action)> {
        if !self.career.can_hire(&self.cat) {
            return Vec::new();
        }
        let desk = self.desk();
        match desk.step {
            Step::Current => vec![(self.text("team_mates_overlay_search_options", "Fire and Replace"), Action::OpenMateSearch)],
            Step::Search => self.filters().into_iter().map(|(name, value, action)| (format!("{name}: {value}"), action)).collect(),
            Step::Results => desk.results.iter()
                .filter_map(|id| self.cat.hireable.iter().find(|h| h.driver_id == *id))
                .map(|h| (format!("{} - {}", self.driver_name(h.driver_id), self.terms(h)), Action::Go(Page::MateHire(h.driver_id))))
                .collect(),
        }
    }

    /// The page as text, where the garage does not show it.
    pub(super) fn mate_info(&self) -> Vec<String> {
        if !self.career.can_hire(&self.cat) {
            return vec![self.text(
                "team_mate_noccess_subtitle",
                "We're not ready to hire a team mate yet. Concentrate on increasing your reputation for now…",
            )];
        }
        match self.career.team_mate.as_ref().and_then(|t| self.cat.hireable.iter().find(|h| h.driver_id == t.driver_id)) {
            Some(h) => vec![format!("{} - {}", self.driver_name(h.driver_id), self.terms(h))],
            None => vec![self.text(
                "team_mates_none_present_info_subtitle",
                "You currently do not have a team mate. Please select one from the list of available applicants",
            )],
        }
    }

    /// The question before a hire (`team_mates_hire_new`) [D].
    pub(super) fn hire_question(&self, driver: i32) -> (String, String) {
        let new = self.driver_name(driver);
        match &self.career.team_mate {
            Some(old) => (
                self.text("team_mate_replace_confirm_title", "Replace team mate"),
                self.text(
                    "team_mate_replace_confirm_subtitle",
                    "Are you sure you want to fire [CURRENTDRIVER] and hire [NEWDRIVER] as your new team mate?",
                )
                .replace("[CURRENTDRIVER]", &self.driver_name(old.driver_id))
                .replace("[NEWDRIVER]", &new),
            ),
            None => (
                self.text("team_mate_hire_confirm_title", "Hire team mate"),
                self.text("team_mate_hire_confirm_subtitle", "Are you sure you want to hire [NEWDRIVER] as your team mate?")
                    .replace("[NEWDRIVER]", &new),
            ),
        }
    }

    /// The button hints of the page in the garage (`overlay` of the state) [D].
    pub(super) fn mate_prompts(&self) -> Vec<Prompt> {
        let back = Prompt::new(Key::Back, self.text("default_buttontext_back", "Back"));
        let desk = self.desk();
        match desk.step {
            Step::Current => vec![back, Prompt::new(Key::Button3, self.text("team_mates_overlay_search_options", "Fire and Replace"))],
            Step::Search => vec![Prompt::new(Key::Select, self.text("team_mates_perform_search", "Search")), back],
            Step::Results => {
                let mut prompts = vec![Prompt::new(Key::Select, self.text("team_mates_overlay_hire", "Hire driver")), back];
                if !desk.first {
                    prompts.push(Prompt::new(Key::Button4, self.text("team_mates_overlay_compare_to_current", "View current team mate")));
                }
                prompts
            }
        }
    }

    /// A press in the garage: the item, or the arrow beside a filter.
    /// Returns whether it acts as Select.
    pub(super) fn mate_pressed(&mut self, pressed: Pressed) -> bool {
        let step = self.desk().step;
        let from = match step {
            Step::Current => 0,
            Step::Results => RESULT,
            Step::Search => FILTER,
        };
        let row = |item: usize| item.checked_sub(from).filter(|row| *row < self.mate_rows().len());
        match pressed {
            Pressed::Choice(item) => {
                let Some(row) = row(item) else { return false };
                let again = self.cursor == row;
                self.cursor = row;
                again && step == Step::Results
            }
            Pressed::Arrow(item, back) => {
                if let Some(row) = row(item).filter(|_| step == Step::Search) {
                    self.cursor = row;
                    let action = self.filters()[row].2.clone();
                    self.turn_filter(&action, back);
                }
                false
            }
            Pressed::Tab(_) => false,
        }
    }

    /// The page in the garage; `None` before the team takes a mate.
    pub(super) fn mate_page(&self) -> Option<View> {
        if !self.career.can_hire(&self.cat) {
            return None;
        }
        let desk = self.desk();
        let mate = self.career.team_mate.as_ref().map(|t| t.driver_id);
        let chosen = match (&self.page, desk.step) {
            (Page::MateHire(driver), _) => RESULT + self.result_place(*driver),
            (_, Step::Results) if !desk.comparing => RESULT + self.cursor.min(desk.results.len().saturating_sub(1)),
            (_, Step::Search) => FILTER + self.cursor.min(ITEMS.len() - 1 - FILTER),
            _ => 0,
        };
        let mut view = View { glyph: GLYPH, event: Some(desk.event.clone()), choices: Some((&ITEMS, chosen)), ..View::default() };
        view.texts.insert("title".into(), self.text("team_mates_screen_title", "Team Mate"));
        for (at, item) in ITEMS[..FILTER].iter().enumerate() {
            let driver = if at == 0 { mate } else { desk.results.get(at - RESULT).copied() };
            let Some(h) = driver.and_then(|id| self.cat.hireable.iter().find(|h| h.driver_id == id)) else {
                view.hidden.push((*item).to_owned());
                continue;
            };
            let rank = self.cat.rank_index(h.rank_id).map_or_else(String::new, |i| {
                let name = &self.cat.ranks[i].name;
                self.text(&format!("license_{name}"), name)
            });
            let discipline = self.names.mates.get(&h.driver_id).and_then(|card| self.names.disciplines.get(&card.discipline));
            for (part, text) in [
                ("header", self.driver_name(h.driver_id)),
                ("rank_header", self.text("team_mates_rank", "Rank:")),
                ("rank_content", rank),
                ("speciality_header", self.text("team_mates_best_discipline", "Speciality:")),
                ("speciality_content", discipline.cloned().unwrap_or_default()),
                ("fee_header", self.text("team_mates_signing_fee", "Signing Fee:")),
                ("fee_content", self.terms(h)),
            ] {
                view.texts.insert(format!("{item}/{part}"), text);
            }
            if let Some(flag) = self.names.flags.get(&h.driver_id) {
                view.pictures.insert(format!("{item}/flag"), format!("image_flag_{flag}"));
            }
        }
        for (item, (name, value, _)) in ITEMS[FILTER..].iter().zip(self.filters()) {
            view.texts.insert(format!("{item}/header"), name);
            view.texts.insert(format!("{item}/content"), value);
        }
        // The chart is that of the driver under the cursor.
        let shown = match chosen {
            RESULT..FILTER => desk.results.get(chosen - RESULT).copied(),
            _ => mate,
        };
        let chart = shown.and_then(|id| self.names.mates.get(&id)).map(|card| card.chart).unwrap_or_default();
        for (slice, key, name, value) in [
            ("aggression", "tm_pie_aggression", "Aggression", chart.aggression),
            ("awareness", "tm_pie_awareness", "Awareness", chart.awareness),
            // The chart's own name for the reactions.
            ("braking", "tm_pie_braking", "Reactions", chart.reactions),
            ("skill", "tm_pie_skill", "Skill", chart.skill),
            ("consistency", "tm_pie_consistency", "Consistency", chart.consistency),
        ] {
            view.texts.insert(format!("pie/{slice}_label/header"), self.text(key, name));
            view.slices.insert(slice.to_owned(), value as f32 / 100.);
        }
        Some(view)
    }
}
