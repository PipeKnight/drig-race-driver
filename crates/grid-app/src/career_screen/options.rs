//! The pages between choosing a career race and driving it: Race Options
//! (`event_options`, ScreenPreEventOptions) with Driver Assists, the Test
//! Drive's track selection (`select_track`, ScreenTestTrackSelect), and the
//! career's first race (docs/CAREER_SCREEN.md "Race options, first race and
//! test drive").
use super::*;
use grid_tools::career::RaceOptions;
use grid_tools::career::field::{self, FieldCar};
use grid_tools::flashback::Manager;

/// `event.name_string_id` of the first race (`firstrace_career`) [D].
const FIRST_RACE: &str = "first_race_event";
/// The livery 0x65F950 gives the player in the first race [D].
const FIRST_RACE_LIVERY: &str = "vip_hero";
/// The event's points and flashback rows of the first race: its tier's rank
/// (`firstrace_tier`, `career_rank_id` 1) [D].
const FIRST_RACE_RANK: usize = 1;
/// The difficulty the final head-to-head is held at [D: `StateH2HSetupEventOptions
/// difficulty=4`, `IBDisableDifficultyInFinalHeadToHead`; I: that the held
/// value is this one, and for the final event only].
const FINAL_STAR: usize = 4;

/// What kind of career race runs (the original's game mode).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Mode 0: an own event or a driver offer.
    #[default]
    Event,
    /// Mode 6: the career's first race.
    FirstRace,
    /// Mode 4: a test drive.
    TestDrive,
}

/// A career race's options as the race profile carries them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    pub mode: Mode,
    /// `career_rank.id` of the event's tier (1 rookie .. 4 international).
    pub rank: usize,
    pub options: RaceOptions,
    /// The player has no team of their own yet, which makes the opponents
    /// easier ([`grid_tools::ai_difficulty::Race::no_team`]).
    pub no_team: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Self { mode: Mode::Event, rank: 2, options: RaceOptions::default(), no_team: false }
    }
}

impl Rules {
    pub(crate) fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let on = || match value {
            "on" => Ok(true),
            "off" => Ok(false),
            _ => Err(format!("[game] {key} must be on or off")),
        };
        let within = |lo: usize, hi: usize| {
            value.parse().ok().filter(|n| (lo..=hi).contains(n)).ok_or(format!("[game] {key} must be {lo} to {hi}"))
        };
        match key {
            "career_mode" => {
                self.mode = match value {
                    "event" => Mode::Event,
                    "first_race" => Mode::FirstRace,
                    "test_drive" => Mode::TestDrive,
                    _ => return Err("[game] career_mode must be event, first_race or test_drive".into()),
                }
            }
            "career_rank" => self.rank = within(1, 4)?,
            "career_star" => self.options.star_level = within(0, 5)?,
            "career_pro_mode" => self.options.pro_mode = on()?,
            "career_head_camera" => self.options.head_camera = on()?,
            "career_no_team" => self.no_team = on()?,
            _ => return Err(format!("unknown setting `{key}`")),
        }
        Ok(())
    }

    /// The `[game]` lines [`Rules::set`] reads.
    pub(super) fn lines(self) -> String {
        let on = |b: bool| if b { "on" } else { "off" };
        format!(
            "career_mode = {}\ncareer_rank = {}\ncareer_star = {}\ncareer_pro_mode = {}\ncareer_head_camera = {}\ncareer_no_team = {}\n",
            match self.mode {
                Mode::Event => "event",
                Mode::FirstRace => "first_race",
                Mode::TestDrive => "test_drive",
            },
            self.rank,
            self.options.star_level,
            on(self.options.pro_mode),
            on(self.options.head_camera),
            on(self.no_team),
        )
    }

    /// Pro Mode counts in mode 0 only (0x4CAD50) [D].
    pub(crate) fn pro_mode(self) -> bool {
        self.mode == Mode::Event && self.options.pro_mode
    }

    pub(crate) fn head_camera(self) -> bool {
        self.mode == Mode::Event && self.options.head_camera
    }

    pub(crate) fn first_race(self) -> bool {
        self.mode == Mode::FirstRace
    }

    pub(crate) fn test_drive(self) -> bool {
        self.mode == Mode::TestDrive
    }

    /// The race's Flashbacks (0x6AF7C0): none in a test drive (mode 4) [D].
    pub(crate) fn flashbacks(self) -> Manager {
        Manager::new(self.options.star_level, self.rank, self.pro_mode() || self.test_drive())
    }
}

/// The race settings a career result reports: the options and driver aids.
pub(super) fn race_settings(options: RaceOptions, aids: &grid_tools::source_vehicle::assists::Assists) -> RaceSettings {
    use grid_tools::source_vehicle::assists::{Level, Transmission};
    use grid_world::mechanical_damage::Damage;
    RaceSettings {
        star_level: options.star_level as i32,
        head_camera_only: options.head_camera,
        pro_mode: options.pro_mode,
        manual_gears: aids.transmission == Transmission::Manual,
        traction_control: aids.traction_control != Level::OFF,
        steering_assist: aids.stability_control,
        braking_assist: aids.braking_assist != Level::OFF,
        realistic_damage: aids.damage == Damage::Realistic,
    }
}

/// `profile` with the race's rules, and the AI at the `ai_ratio` of the
/// tier's rank and the chosen level (`difficulty` table, 0x4037C0).
pub(super) fn with_rules(cat: &Catalogue, profile: &str, rules: Rules) -> String {
    let star = rules.options.star_level;
    let ratio = cat
        .difficulty(rules.rank as i32, star as i32)
        .map_or(grid_tools::flashback::AI_RATIOS[star.min(5)], |d| d.ai_ratio);
    let profile = set_key(profile, "ai", "difficulty", Some(&ratio.to_string()));
    let profile = set_key(&profile, "ai", "star", Some(&star.to_string()));
    // The page offers Realistic Damage with extra content only; without it the
    // player's `[assists] damage` stands.
    let damage = if rules.options.realistic_damage { "realistic" } else { "normal" };
    let profile = if cat.extras { set_key(&profile, "assists", "damage", Some(damage)) } else { profile };
    // The options were chosen here; the race opens on its grid.
    let profile = set_key(&profile, "front_end", "show", Some("off"));
    profile.replacen("[game]\n", &format!("[game]\n{}", rules.lines()), 1)
}

/// `career_rank.id` of the event's tier.
fn event_rank(cat: &Catalogue, event_id: i32) -> usize {
    cat.event(event_id).and_then(|e| cat.tier(e.tier_id)).map_or(FIRST_RACE_RANK, |t| t.rank_id.clamp(1, 4) as usize)
}

/// The final head-to-head: an own head-to-head of an International tier.
fn is_final(cat: &Catalogue, event_id: i32) -> bool {
    cat.event(event_id).filter(|e| e.head_to_head).and_then(|e| cat.tier(e.tier_id)).is_some_and(|t| t.region == Region::International)
}

/// The rules of the event's races.
pub(super) fn event_rules(cat: &Catalogue, career: &Career, event: &InProgress) -> Rules {
    if is_first_race(cat, event) {
        // 0x57FF90: mode 6 runs at Normal whatever the profile holds [D].
        return Rules { mode: Mode::FirstRace, rank: FIRST_RACE_RANK, ..Rules::default() };
    }
    let mut options = career.race_options;
    if event.offer.is_none() && is_final(cat, event.event_id) {
        options.star_level = FINAL_STAR;
    }
    Rules { mode: Mode::Event, rank: event_rank(cat, event.event_id), options, no_team: !career.team_founded }
}

pub(super) fn is_first_race(cat: &Catalogue, event: &InProgress) -> bool {
    event.offer.is_none() && cat.event(event.event_id).is_some_and(|e| e.name == FIRST_RACE)
}

/// Whether the race profile at `path` starts a test drive, which reports no
/// result to the career.
pub(super) fn profile_is_test_drive(text: &str) -> bool {
    text.lines().any(|l| l == "career_mode = test_drive")
}

/// The car of the test drive whose profile stands at `path`: the player comes
/// back from it. The profile goes, so that the next start opens as usual.
pub(super) fn take_test_drive(path: &Path) -> Option<String> {
    let text = grid_formats::game_fs::read_to_string(path).ok().filter(|text| profile_is_test_drive(text))?;
    let _ = std::fs::remove_file(path);
    text.lines().find_map(|l| l.strip_prefix("car = ")).map(str::to_owned)
}

/// The career's first race (0x63F9D0, vtable 0xCE91C8): the event's one
/// layout and laps, the Viper in its own livery for the player, and one car
/// per `event_driver` row with that row's driver and livery (0x65F950) [D].
pub(super) fn first_race(
    cat: &Catalogue,
    routes: &BTreeMap<i32, String>,
    exists: impl Fn(&str) -> bool,
    seed: u32,
) -> Result<InProgress, String> {
    let event = cat.events.values().find(|e| e.name == FIRST_RACE).ok_or("the game has no first career race")?;
    let race = event.races.first().ok_or("the first race has no layout")?;
    let route = routes.get(&race.track_model_id).ok_or("the first race's layout is unknown")?;
    let stem_of = |livery: i32| {
        let (vehicle, file) = cat.liveries.get(&livery)?;
        let stem = cat.vehicles.get(vehicle)?.stem.clone();
        exists(&format!("cars/{stem}")).then_some((stem, livery_index(file)))
    };
    let own = cat.liveries.iter().find(|(_, l)| l.1 == FIRST_RACE_LIVERY).map(|(&id, _)| id).ok_or("no first race car")?;
    let (car, _) = stem_of(own).ok_or("the first race's car is not installed")?;
    let mut cars = vec![FieldCar { entrant: Entrant::Player, driver_id: None, team_id: 0, livery_id: own, skill: 0. }];
    let mut field = vec![FieldEntry { entrant: Entrant::Player, stem: car.clone(), livery: 0, name: "You".into() }];
    for row in &event.drivers {
        let driver = cat.drivers.get(&row.driver_id).ok_or(format!("no driver {}", row.driver_id))?;
        let (stem, livery) = stem_of(row.livery_id).ok_or(format!("no car for livery {}", row.livery_id))?;
        let entrant = Entrant::Ai { driver: driver.id, team: driver.team_id };
        cars.push(FieldCar {
            entrant,
            driver_id: Some(driver.id),
            team_id: driver.team_id,
            livery_id: row.livery_id,
            skill: driver.skill,
        });
        let name = format!("{} {}", driver.first_name, driver.surname).trim().replace(',', " ");
        field.push(FieldEntry { entrant, stem, livery, name });
    }
    let order = field::grid(
        cat,
        &cars,
        Some(race.id),
        race.player_grid_position_base,
        race.player_grid_position_range,
        &mut grid_tools::series::Mt::new(seed),
    );
    Ok(InProgress {
        offer: None,
        event_id: event.id,
        car: car.clone(),
        field_cars: vec![car],
        races: vec![Planned {
            route: route.clone(),
            laps: race.laps,
            slot: order.iter().position(|&i| i == 0).unwrap_or(0),
            layout: race.track_model_id,
            cars: order.into_iter().filter(|&i| i != 0).collect(),
        }],
        field,
        results: Vec::new(),
        settings: None,
        best_lap: None,
        top_mph: None,
        lemans: None,
        knockout: None,
    })
}

/// What Race Options leads to.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Entry {
    /// `offers[i]` with the car.
    Event(usize, String),
    /// `driver_offers[i]`.
    Offer(usize),
    /// A test drive of the team's car `i`.
    TestDrive(usize),
}

/// A row whose value Left and Right step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Choice {
    Difficulty,
    /// The page's hidden row, with extra content (row 844).
    RealisticDamage,
    ProMode,
    HeadCamera,
    /// Driver Assists row `i` (`front_end::AIDS`).
    Aid(usize),
    TestRegion,
    TestTrack,
    TestType,
    /// The eBay sale's length and prices.
    SaleEvents,
    SaleStart,
    SaleFixed,
}

/// A layout the test drive offers.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct TestLayout {
    pub id: i32,
    pub region: Region,
    pub venue: String,
    pub name: String,
}

/// Each layout's venue and own name (`track` and `track_model`
/// `name_string_id`) by `track_model.id`.
pub(super) fn layout_names(db: &grid_formats::database::Database, labels: &Labels) -> BTreeMap<i32, (String, String)> {
    let (Some(models), Some(tracks)) = (db.table("track_model"), db.table("track")) else {
        return BTreeMap::new();
    };
    let named = |key: Option<&str>| {
        let key = key.unwrap_or_default();
        let id = format!("db_{key}");
        let text = labels.get(&id);
        if text == id { key.replace('_', " ") } else { text.to_owned() }
    };
    models
        .rows()
        .filter_map(|m| {
            let track = tracks.rows().find(|t| t.int("id") == m.int("track_id"))?;
            Some((m.int("id")?, (named(track.text("name_string_id")), named(m.text("name_string_id")))))
        })
        .collect()
}

/// Every circuit layout by region, venue and name, in table order. [I] The
/// original's track list (IBComboTextTrackList) was not traced; circuits
/// (`track_type` 1) are the layouts a car can lap. The fourth region of its
/// Region row, IN, has no track folder of its own and is left out.
pub(super) fn test_layouts(db: &grid_formats::database::Database, labels: &Labels) -> Vec<TestLayout> {
    const CIRCUIT: i32 = 1;
    let Some(models) = db.table("track_model") else { return Vec::new() };
    let names = layout_names(db, labels);
    models
        .rows()
        .filter(|m| m.int("track_type_id") == Some(CIRCUIT))
        .filter_map(|m| {
            let region = match m.text("folder_string")? {
                "europe" => Region::Europe,
                "japan" => Region::Japan,
                "usa" => Region::UnitedStates,
                _ => return None,
            };
            let id = m.int("id")?;
            let (venue, name) = names.get(&id)?.clone();
            Some(TestLayout { id, region, venue, name })
        })
        .collect()
}

/// The next of `all` after `now`, round the ends.
fn turned<T: PartialEq + Clone>(all: &[T], now: &T, back: bool) -> Option<T> {
    let at = all.iter().position(|x| x == now).unwrap_or(0);
    let n = all.len();
    (n > 0).then(|| all[(at + if back { n - 1 } else { 1 }) % n].clone())
}

/// The distinct values of `key` over `layouts`, in order.
fn distinct<T: PartialEq>(layouts: impl Iterator<Item = T>) -> Vec<T> {
    let mut out: Vec<T> = Vec::new();
    for l in layouts {
        if !out.contains(&l) {
            out.push(l);
        }
    }
    out
}

/// The layout after a step of a test-track row: the first of the next region
/// or venue, or the next layout of the venue.
fn step_layout(all: &[TestLayout], now: usize, choice: Choice, back: bool) -> usize {
    let Some(l) = all.get(now) else { return 0 };
    let first = |found: Option<usize>| found.unwrap_or(now);
    match choice {
        Choice::TestRegion => {
            // The Region row's order: EU, JP, US [D].
            let regions: Vec<Region> = [Region::Europe, Region::Japan, Region::UnitedStates]
                .into_iter()
                .filter(|r| all.iter().any(|l| l.region == *r))
                .collect();
            let next = turned(&regions, &l.region, back);
            first(all.iter().position(|x| Some(x.region) == next))
        }
        Choice::TestTrack => {
            let venues = distinct(all.iter().filter(|x| x.region == l.region).map(|x| x.venue.clone()));
            let next = turned(&venues, &l.venue, back);
            first(all.iter().position(|x| x.region == l.region && Some(&x.venue) == next.as_ref()))
        }
        _ => {
            let of_venue: Vec<usize> = (0..all.len()).filter(|&i| all[i].region == l.region && all[i].venue == l.venue).collect();
            first(turned(&of_venue, &now, back))
        }
    }
}

/// The item of the original's page that shows a row, by what the row does.
fn option_item(action: &Action) -> Option<&'static str> {
    Some(match action {
        // The held difficulty leads back to its own page.
        Action::Step(Choice::Difficulty) | Action::Go(Page::Options(_)) => "difficulty",
        Action::Step(Choice::RealisticDamage) => "realisticdam",
        Action::Step(Choice::ProMode) => "promode",
        Action::Step(Choice::HeadCamera) => "headcam",
        Action::Step(Choice::Aid(i)) => crate::garage_menu::pages::AID_ROWS.get(*i)?,
        Action::Go(Page::Aids(_)) => "driveraids",
        Action::Enter(_) => "race",
        _ => return None,
    })
}

impl Screen {
    /// The event `entry` starts (`None`: a test drive).
    fn entry_event(&self, entry: &Entry) -> Option<(i32, bool)> {
        match entry {
            Entry::Event(i, _) => self.offers.get(*i).map(|o| (o.event_id, false)),
            Entry::Offer(i) => {
                let offer = self.cat.driver_offers.get(&self.driver_offers.get(*i)?.offer_id)?;
                Some((offer.event_id, true))
            }
            Entry::TestDrive(_) => None,
        }
    }

    /// The difficulty row stands still in the final head-to-head.
    fn held_star(&self, entry: &Entry) -> Option<usize> {
        self.entry_event(entry).filter(|&(id, offer)| !offer && is_final(&self.cat, id)).map(|_| FINAL_STAR)
    }

    fn difficulty_name(&self, star: usize) -> String {
        const NAMES: [&str; 6] = ["Basic", "Normal", "Serious", "Savage", "Extreme", "Ninja"];
        self.text(&format!("difficulty_{}", star + 1), NAMES[star.min(5)])
    }

    pub(super) fn options_title(&self, page: &Page) -> String {
        match page {
            Page::Aids(_) => self.text("driver_aids_screen_title", "Driver Assists"),
            Page::TestTrack(_) => self.text("test_track_select_title", "Test Drive"),
            _ => self.text("event_options_screen_title", "Race Options"),
        }
    }

    pub(super) fn options_rows(&self, entry: &Entry) -> Vec<(String, Action)> {
        let o = self.career.race_options;
        let on = |b: bool| if b { self.text("on_off_on", "On") } else { self.text("on_off_off", "Off") };
        let title = self.text("event_options_difficulty_setting_title", "Difficulty");
        let difficulty = match self.held_star(entry) {
            Some(star) => (format!("{title}: {}", self.difficulty_name(star)), Action::Go(Page::Options(entry.clone()))),
            None => (format!("{title}: {}", self.difficulty_name(o.star_level)), Action::Step(Choice::Difficulty)),
        };
        let damage = self.cat.extras.then(|| {
            let title = self.text("event_options_realistic_damage_title", "Realistic Damage");
            (format!("{title}: {}", on(o.realistic_damage)), Action::Step(Choice::RealisticDamage))
        });
        let mut rows = vec![
            difficulty,
            (
                format!("{}: {}", self.text("event_options_pro_mode_title", "Pro Mode"), on(o.pro_mode)),
                Action::Step(Choice::ProMode),
            ),
            (
                format!("{}: {}", self.text("event_options_head_camera_only_title", "Locked to Head Camera"), on(o.head_camera)),
                Action::Step(Choice::HeadCamera),
            ),
            (
                self.text("event_options_driver_aids_button_title", "Driver Assists"),
                Action::Go(Page::Aids(entry.clone())),
            ),
            (self.text("event_options_exit_to_race_button_title", "Go To Race"), Action::Enter(entry.clone())),
        ];
        rows.splice(1..1, damage);
        rows
    }

    /// The race settings of the page's choices, which pay its reputation bonus.
    pub(super) fn chosen_settings(&self, options: RaceOptions) -> RaceSettings {
        let mut settings = race_settings(options, &self.aids.values());
        if self.cat.extras {
            settings.realistic_damage = options.realistic_damage;
        }
        settings
    }

    pub(super) fn aid_rows(&self) -> Vec<(String, Action)> {
        self.aids
            .view(&self.labels)
            .rows
            .into_iter()
            .enumerate()
            .map(|(i, (label, value, ..))| (format!("{label}: {value}"), Action::Step(Choice::Aid(i))))
            .collect()
    }

    pub(super) fn test_rows(&self, car: usize) -> Vec<(String, Action)> {
        let Some(l) = self.test_layouts.get(self.test_layout) else { return Vec::new() };
        let entry = Entry::TestDrive(car);
        vec![
            (
                format!("{}: {}", self.text("test_track_select_region_title", "Region"), self.region_name(l.region)),
                Action::Step(Choice::TestRegion),
            ),
            (
                format!("{}: {}", self.text("test_track_select_track_select_title", "Track"), l.venue),
                Action::Step(Choice::TestTrack),
            ),
            (
                format!("{}: {}", self.text("test_track_select_track_type_title", "Route"), l.name),
                Action::Step(Choice::TestType),
            ),
            (self.text("test_track_driver_aids_title", "Driver Assists"), Action::Go(Page::Aids(entry.clone()))),
            (self.text("test_track_select_start_button", "Start"), Action::Enter(entry)),
        ]
    }

    /// Race Options or Driver Assists of a race.
    pub(super) fn option_page(&self) -> bool {
        matches!(self.page, Page::Options(_) | Page::Aids(_))
    }

    /// Those that stand where the cars are: of an event of one's own.
    pub(super) fn option_cars(&self) -> bool {
        self.cards && matches!(self.page, Page::Options(Entry::Event(..)) | Page::Aids(Entry::Event(..)))
    }

    /// What winning the event pays in reputation with the settings as they
    /// stand, and in money where the page says so (0x51ED90) [D]: an offer's
    /// bonus for its objective, or the first place's part of what the event
    /// still has to give; the prize only for the 24 Hours of Le Mans
    /// (`event_options_lm`). A head-to-head pays no reputation.
    fn stakes(&self, entry: &Entry) -> (Option<i64>, Option<i64>) {
        use grid_tools::career::rules;
        let settings = self.chosen_settings(self.career.race_options);
        match entry {
            Entry::TestDrive(_) => (None, None),
            Entry::Offer(i) => {
                let offer = self.driver_offers.get(*i).and_then(|o| self.cat.driver_offers.get(&o.offer_id));
                (offer.map(|offer| rules::offer_reputation(&self.cat, offer, &settings)), None)
            }
            Entry::Event(..) => {
                let Some(event) = self.entry_event(entry).and_then(|(id, _)| self.cat.event(id)) else { return (None, None) };
                let reputation = (!event.head_to_head).then(|| {
                    let pot = self.career.reputation_pots.get(&event.id).copied().unwrap_or(event.reputation_pot);
                    let base = rules::reputation_base(&self.cat.reputation_fractions, pot, 0);
                    let rank = self.cat.tier(event.tier_id).map_or(0, |tier| tier.rank_id);
                    base + rules::reputation_bonus(base, rules::bonus_factor(&self.cat, rank, &settings))
                });
                let prize = (event.use_lemans_selection && field::is_lemans_24(&self.cat, event)).then(|| rules::prize(event, 0));
                (reputation, prize)
            }
        }
    }

    /// The Flashbacks the event leaves with the chosen options.
    fn flashbacks(&self, entry: &Entry, event_id: i32) -> u32 {
        let mut options = self.career.race_options;
        options.star_level = self.held_star(entry).unwrap_or(options.star_level);
        Rules { rank: event_rank(&self.cat, event_id), options, ..Rules::default() }.flashbacks().remaining()
    }

    /// Race Options and Driver Assists with the original's own glyphs.
    pub(super) fn options_view(&self) -> Option<crate::garage_menu::pages::View> {
        use crate::garage_menu::pages::{AID_ROWS, AIDS, OPTION_ROWS, OPTIONS, View};
        let place = usize::from(self.option_cars());
        let mut view = View::default();
        let (items, entry): (&'static [&'static str], _) = match &self.page {
            Page::Options(entry) => {
                view.glyph = OPTIONS[place];
                (&OPTION_ROWS, entry)
            }
            Page::Aids(entry) => {
                view.glyph = AIDS[place];
                (&AID_ROWS, entry)
            }
            _ => return None,
        };
        let rows = self.actions();
        let shown: Vec<_> = rows.iter().map(|(_, action)| option_item(action)).collect();
        let chosen = shown.get(self.cursor).copied().flatten();
        view.choices = Some((items, items.iter().position(|item| Some(*item) == chosen).unwrap_or(items.len())));
        view.hidden.extend(items.iter().filter(|item| !shown.contains(&Some(**item))).map(|item| (*item).to_owned()));
        view.texts.insert("title".into(), self.options_title(&self.page));
        for (item, (row, _)) in shown.iter().zip(&rows).filter_map(|(item, row)| Some(((*item)?, row))) {
            let (header, value) = row.split_once(": ").unwrap_or((row, ""));
            view.texts.insert(format!("{item}/header"), header.into());
            view.texts.insert(format!("{item}/content"), value.into());
        }
        let (reputation, prize) = self.stakes(entry);
        let sign = if matches!(self.page, Page::Aids(_)) { "icon_rp" } else { "reputation" };
        match reputation {
            Some(points) => {
                view.texts.insert(format!("{sign}/rp_points"), thousands(points));
            }
            None => view.hidden.push(sign.into()),
        }
        if matches!(self.page, Page::Options(_)) {
            // The difficulty has ends, the rest goes round; the final
            // head-to-head holds it.
            let (star, last) = (self.career.race_options.star_level, self.career.unlocked_difficulties(&self.cat) - 1);
            let held = self.held_star(entry).is_some();
            view.ends.extend([(held || star == 0, true), (held || star >= last, false)].into_iter()
                .filter_map(|(end, left)| end.then_some((OPTION_ROWS[0], left))));
            match self.entry_event(entry) {
                Some((id, _)) => {
                    view.texts.insert("flashbacks/info_title".into(), self.text("flashbacks_available", "Flashbacks available:"));
                    view.texts.insert("flashbacks/info_content".into(), self.flashbacks(entry, id).to_string());
                }
                None => view.hidden.push("flashbacks".into()),
            }
            match prize {
                Some(money) => {
                    view.texts.insert("prize_money/info_title".into(), self.text("leman_prizemoney", "Prize Money:"));
                    view.texts.insert("prize_money/info_content".into(), self.cat.money(money));
                }
                None => view.hidden.push("prize_money".into()),
            }
        }
        Some(view)
    }

    /// A press on a row or on its arrow: the first one goes to the row, the
    /// next one acts, as on Race Day.
    pub(super) fn option_pressed(&mut self, pressed: crate::garage_menu::pages::Pressed, nav: &mut Nav) {
        use crate::garage_menu::pages::{AID_ROWS, OPTION_ROWS, Pressed};
        let (Pressed::Choice(item) | Pressed::Arrow(item, _)) = pressed else { return };
        let items: &[&str] = if matches!(self.page, Page::Aids(_)) { &AID_ROWS } else { &OPTION_ROWS };
        let Some(row) = self.actions().iter().position(|(_, action)| option_item(action) == items.get(item).copied()) else { return };
        let same = std::mem::replace(&mut self.cursor, row) == row;
        match pressed {
            Pressed::Arrow(_, left) => (nav.left, nav.right) = (left, !left),
            _ => nav.select = same,
        }
    }

    /// The button hints under them.
    pub(super) fn option_prompts(&self) -> Vec<Prompt> {
        let mut prompts = Vec::new();
        let button = |action: &Action| matches!(option_item(action), Some("driveraids" | "race"));
        if self.actions().get(self.cursor).is_some_and(|(_, action)| button(action)) {
            prompts.push(Prompt::new(Key::Select, self.text("default_buttontext_select", "Select")));
        }
        prompts.push(Prompt::new(Key::Back, self.text("default_buttontext_back", "Back")));
        match self.page {
            Page::Aids(_) => prompts.push(Prompt::new(Key::Button3, self.text("default_buttontext_undo", "Undo"))),
            _ => prompts.extend(self.view_prompt()),
        }
        prompts
    }

    /// The options page's figures: Flashbacks and the reputation bonus of
    /// the choices (`flashback_number`, `rp_points`).
    fn options_info(&self, entry: &Entry) -> Vec<String> {
        let mut lines = Vec::new();
        let Some((event_id, _)) = self.entry_event(entry) else { return lines };
        // The test offers' targets follow the difficulty.
        if let Entry::Offer(i) = entry
            && let Some(offer) = self.driver_offers.get(*i).and_then(|o| self.cat.driver_offers.get(&o.offer_id))
        {
            let star = self.career.race_options.star_level;
            lines.push(format!("Objective: {}", objective_text(&self.cat, offer, &self.labels, star)));
        }
        lines.push(format!("{} {}", self.text("flashbacks_available", "Flashbacks available:"), self.flashbacks(entry, event_id)));
        let (reputation, prize) = self.stakes(entry);
        lines.extend(reputation.map(|points| format!("Reputation: {}", thousands(points))));
        lines.extend(prize.map(|money| format!("{} {}", self.text("leman_prizemoney", "Prize Money:"), self.cat.money(money))));
        lines
    }

    /// The help text of the chosen row.
    pub(super) fn option_help(&self) -> String {
        let id = match self.actions().get(self.cursor) {
            Some((_, Action::Step(Choice::RealisticDamage))) => "help_info_event_options_realistic_damage_toggle",
            Some((_, Action::Step(Choice::ProMode))) => "help_info_event_options_pro_mode_toggle",
            Some((_, Action::Step(Choice::HeadCamera))) => "help_info_event_options_head_camera_only_toggle",
            Some((_, Action::Step(Choice::Aid(i)))) => crate::front_end::AIDS.get(*i).map_or("", |aid| aid.2),
            _ => return String::new(),
        };
        self.text(id, "")
    }

    pub(super) fn options_help(&self) -> String {
        let row = self.option_help();
        let figures = match &self.page {
            Page::Options(entry) => self.options_info(entry).join("   "),
            _ => String::new(),
        };
        [figures, row].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n")
    }

    /// Left or Right on a value row.
    pub(super) fn step_choice(&mut self, choice: Choice, back: bool) {
        let o = &mut self.career.race_options;
        match choice {
            Choice::Difficulty => {
                // It has ends (`wrap="false"` [D]).
                let last = self.career.unlocked_difficulties(&self.cat) - 1;
                let o = &mut self.career.race_options;
                o.star_level = if back { o.star_level.min(last).saturating_sub(1) } else { (o.star_level + 1).min(last) };
            }
            Choice::RealisticDamage => o.realistic_damage = !o.realistic_damage,
            Choice::ProMode => o.pro_mode = !o.pro_mode,
            Choice::HeadCamera => o.head_camera = !o.head_camera,
            Choice::Aid(row) => {
                self.aids.focus(row);
                self.aids.step(Nav { left: back, right: !back, ..default() });
            }
            Choice::TestRegion | Choice::TestTrack | Choice::TestType => {
                self.test_layout = step_layout(&self.test_layouts, self.test_layout, choice, back);
            }
            Choice::SaleEvents | Choice::SaleStart | Choice::SaleFixed => {
                let steps = self.sale_steps(choice, back, std::time::Instant::now());
                let Page::SellEbay(_, terms) = &mut self.page else { return };
                match choice {
                    Choice::SaleEvents => terms.step_events(steps.signum() as i32),
                    Choice::SaleStart => terms.step_start(steps),
                    _ => terms.step_fixed(steps),
                }
            }
        }
    }

    /// The price steps of one press: a held direction speeds up, as the
    /// original's price rows do (`IBEbaySellCombo` 5 to 2000 steps a second
    /// in 20 s [D]; the port's stages AUTHORED).
    fn sale_steps(&mut self, choice: Choice, back: bool, now: std::time::Instant) -> i64 {
        const HELD: f32 = 0.3;
        let run = match self.sale_run {
            Some((c, b, at, run)) if c == choice && b == back && (now - at).as_secs_f32() < HELD => run + 1,
            _ => 0,
        };
        self.sale_run = Some((choice, back, now, run));
        let steps = match run {
            ..10 => 1,
            10..30 => 10,
            _ => 100,
        };
        if back { -steps } else { steps }
    }

    /// Undo on Driver Assists: the values the page opened with.
    pub(super) fn undo_aids(&mut self) {
        self.aids.step(Nav { button3: true, ..default() });
    }

    /// Keeps what an options page changed when it closes: the options in the
    /// save, Driver Assists in the player's settings, as Race Day does.
    pub(super) fn keep_options(&mut self) -> Result<(), String> {
        match self.page {
            Page::Options(_) => self.save(),
            Page::Aids(_) if self.aids.changed() => {
                let values = self.aids.values();
                crate::settings::save_driver_aids(&self.dir.join("settings.ini"), &values)?;
                self.aids = crate::front_end::DriverAids::new(values);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Go To Race: enters the event, the offer or the test drive.
    pub(super) fn enter(&mut self, entry: Entry, routes: &BTreeMap<i32, String>) -> Result<(), String> {
        self.keep_options()?;
        match entry {
            Entry::Event(i, car) => self.start(i, &car).and_then(|()| self.go()),
            Entry::Offer(i) => self.take_offer(i).and_then(|()| self.go()),
            Entry::TestDrive(i) => self.test_drive(i, routes),
        }
    }

    /// Writes the test drive's profile: the team's car alone on the chosen
    /// layout, without a lap count (`set_career_test_drive`, mode 4).
    fn test_drive(&mut self, car: usize, routes: &BTreeMap<i32, String>) -> Result<(), String> {
        let owned = self.career.cars.get(car).ok_or("no such car")?;
        let stem = self.stem(owned.vehicle_id);
        let layout = self.test_layouts.get(self.test_layout).ok_or("no test track")?;
        let route = routes.get(&layout.id).ok_or("unknown test track")?;
        let livery = self.car_livery(owned.vehicle_id);
        // The car as in an own event: its livery, dirt and dents.
        let own = InProgress {
            offer: None,
            event_id: 0,
            car: stem.clone(),
            field_cars: Vec::new(),
            races: Vec::new(),
            field: Vec::new(),
            results: Vec::new(),
            settings: None,
            best_lap: None,
            top_mph: None,
            lemans: None,
            knockout: None,
        };
        let text = format!(
            "# Written by the career screen (docs/CAREER_SCREEN.md) for a test drive.\n\
             [game]\nroute = {route}\ncar = {stem}\n{}{}{}{}{}\
             [drive]\nenabled = on\n\
             [private]\nbody_contacts = derive\nbody_events = derive\ndeformation = derive\n\
             [front_end]\nshow = off\n",
            Rules { mode: Mode::TestDrive, rank: FIRST_RACE_RANK, options: self.career.race_options, no_team: false }.lines(),
            if livery == 0 { String::new() } else { format!("livery = {livery}\n") },
            team_livery_line(&self.cat, &self.career, &own),
            career_dirt_line(&self.cat, &self.career, &own),
            career_damage_line(&self.cat, &self.career, &own),
        );
        crate::settings::write_replacing(&self.dir.join(PROFILE), text).map_err(|e| e.to_string())?;
        log_line!("drive_career version=1 event=test_drive car={stem} route={route}");
        Ok(())
    }

    /// The first race from the main menu, until it is finished once
    /// (`is_first_career_race`, 0x57B660) [D].
    pub(super) fn start_first_race(&mut self, routes: &BTreeMap<i32, String>) -> Result<(), String> {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_secs() as u32);
        let root = self.root.clone();
        let event = first_race(&self.cat, routes, |p| grid_formats::game_fs::exists(root.join(p)), seed)?;
        crate::settings::write_replacing(&self.dir.join(EVENT), event.write()).map_err(|e| e.to_string())?;
        log_line!(
            "drive_career version=1 event=first_race car={} route={} grid={} seed={seed}",
            event.car,
            event.races[0].route,
            event.races[0].slot + 1
        );
        self.current = Some(event);
        self.go()
    }

    /// The first race came back: done when the player finished it (0x584D5E:
    /// not after retiring, 0x585E00), else it starts again next time [D].
    pub(super) fn end_first_race(&mut self) -> Result<(), String> {
        let finished = self
            .current
            .as_ref()
            .and_then(|e| e.results.last())
            .is_some_and(|r| r.order.iter().any(|c| c.entrant == Entrant::Player && c.finished));
        self.career.first_race_done |= finished;
        self.save()?;
        let _ = std::fs::remove_file(self.dir.join(EVENT));
        self.current = None;
        self.page = self.landing(Page::Home);
        self.cursor = 0;
        log_line!("drive_career version=1 event=first_race_over finished={finished}");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(id: i32, region: Region, venue: &str) -> TestLayout {
        TestLayout { id, region, venue: venue.into(), name: format!("{venue} {id}") }
    }

    #[test]
    fn test_track_rows_step_through_regions_venues_and_layouts() {
        let all = [
            layout(1, Region::UnitedStates, "Detroit"),
            layout(2, Region::Europe, "Spa"),
            layout(3, Region::Europe, "Milan"),
            layout(4, Region::Europe, "Spa"),
        ];
        let step = |now, choice, back| step_layout(&all, now, choice, back);
        // No Japanese layout: that region is passed over.
        assert_eq!(step(0, Choice::TestRegion, false), 1);
        assert_eq!(step(1, Choice::TestRegion, false), 0);
        assert_eq!(step(1, Choice::TestTrack, false), 2);
        assert_eq!(step(2, Choice::TestTrack, false), 1);
        assert_eq!(step(1, Choice::TestType, false), 3);
        assert_eq!(step(3, Choice::TestType, true), 1);
        assert_eq!(step(2, Choice::TestType, false), 2);
        assert_eq!(step_layout(&[], 0, Choice::TestTrack, false), 0);
    }

    #[test]
    fn rules_round_trip_through_a_race_profile() {
        let options = RaceOptions { star_level: 4, pro_mode: true, head_camera: true, ..Default::default() };
        for mode in [Mode::Event, Mode::FirstRace, Mode::TestDrive] {
            let rules = Rules { mode, rank: 3, options, no_team: mode == Mode::Event };
            let mut set = crate::settings::Settings::new();
            set.apply(&format!("[game]\n{}", rules.lines()), Path::new(".")).unwrap();
            assert_eq!(set.career_rules, Some(rules));
            assert_eq!(profile_is_test_drive(&rules.lines()), mode == Mode::TestDrive);
        }
        let mut set = crate::settings::Settings::new();
        assert!(set.apply("[game]\ncareer_star = 6\n", Path::new(".")).is_err());
        assert!(set.apply("[game]\ncareer_pro_mode = maybe\n", Path::new(".")).is_err());
    }

    #[test]
    fn pro_mode_and_the_head_camera_count_in_events_only() {
        let options = RaceOptions { star_level: 1, pro_mode: true, head_camera: true, ..Default::default() };
        let rules = |mode| Rules { mode, rank: 1, options, no_team: false };
        let event = rules(Mode::Event);
        assert!(event.pro_mode() && event.head_camera());
        // No Flashback, and the whole bonus.
        assert_eq!((event.flashbacks().remaining(), event.flashbacks().award()), (0, 3000));
        let first = rules(Mode::FirstRace);
        assert!(!first.pro_mode() && !first.head_camera());
        assert_eq!(first.flashbacks().remaining(), 4);
        assert_eq!(rules(Mode::TestDrive).flashbacks().remaining(), 0);
    }

    fn game() -> (Catalogue, BTreeMap<i32, String>, PathBuf, grid_formats::database::Database) {
        let root = PathBuf::from(std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT required"));
        let db = grid_tools::read_database(&root).unwrap();
        (catalogue(&root, &Labels::default(), None).unwrap(), track_routes(&db), root, db)
    }

    fn data_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("grid-career-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn race(s: &Screen) -> crate::settings::Settings {
        let mut set = crate::settings::Settings::new();
        let text = std::fs::read_to_string(s.dir.join(PROFILE)).unwrap();
        set.apply(&text, Path::new(".")).unwrap();
        set
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_car_and_layout_of_the_career_has_a_name() {
        let (cat, routes, root, db) = game();
        let labels = Labels::load(&root);
        assert!(labels.0.is_some(), "no language file");
        let names = Names::load(&root, &db, &routes, &labels);
        for route in routes.values() {
            assert_ne!(names.route(route), route_name(route), "{route}");
        }
        // The cars the pages list: the events' models and the drivers' offers.
        for id in cat.events.values().flat_map(|e| &e.vehicles) {
            let stem = &cat.vehicles[id].stem;
            assert_ne!(names.car(stem), *stem);
        }
        assert_eq!(names.route("tracks/usa/long_beach/route_0"), "Long Beach, Street Circuit");
        // Without the language file the pages keep the file names.
        assert_eq!((Names::default().car("bmw"), Names::default().route("tracks/usa/detroit/route_5")), ("bmw".into(), "detroit route_5".into()));
    }

    /// Rows 925 and 928: a time trial or a speed test races alone and hands
    /// its intro the target of the chosen difficulty; a race offer has none.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn a_test_offer_hands_its_target_to_the_intro() {
        use crate::race_start::TestTarget;
        let (cat, routes, root, _) = game();
        let dir = data_dir("test-offer");
        let mut career = new_career(&cat);
        career.first_race_done = true;
        let mut s = Screen::new(cat, career, dir.clone(), Labels::default(), root.clone());
        s.career.race_options = RaceOptions { star_level: 3, ..s.career.race_options };
        let ids: Vec<i32> = s.cat.driver_offers.keys().copied().collect();
        s.driver_offers = offer_runs(&s.cat, &ids, &routes, &s.labels, 3, |p| grid_formats::game_fs::exists(root.join(p)));
        let (mut tests, mut races) = (0, 0);
        for index in 0..s.driver_offers.len() {
            let offer = s.cat.driver_offers[&s.driver_offers[index].offer_id].clone();
            let target = TestTarget::of(&offer, 3);
            if target.is_none() && races > 3 {
                continue;
            }
            s.take_offer(index).unwrap();
            s.go().unwrap();
            let set = race(&s);
            assert_eq!(set.career_test_offer, target, "offer {}", offer.id);
            if let Some(target) = target {
                tests += 1;
                assert!(set.career_grid_reveal && set.career_introduces.is_none(), "offer {}", offer.id);
                println!("test offer {}: {} own line {:?}", offer.id, target, offer.intro_speech);
            } else {
                races += 1;
            }
        }
        assert!(tests > 0 && races > 0, "{tests} tests, {races} races");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_first_race_runs_until_it_is_finished_once() {
        let (cat, routes, root, _) = game();
        let dir = data_dir("first");
        let career = new_career(&cat);
        assert!(!career.first_race_done);
        let mut s = Screen::new(cat, career, dir.clone(), Labels::default(), root);
        // A changed choice does not reach the first race.
        s.career.race_options = RaceOptions { star_level: 3, pro_mode: true, head_camera: true, ..Default::default() };
        assert_eq!(s.actions()[0].1, Action::FirstRace);
        // Extra content asks about an off-road past first, once.
        s.cat.extras = true;
        let ask = Action::Go(Page::OffRoadAsk);
        assert_eq!(s.actions()[0].1, ask);
        s.page = Page::OffRoadAsk;
        assert!(s.page.popup() && s.parent() == Some(Page::Home));
        assert_eq!(s.actions().into_iter().map(|row| row.1).collect::<Vec<_>>(), [Action::OffRoad(false), Action::OffRoad(true)]);
        s.page = Page::Home;
        s.career.off_road = grid_tools::career::OffRoad::Yes;
        assert_eq!(s.actions()[0].1, Action::FirstRace);
        s.cat.extras = false;
        s.start_first_race(&routes).unwrap();
        let e = s.current.clone().unwrap();
        assert_eq!((e.event_id, e.car.as_str(), e.field.len(), e.races.len()), (82, "vip", 10, 1));
        assert_eq!((e.races[0].route.as_str(), e.races[0].laps), ("tracks/usa/san_fran/route_0", 1));
        assert_eq!(e.races[0].slot, grid_tools::race::grid_slot(5, 0, 10, |_| 0));
        assert_eq!(e.field.iter().filter(|c| c.stem == "vip").count(), 2);
        let set = race(&s);
        assert!(set.livery_hero && !set.career_grid_reveal && set.career_introduces.is_none());
        assert_eq!(set.career_rules, Some(Rules { mode: Mode::FirstRace, rank: 1, ..Rules::default() }));
        assert!(set.career_speech.as_ref().is_some_and(|c| c.intro_race));
        let ai = set.ai().unwrap();
        assert_eq!((ai.difficulty, ai.star_level()), (0.575, 1));

        let result = |finished: bool| RaceResult {
            order: vec![Classified { entrant: Entrant::Player, finished, undamaged: true }],
            flashbacks: None,
        };
        // Retired: the main menu starts it again.
        s.current.as_mut().unwrap().results.push(result(false));
        s.end_first_race().unwrap();
        assert!(!save::load(&dir.join(SAVE)).unwrap().first_race_done && s.current.is_none());
        assert!(!dir.join(EVENT).exists());
        s.start_first_race(&routes).unwrap();
        s.current.as_mut().unwrap().results.push(result(true));
        s.end_first_race().unwrap();
        let saved = save::load(&dir.join(SAVE)).unwrap();
        assert!(saved.first_race_done);
        // It pays nothing.
        assert_eq!((saved.money, saved.total_reputation()), (0, 0));
        // No team yet: Driver Offers is the career's first page, and Back
        // leads to the main menu.
        assert_eq!((s.page.clone(), s.parent(), s.goes_back()), (Page::DriverOffers, None, true));
        assert_eq!(s.actions().last().unwrap().1, Action::Quit);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn race_options_reach_the_offers_race_and_its_payout() {
        let (cat, routes, root, _) = game();
        let dir = data_dir("options");
        let mut career = new_career(&cat);
        career.first_race_done = true;
        let mut s = Screen::new(cat, career, dir.clone(), Labels::default(), root.clone());
        s.refresh_offers(&routes, &Labels::default(), &root);
        let entry = Entry::Offer(0);
        s.page = Page::OfferDetails(0);
        assert_eq!(s.actions()[0].1, Action::Go(Page::Options(entry.clone())));
        s.page = Page::Options(entry.clone());
        // Basic to Extreme; Ninja only after the final head-to-head.
        assert_eq!(s.career.race_options.star_level, 1);
        s.step_choice(Choice::Difficulty, true);
        assert_eq!(s.career.race_options.star_level, 0);
        // The row stops at both ends, and its arrow turns pale there.
        s.step_choice(Choice::Difficulty, true);
        assert_eq!(s.career.race_options.star_level, 0);
        assert_eq!(s.options_view().unwrap().ends, [("difficulty", true)]);
        for _ in 0..6 {
            s.step_choice(Choice::Difficulty, false);
        }
        assert_eq!(s.career.race_options.star_level, 4);
        assert_eq!(s.options_view().unwrap().ends, [("difficulty", false)]);
        // A press goes to the row of the item, the next one acts on it.
        use crate::garage_menu::pages::{OPTION_ROWS, Pressed};
        let view = s.options_view().unwrap();
        assert_eq!(view.hidden[..2], ["gridpos", "realisticdam"]);
        assert_eq!(view.choices.map(|(items, at)| items[at]), Some("difficulty"));
        let go = OPTION_ROWS.iter().position(|item| *item == "race").unwrap();
        for selects in [false, true] {
            let mut nav = Nav::default();
            s.option_pressed(Pressed::Choice(go), &mut nav);
            assert_eq!((s.cursor, nav.select), (s.actions().len() - 1, selects));
        }
        s.cursor = 0;
        s.step_choice(Choice::ProMode, false);
        s.step_choice(Choice::HeadCamera, false);
        s.aids.focus(0);
        assert_eq!(s.actions().last().unwrap().1, Action::Enter(entry.clone()));
        s.enter(entry, &routes).unwrap();
        assert_eq!(save::load(&dir.join(SAVE)).unwrap().race_options, s.career.race_options);
        let set = race(&s);
        let rules = set.career_rules.unwrap();
        assert_eq!((rules.mode, rules.options), (Mode::Event, s.career.race_options));
        assert_eq!(set.front_end, Some(false));
        let row = s.cat.difficulty(rules.rank as i32, 4).unwrap();
        let ai = set.ai().unwrap();
        assert_eq!((ai.difficulty, ai.star_level()), (row.ai_ratio, 4));
        // Pro Mode and the head camera raise the reputation (rewards.xml).
        let aids = Default::default();
        let bonus = |o| grid_tools::career::rules::bonus_factor(&s.cat, rules.rank as i32, &race_settings(o, &aids));
        let plain = RaceOptions { star_level: 4, ..Default::default() };
        assert!((bonus(rules.options) - bonus(plain) - 0.3).abs() < 1e-5);
        // Realistic Damage has no row, and the race keeps the player's setting.
        let row = |s: &Screen| s.actions().iter().any(|r| r.1 == Action::Step(Choice::RealisticDamage));
        s.page = Page::Options(Entry::Offer(0));
        assert!(!row(&s) && set.assists.trim().is_empty(), "{:?}", set.assists);
        // With extra content it has, on the original page's own item: 5 % when
        // on, and it sets the race's damage.
        let hidden = |s: &Screen| s.options_view().unwrap().hidden.iter().any(|item| item == "realisticdam");
        assert!(hidden(&s));
        s.cat.extras = true;
        assert!(row(&s) && !hidden(&s));
        use grid_world::mechanical_damage::Damage;
        for (on, damage) in [(true, Damage::Realistic), (false, Damage::Normal)] {
            let options = RaceOptions { realistic_damage: on, ..plain };
            let text = with_rules(&s.cat, "[game]\nroute = a\n[ai]\ndifficulty = 0.6\n", Rules { options, ..rules });
            let mut set = crate::settings::Settings::new();
            // The race reads the player's settings first.
            set.apply("[assists]\ndamage = off, tcs = off\n", Path::new(".")).unwrap();
            set.apply(&text, Path::new(".")).unwrap();
            let assists = set.assists().unwrap();
            assert_eq!((assists.damage, assists.traction_control.percent()), (damage, 0));
            // The race reports what it ran with, the page what was chosen.
            let told = race_settings(options, &assists);
            assert_eq!((told.realistic_damage, s.chosen_settings(options).realistic_damage), (on, on));
            let factor = |cat: &Catalogue| grid_tools::career::rules::bonus_factor(cat, rules.rank as i32, &told);
            let was = Catalogue { extras: false, ..s.cat.clone() };
            assert!((factor(&s.cat) - factor(&was) - if on { 0.05 } else { 0. }).abs() < 1e-5);
        }
        s.step_choice(Choice::RealisticDamage, false);
        assert!(!s.career.race_options.realistic_damage);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The lines under the page follow the settings (recorded on 27 December
    /// 2026: the 24 Hours at Normal 27.000 and $200.000).
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_stakes_follow_the_settings() {
        use grid_tools::career::field::is_lemans_24;
        let (cat, routes, root, _) = game();
        let own = |e: &&grid_tools::career::data::Event| cat.tier(e.tier_id).is_some_and(|t| !t.driver_offers);
        let events: Vec<_> = cat.tiers.iter().flat_map(|t| cat.tier_events(t.id)).filter(own).map(|e| (e.id, e.head_to_head, is_lemans_24(&cat, e))).collect();
        let find = |what: &dyn Fn(&(i32, bool, bool)) -> bool| events.iter().find(|e| what(e)).expect("such an event").0;
        let [lemans, duel, plain] = [find(&|e| e.2), find(&|e| e.1), find(&|e| !e.1 && !e.2)];
        let mut s = Screen::new(cat, new_career(&game().0), data_dir("stakes"), Labels::default(), root.clone());
        s.refresh_offers(&routes, &Labels::default(), &root);
        let show = |s: &mut Screen, event_id: i32| {
            s.offers = vec![Offer { event_id, label: String::new(), car: String::new(), field_cars: Vec::new(), races: Vec::new() }];
            s.page = Page::Options(Entry::Event(0, String::new()));
            s.options_view().unwrap()
        };
        let view = show(&mut s, lemans);
        assert_eq!((view.texts["reputation/rp_points"].as_str(), view.texts["flashbacks/info_content"].as_str()), ("27,000", "4"));
        assert_eq!(view.texts["prize_money/info_content"], "$200,000");
        assert!(!view.hidden.iter().any(|h| h == "prize_money"));
        s.step_choice(Choice::ProMode, false);
        let pro = s.options_view().unwrap();
        assert_ne!(pro.texts["reputation/rp_points"], "27,000");
        assert_eq!(pro.texts["prize_money/info_content"], view.texts["prize_money/info_content"]);
        s.step_choice(Choice::ProMode, false);
        // What it has paid is gone from the pot.
        s.career.reputation_pots.insert(lemans, 0);
        assert_eq!(show(&mut s, lemans).texts["reputation/rp_points"], "0");
        let hidden = |view: &crate::garage_menu::pages::View| ["reputation", "prize_money"].map(|item| view.hidden.iter().any(|h| h == item));
        assert_eq!((hidden(&show(&mut s, duel)), hidden(&show(&mut s, plain))), ([true, true], [false, true]));
    }

    /// Rank 4's Basic row is nearer to rank 2's Normal: the profile names the
    /// level itself, so the catch-up and the Flashbacks follow the choice.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_rank_and_level_keeps_its_own_ratio_and_level() {
        let (cat, ..) = game();
        for rank in 1..=4 {
            for star_level in 0..=5 {
                let rules = Rules { rank, options: RaceOptions { star_level, ..Default::default() }, ..Rules::default() };
                let text = with_rules(&cat, "[game]\nroute = a\n[ai]\ndifficulty = 0.606\ncatchup = touge\n", rules);
                let mut set = crate::settings::Settings::new();
                set.apply(&text, Path::new(".")).unwrap();
                let ai = set.ai().unwrap();
                assert_eq!(ai.difficulty, cat.difficulty(rank as i32, star_level as i32).unwrap().ai_ratio);
                assert_eq!(ai.catch_up.as_deref(), Some(format!("rd_{}_star_touge", star_level + 1).as_str()));
                assert_eq!(grid_tools::flashback::star_level(ai.level_ratio()), star_level);
            }
        }
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn a_test_drive_runs_the_teams_car_alone_and_returns_to_its_page() {
        let (cat, routes, root, db) = game();
        let dir = data_dir("test-drive");
        let mut career = new_career(&cat);
        career.first_race_done = true;
        career.cars.push(grid_tools::career::state::OwnedCar {
            vehicle_id: 9,
            livery: 0,
            race_wins: 0,
            event_wins: 0,
            major_crashes: 0,
            odometer_m: 0.0,
            paid: 0,
            carry: Default::default(),
        });
        let mut s = Screen::new(cat, career, dir.clone(), Labels::default(), root.clone());
        s.test_layouts = test_layouts(&db, &Labels::default());
        for l in &s.test_layouts {
            assert!(root.join(&routes[&l.id]).is_dir(), "{l:?}");
        }
        s.page = Page::Car(0);
        assert_eq!(s.actions()[0], ("Test Drive".into(), Action::Go(Page::TestTrack(0))));
        s.page = Page::TestTrack(0);
        let mut regions = Vec::new();
        for _ in 0..3 {
            regions.push(s.test_layouts[s.test_layout].region);
            s.step_choice(Choice::TestRegion, false);
        }
        regions.sort_by_key(|r| *r as usize);
        assert_eq!(regions, [Region::Europe, Region::UnitedStates, Region::Japan]);
        assert_eq!(s.actions().last().unwrap().1, Action::Enter(Entry::TestDrive(0)));
        s.enter(Entry::TestDrive(0), &routes).unwrap();
        let set = race(&s);
        assert_eq!((set.car.as_deref(), set.laps, set.drive), (Some("bmw"), None, true));
        assert!(set.career_rules.unwrap().test_drive() && set.opponent_cars.is_none());
        assert!(s.current.is_none());
        #[cfg(not(target_os = "android"))]
        assert!(!race_args(&dir, Vec::new()).contains(&"--career-result".to_owned()));
        assert_eq!(take_test_drive(&dir.join(PROFILE)).as_deref(), Some("bmw"));
        assert_eq!(take_test_drive(&dir.join(PROFILE)), None);
        std::fs::remove_dir_all(&dir).ok();
    }
}
