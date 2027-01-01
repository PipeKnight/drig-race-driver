//! The persistent career state and its updates (docs/CAREER_RESEARCH.md
//! §3, §8). The fields follow the original's career unit (`main_career`
//! save 0x6501B0, docs §9) where that is known; the rest is AUTHORED.
use super::data::{Catalogue, Region};
use super::rules::{self, Classified, Entrant, RaceResult, RaceSettings};
use std::collections::{BTreeMap, BTreeSet};

/// Sponsor slots on the car: one major (pays double) and seven minor
/// (career sponsor manager +0x44, +0x48..+0x60) [V].
pub const MINOR_SLOTS: usize = 7;
/// The sponsor designer's slots in its carousel order (0x4CB690)
/// [V static]: 0 = Major, 1..=7 = Minor 1..7.
pub const SPONSOR_SLOTS: usize = 1 + MINOR_SLOTS;

/// What a season entry counts (result kind +0x44) [V].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeasonEntry {
    Event(i32),
    DriverOffer(i32),
}

/// The season state (0x62C140) [V].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeasonState {
    /// Fewer than four counted entries.
    Running,
    /// Four entries: Le Mans 24 Hours is offered (or may be refused).
    LeMansPending,
    /// Le Mans driven or refused: the season ends.
    Ended,
}

/// One season's figures on the season info screens (`season_end_info`,
/// `season_start_info`: Event Wins, Money Won, Reputation Earned). [I] The
/// screen's data provider (ScreenSeasonInfo, vtable 0xCCFAC8, flag
/// `end_of_season` at +0x200) was not traced; the port counts own events
/// won (reward position 0, head-to-heads included), the season's payouts
/// and the reputation they brought.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SeasonTotals {
    pub event_wins: u32,
    pub money: i64,
    pub reputation: i64,
}

/// The team's livery from the livery designer (`livery_pattern.id`,
/// three `livery_colour.id`s: base, primary, secondary, and
/// `livery_number.id`) [D tables]. The original keeps it in the profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TeamLivery {
    pub pattern: i32,
    pub colours: [i32; 3],
    pub number: i32,
}

impl TeamLivery {
    /// The first choice of each table, where there is no
    /// [`super::data::Catalogue::default_livery`].
    pub fn first(choices: &super::data::LiveryChoices) -> Option<Self> {
        let colour = |i: usize| choices.colours.get(i).or(choices.colours.first()).map(|c| c.0);
        Some(Self {
            pattern: choices.patterns.first()?.0,
            colours: [colour(0)?, colour(1)?, colour(2)?],
            number: choices.numbers.first()?.0,
        })
    }
}

/// A hired teammate (a `driver` row with `can_be_hired`) [V 0x662850].
#[derive(Clone, Debug, PartialEq)]
pub struct HiredTeamMate {
    pub driver_id: i32,
    pub winnings_percentage: i32,
}

/// A car the team owns.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnedCar {
    pub vehicle_id: i32,
    pub livery: i32,
    /// The garage car's history (car +0x2C race wins, +0x30 event wins,
    /// +0x3C major crashes, +0x08 odometer in metres) [V 0x65F540]: an eBay
    /// car comes with one, and every car the team owns adds its career races
    /// ([`Career::record_race`]).
    pub race_wins: u32,
    pub event_wins: u32,
    pub major_crashes: u32,
    pub odometer_m: f64,
    /// What the team paid for it (car +0x18, set by 0x656100) [D]: 0 for a car
    /// it was given, and for one bought before the save kept the price.
    pub paid: i64,
    /// Carried cosmetic wear (livery history +0x18/+0x1C, career/carry.rs).
    /// A new or bought car starts clean; selling drops it [D].
    pub carry: super::carry::Carry,
}

/// The career's race options (`event_options`, ScreenPreEventOptions), which
/// the original keeps in the profile as `difficulty`, `pro_mode` and
/// `head_camera` [D 0x5945B0]: one choice for every event, last chosen first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RaceOptions {
    /// Difficulty star level 0..5 (Basic .. Ninja).
    pub star_level: usize,
    /// No restarts and no Flashbacks.
    pub pro_mode: bool,
    /// Locked to the head camera.
    pub head_camera: bool,
    /// The profile's `realistic_damage`, on in a new one [D 0x5F1100]. The page
    /// hides its row, and only extra content shows and reads it.
    pub realistic_damage: bool,
}

impl Default for RaceOptions {
    fn default() -> Self {
        Self { star_level: 1, pro_mode: false, head_camera: false, realistic_damage: true }
    }
}

/// The career's state between events.
/// The off-road past of the engineer's lines `dirtsave_check` and
/// `dirtsave_sponsor`, with extra content (row 832): each step follows the
/// one before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum OffRoad {
    /// Not asked: a career without extra content, or begun before this.
    #[default]
    Unasked,
    No,
    Yes,
    /// The engineer has spoken of it.
    Noted,
    /// It brought its sponsor.
    Sponsor,
    /// The engineer has spoken of that too.
    Told,
}

impl OffRoad {
    pub const ALL: [Self; 6] = [Self::Unasked, Self::No, Self::Yes, Self::Noted, Self::Sponsor, Self::Told];

    /// The recording that waits for the engineer, of `00_garage`, and the
    /// step it leads to.
    pub fn line(self) -> Option<(&'static str, Self)> {
        match self {
            Self::Yes => Some(("dirtsave_check", Self::Noted)),
            Self::Sponsor => Some(("dirtsave_sponsor", Self::Told)),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Career {
    /// The first race was finished (profile value `done_first_career_race`,
    /// 0x4C7250 / 0x4C72C0) [V]: until then GRID World starts that race.
    pub first_race_done: bool,
    /// The garage's scenes that have played (the `presented_*` flags); `None`
    /// from a save written before them ([`Career::ensure_scenes`]).
    pub presented: Option<BTreeSet<GarageScene>>,
    /// Whether `presented` knows the licences' scenes; not in a save written
    /// before those ([`Career::ensure_scenes`]).
    pub licence_scenes: bool,
    pub race_options: RaceOptions,
    pub off_road: OffRoad,
    /// Bank balance (main_career +0x15EC) [V].
    pub money: i64,
    /// Reputation per region: europe, united_states, japan, international,
    /// le_mans (main_career +0x15F4) [V].
    pub reputation: [i64; 5],
    /// Most recent regional promotion, for the Last Licence loading fact.
    pub last_licence_region: Option<Region>,
    /// Season number, starting at 1 (main_career +0x1680) [V].
    pub season_number: i32,
    /// The own team exists (founded when the bank reaches
    /// `start_race_team`, 0x674610) [V].
    pub team_founded: bool,
    pub team_name: String,
    /// Chosen in the livery designer; `None` until then.
    pub team_livery: Option<TeamLivery>,
    pub cars: Vec<OwnedCar>,
    /// Cars of the team that the game does not offer now: extra content is off
    /// ([`Self::park_cars`]).
    pub parked_cars: Vec<OwnedCar>,
    /// The car won in a head-to-head that the garage has not shown yet (the
    /// payout record's vehicle, +0x84) [V].
    pub car_won: Option<i32>,
    pub team_mate: Option<HiredTeamMate>,
    /// Signing fees paid in total (+0xA10) [V].
    pub team_mate_spending: i64,
    /// The money the team earned this season (the bank's "Season's Earnings"):
    /// what its Team Rankings entry gets, so nothing from an offer before the
    /// team exists nor from the one that founds it [V]. `end_season` clears it.
    pub season_earnings: i64,
    /// Own events won this season ([`SeasonTotals`]) [I].
    pub season_event_wins: u32,
    /// Reputation earned this season ([`SeasonTotals`]) [I].
    pub season_reputation: i64,
    /// The last ended season's figures, for `season_start_info` [I].
    pub previous_totals: SeasonTotals,
    /// Received sponsor offers (`event_sponsor_offer.id`), in arrival order.
    pub sponsor_offers: Vec<i32>,
    /// Those the Sponsors page has listed: no longer marked as new
    /// [AUTHORED: when the original takes the mark off is not known].
    pub sponsors_seen: BTreeSet<i32>,
    pub major_sponsor: Option<i32>,
    pub minor_sponsors: [Option<i32>; MINOR_SLOTS],
    /// Remaining reputation pot per event id (0x65F130 records) [V].
    pub reputation_pots: BTreeMap<i32, i64>,
    /// Completed driver offers (`driver_offer.id`).
    pub completed_offers: BTreeSet<i32>,
    /// The `driver_offer.order_index` each of the three offer slots shows (US,
    /// Europe, Japan; saved by the original as well) [V 0x651480]. `None`: a
    /// save from before the port kept them ([`Career::offer_slot`]).
    pub offer_slots: Option<[i32; 3]>,
    /// The drivers that can be hired now, in the original's order (the career
    /// unit's first list) [V]: a licence adds the `can_be_hired` drivers of its
    /// rank and region (0x662AB0), hiring takes one out, and a replaced team
    /// mate goes to the end.
    pub team_mate_pool: Vec<i32>,
    /// Events finished at least once, with the best 0-based result.
    pub event_results: BTreeMap<i32, usize>,
    /// The player's wins of each event that has a Hall of Fame (the save
    /// keeps them per event, 0x601330 / 0x611690) [D].
    pub event_wins: BTreeMap<i32, u32>,
    /// The current season's counted entries (profile +0x1620, at most 5)
    /// [V 0x6427A0]: own events and driver offers finished while the team is
    /// active.
    pub season: Vec<SeasonEntry>,
    /// The previous season (+0x1650) [V].
    pub previous_season: Vec<SeasonEntry>,
    /// Le Mans refused this season (+0x164C) [V].
    pub lemans_refused: bool,
    /// Head-to-head events made available (0x656D40 -> 0x64EA20) [V].
    pub head_to_heads: BTreeSet<i32>,
    /// The final (International) head-to-head was won (profile +0x89) [V].
    pub game_completed: bool,
    /// The disciplines (`discipline.name_string_id`) whose film the player has seen (the
    /// original's `Videos` list, 0x631610) [V].
    pub films_seen: BTreeSet<String>,
    pub races_won: i32,
    pub races_lost: i32,
    /// Races the player ended with a wrecked car (race history +0x54, 0x60F950): earlier
    /// wrecks for the race engineer's `terminalDamageCount`. [I] The original also counts
    /// races outside the career.
    pub wrecked_races: u32,
    /// Races driven per `track_model` (the per-layout record 0x4F8B30 +8,
    /// incremented after every race at 0x61017D) [V]: the race draw's key
    /// on a repeated event.
    pub layout_races: BTreeMap<i32, u32>,
    /// The eBay used-car market (`EBAY_MANAGER_SAVE`, docs/CAREER_RESEARCH.md §13).
    pub ebay: super::ebay::Ebay,
    /// The season leaderboards (career +0xB0, docs/CAREER_RESEARCH.md §7).
    pub leaderboards: super::leaderboard::Leaderboards,
    /// The guest group is due in own-team events of this career rank
    /// (profile +0x10 + rank index) [V 0x649B70].
    pub guests_due: [bool; 4],
    /// The guest group's team has raced in a finished event of this rank
    /// (profile +0x14 + rank index) [V 0x649B70].
    pub guests_raced: [bool; 4],
    /// The player's livery on each team car model (vehicle id -> livery
    /// number), kept only for a livery a mod supplies (docs/MODS.md
    /// section 5). [AUTHORED] port addition: the original has no mods;
    /// without an entry the player races in the team livery.
    pub mod_liveries: BTreeMap<i32, usize>,
    /// What the guide's voice remembers (docs/CAREER_GUIDE_SPEECH.md).
    pub guide: super::guide::Memory,
}

/// What the leaderboard's Hire driver button does ([`Career::leaderboard_hire`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaderboardHire {
    Unavailable,
    Rejected,
    InsufficientFunds,
    Hire,
}

/// A camera tour of the garage that plays once as the player enters the career
/// (`StateGarageEntryPresentation`, states.xml), in the order they are asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GarageScene {
    /// After the first race.
    FirstGarage,
    /// The founded team's first car, after its name was typed.
    NewCar,
    /// The first Pro licence.
    SecondGarage,
    ThirdGarage,
    /// The car of a won head-to-head ([`Career::car_won`]), after each.
    CarWon,
    /// The first sponsor offers.
    FirstSponsor,
    /// The podium's International box comes into sight, with the fourth licence.
    InternationalShown,
    /// A licence's box on the podium opens.
    EuropePro,
    UsaPro,
    JapanPro,
    EuropeExpert,
    UsaExpert,
    JapanExpert,
    International,
}

impl GarageScene {
    pub const ALL: [Self; 14] = [
        Self::FirstGarage,
        Self::NewCar,
        Self::SecondGarage,
        Self::ThirdGarage,
        Self::CarWon,
        Self::FirstSponsor,
        Self::InternationalShown,
        Self::EuropePro,
        Self::UsaPro,
        Self::JapanPro,
        Self::EuropeExpert,
        Self::UsaExpert,
        Self::JapanExpert,
        Self::International,
    ];

    /// The save's word for it.
    pub fn flag(self) -> &'static str {
        match self {
            Self::FirstGarage => "first_garage",
            Self::NewCar => "new_car",
            Self::SecondGarage => "second_garage",
            Self::ThirdGarage => "third_garage",
            Self::CarWon => "car_won",
            Self::FirstSponsor => "first_sponsor",
            Self::InternationalShown => "international_shown",
            Self::EuropePro => "europe_pro",
            Self::UsaPro => "usa_pro",
            Self::JapanPro => "japan_pro",
            Self::EuropeExpert => "europe_expert",
            Self::UsaExpert => "usa_expert",
            Self::JapanExpert => "japan_expert",
            Self::International => "international",
        }
    }

    /// The licence whose box on the podium the scene shows: its region and
    /// rank (`StateNewPodiumLevelPresentation`) [D].
    pub fn licence(self) -> Option<(Region, usize)> {
        Some(match self {
            Self::EuropePro => (Region::Europe, 1),
            Self::UsaPro => (Region::UnitedStates, 1),
            Self::JapanPro => (Region::Japan, 1),
            Self::EuropeExpert => (Region::Europe, 2),
            Self::UsaExpert => (Region::UnitedStates, 2),
            Self::JapanExpert => (Region::Japan, 2),
            Self::InternationalShown | Self::International => (Region::International, 3),
            _ => return None,
        })
    }

    /// The event of the garage's animation bank that plays it [D].
    pub fn animation(self) -> &'static str {
        match self {
            Self::FirstGarage | Self::SecondGarage | Self::ThirdGarage => "introduction",
            Self::NewCar | Self::CarWon => "car_unlock",
            Self::FirstSponsor => "first_sponsor",
            Self::InternationalShown => "pan_02",
            _ => "pan_01",
        }
    }
}

impl Career {
    /// A new career: `start_money` is not given; the player starts with no
    /// money and no team and earns it with driver offers (0x674610) [V].
    pub fn new() -> Self {
        Self {
            first_race_done: false,
            presented: Some(BTreeSet::new()),
            licence_scenes: true,
            race_options: RaceOptions::default(),
            off_road: OffRoad::default(),
            money: 0,
            reputation: [0; 5],
            last_licence_region: None,
            season_number: 1,
            team_founded: false,
            team_name: String::new(),
            team_livery: None,
            cars: Vec::new(),
            parked_cars: Vec::new(),
            team_mate: None,
            team_mate_spending: 0,
            season_earnings: 0,
            season_event_wins: 0,
            season_reputation: 0,
            previous_totals: SeasonTotals::default(),
            sponsor_offers: Vec::new(),
            sponsors_seen: BTreeSet::new(),
            major_sponsor: None,
            minor_sponsors: [None; MINOR_SLOTS],
            reputation_pots: BTreeMap::new(),
            completed_offers: BTreeSet::new(),
            offer_slots: Some([0; 3]),
            team_mate_pool: Vec::new(),
            event_results: BTreeMap::new(),
            event_wins: BTreeMap::new(),
            season: Vec::new(),
            previous_season: Vec::new(),
            lemans_refused: false,
            guests_due: [false; 4],
            guests_raced: [false; 4],
            mod_liveries: BTreeMap::new(),
            head_to_heads: BTreeSet::new(),
            car_won: None,
            game_completed: false,
            films_seen: BTreeSet::new(),
            races_won: 0,
            races_lost: 0,
            wrecked_races: 0,
            layout_races: BTreeMap::new(),
            ebay: super::ebay::Ebay::new(),
            leaderboards: Default::default(),
            guide: Default::default(),
        }
    }

    /// Anything earned or owned: a save from before the first race existed
    /// in the port must not send its player back to it (AUTHORED).
    pub(super) fn has_progress(&self) -> bool {
        self.money != 0
            || self.team_founded
            || self.reputation.iter().any(|&r| r != 0)
            || self.races_won + self.races_lost > 0
            || !(self.cars.is_empty() && self.completed_offers.is_empty() && self.event_results.is_empty()
                && self.layout_races.is_empty())
    }

    /// Counts one race driven on a layout (0x61017D) [V].
    pub fn count_race(&mut self, track_model_id: i32) {
        *self.layout_races.entry(track_model_id).or_default() += 1;
    }

    /// Total reputation: the sum of the five region values (0x62C4A0) [V].
    pub fn total_reputation(&self) -> i64 {
        self.reputation.iter().sum()
    }

    /// The rank index (0 rookie .. 3 international) in a region (0x639150)
    /// [V]: the highest of the first three ranks whose threshold the region's
    /// reputation reaches; international (3) when the total reaches its
    /// threshold.
    pub fn rank(&self, catalogue: &Catalogue, region: Region) -> usize {
        let thresholds: Vec<i64> = catalogue.ranks.iter().map(|r| r.reputation_to_unlock).collect();
        if thresholds.len() > 3 && self.total_reputation() >= thresholds[3] {
            return 3;
        }
        if matches!(region, Region::LeMans | Region::International | Region::Extra) {
            return 0;
        }
        let rep = self.reputation[region as usize];
        (0..3.min(thresholds.len()))
            .rev()
            .find(|&i| rep >= thresholds[i])
            .unwrap_or(0)
    }

    /// The overall rank: international by the total, else the best of the
    /// three home regions [V].
    pub fn overall_rank(&self, catalogue: &Catalogue) -> usize {
        [Region::Europe, Region::UnitedStates, Region::Japan]
            .into_iter()
            .map(|r| self.rank(catalogue, r))
            .max()
            .unwrap_or(0)
    }

    /// AddMoney (0x674610) [V]: credits the bank; while the player has no
    /// team, reaching `start_race_team` (40,000) spends it to found the team,
    /// which also brings rookie licences in the three regions and the free
    /// `initial_vehicle_id` car (0x66F640, 0x656100). Returns true when the
    /// team was founded by this credit.
    pub fn add_money(&mut self, catalogue: &Catalogue, amount: i64) -> bool {
        self.money += amount;
        if !self.team_founded && self.money >= catalogue.start_money {
            self.money -= catalogue.start_money;
            self.team_founded = true;
            self.ensure_leaderboards(catalogue);
            self.leaderboards.add_player_team();
            // 0x66F640: the rookie licences, in this order [V].
            for region in [Region::Europe, Region::Japan, Region::UnitedStates] {
                self.open_team_mates(catalogue, 0, region);
            }
            if !self.cars.iter().any(|c| c.vehicle_id == catalogue.initial_vehicle_id) {
                self.cars.push(OwnedCar {
                    vehicle_id: catalogue.initial_vehicle_id,
                    livery: 0,
                    race_wins: 0,
                    event_wins: 0,
                    major_crashes: 0,
                    odometer_m: 0.0,
                    paid: 0,
                    carry: Default::default(),
                });
            }
            return true;
        }
        false
    }

    /// The drivers of one licence join the pool in table order (0x662AB0).
    fn open_team_mates(&mut self, catalogue: &Catalogue, rank: usize, region: Region) {
        let hired = self.team_mate.as_ref().map(|t| t.driver_id);
        for h in &catalogue.hireable {
            if catalogue.rank_index(h.rank_id) == Some(rank)
                && h.region_id == region.id()
                && Some(h.driver_id) != hired
                && !self.team_mate_pool.contains(&h.driver_id)
            {
                self.team_mate_pool.push(h.driver_id);
            }
        }
    }

    /// What the original keeps from the first day and older saves of the port
    /// may lack: the leaderboards, the offer slots and the pool of team mates.
    /// The player's place counts all the reputation ever earned [V], also
    /// what an older save left out from before the team.
    pub fn ensure_leaderboards(&mut self, catalogue: &Catalogue) {
        let earned = self.total_reputation().clamp(0, u32::MAX as i64) as u32;
        let lb = &mut self.leaderboards;
        if lb.drivers.is_empty() {
            *lb = super::leaderboard::Leaderboards::new(catalogue);
            if self.team_founded {
                lb.add_player_team();
            }
        }
        if self.offer_slots.is_none() {
            if let Some(e) = lb.drivers.iter_mut().find(|e| e.id == super::leaderboard::PLAYER) {
                e.value = e.value.max(earned);
            }
            self.offer_slots = Some(self.shown_offer_slots(catalogue));
        }
        if self.team_founded && self.team_mate_pool.is_empty() {
            for region in [Region::Europe, Region::Japan, Region::UnitedStates] {
                for rank in 0..=self.rank(catalogue, region) {
                    self.open_team_mates(catalogue, rank, region);
                }
            }
            if self.overall_rank(catalogue) == 3 {
                self.open_all_team_mates(catalogue);
            }
        }
    }

    /// The first rank-3 licence brings every rank in every region (0x669060)
    /// [V].
    fn open_all_team_mates(&mut self, catalogue: &Catalogue) {
        for region in 1..=5 {
            for rank in 0..4 {
                if let Ok(region) = Region::from_id(region) {
                    self.open_team_mates(catalogue, rank, region);
                }
            }
        }
    }

    /// Adds an event's or offer's reputation and money to the leaderboards
    /// (0x665560 / 0x665890), before the money reaches the bank [V].
    fn update_leaderboards(
        &mut self,
        catalogue: &Catalogue,
        payout: &Payout,
        team_mate_reputation: Option<i64>,
        drivers_only: bool,
        le_mans: bool,
    ) {
        self.ensure_leaderboards(catalogue);
        let clamp = |v: i64| v.clamp(0, u32::MAX as i64) as u32;
        let team_mate = self
            .team_mate
            .as_ref()
            .zip(team_mate_reputation)
            .map(|(t, rep)| (t.driver_id, clamp(rep)));
        self.leaderboards.update(
            catalogue,
            super::leaderboard::Update {
                reputation: clamp(payout.reputation()),
                money: clamp(payout.money()),
                team_mate,
                drivers_only,
                le_mans,
            },
        );
    }

    /// The licence countdown (+0x1694) [V 0x66B1D0]: 7 at the start, one
    /// less for each regional pro or expert licence, 0 with the Global Race
    /// Permit. Reputation never falls, so it follows from the reputation.
    pub fn licence_countdown(&self, catalogue: &Catalogue) -> i32 {
        if self.overall_rank(catalogue) == 3 {
            return 0;
        }
        let earned: usize = [Region::Europe, Region::UnitedStates, Region::Japan]
            .into_iter()
            .map(|r| self.rank(catalogue, r).min(2))
            .sum();
        7 - earned as i32
    }

    /// Promotion licences earned after the three starter licences.
    pub fn licences(&self, catalogue: &Catalogue) -> i32 {
        7 - self.licence_countdown(catalogue)
    }

    /// The display count includes the three licences granted at team founding.
    pub fn licences_held(&self, catalogue: &Catalogue) -> i32 {
        if self.team_founded { 10 - self.licence_countdown(catalogue) } else { 0 }
    }

    fn add_reputation(&mut self, catalogue: &Catalogue, region: Region, amount: i64) {
        let before = self.rank(catalogue, region);
        self.reputation[region as usize] += amount;
        let after = self.rank(catalogue, region);
        if after > before {
            // 0x66B1D0: the new licence's drivers can be hired and the
            // region's offer slot starts at its new tier's first offer; the
            // top rank does so for every region [V].
            if self.team_founded && after == 3 {
                self.open_all_team_mates(catalogue);
            } else if self.team_founded {
                for rank in before + 1..=after {
                    self.open_team_mates(catalogue, rank, region);
                }
            }
            let mut slots = self.offer_slots.unwrap_or_default();
            match region {
                _ if after == 3 => slots = [0; 3],
                Region::UnitedStates => slots[0] = 0,
                Region::Europe => slots[1] = 0,
                Region::Japan => slots[2] = 0,
                Region::International | Region::LeMans | Region::Extra => {}
            }
            self.offer_slots = Some(slots);
        }
        if (1..=2).contains(&after) && after > before {
            self.last_licence_region = Some(region);
        }
    }

    /// Locale key for the most recent licence. Older saves can recover a
    /// regional promotion if only one region has any promotion licences.
    pub fn last_licence_key(&self, catalogue: &Catalogue) -> Option<String> {
        if !self.team_founded {
            return None;
        }
        match self.overall_rank(catalogue) {
            0 => Some("license_rookie".into()),
            3 => Some("license_international".into()),
            _ => {
                let region = self.last_licence_region.or_else(|| {
                    let mut promoted = [Region::Europe, Region::UnitedStates, Region::Japan]
                        .into_iter().filter(|&region| self.rank(catalogue, region) != 0);
                    let only = promoted.next()?;
                    promoted.next().is_none().then_some(only)
                })?;
                let tier = match self.rank(catalogue, region) {
                    1 => "pro",
                    2 => "expert",
                    _ => return None,
                };
                Some(format!("license_{tier}_{}", region.key()))
            }
        }
    }

    /// Garages: 1, 2 after the first licence, 3 after the fourth (0x4DA640)
    /// [V].
    pub fn garages(&self, catalogue: &Catalogue) -> i32 {
        match self.licence_countdown(catalogue) {
            c if c <= 3 => 3,
            c if c < 7 => 2,
            _ => 1,
        }
    }

    /// Whether a tier's events can be entered by the own team. [I] A
    /// regional tier needs the region's rank, the International tier the
    /// overall rank 3, the Le Mans tiers a pending Le Mans entry (0x58A200).
    /// The tier availability code (0x6766B0) was not fully traced.
    pub fn tier_open(&self, catalogue: &Catalogue, tier_id: i32) -> bool {
        let Some(tier) = catalogue.tier(tier_id) else {
            return false;
        };
        if tier.driver_offers || !self.team_founded {
            return false;
        }
        let need = (tier.rank_id - 1).max(0) as usize;
        match tier.region {
            Region::International => self.overall_rank(catalogue) == 3,
            Region::LeMans => {
                self.season_state() == SeasonState::LeMansPending
                    && self.overall_rank(catalogue) >= need
            }
            Region::Extra => true,
            region => self.rank(catalogue, region) >= need,
        }
    }

    /// Whether an event can be entered now: its tier is open and, for a
    /// head-to-head, every other event of the tier was won (0x656D40) [V; I
    /// "won" for the event record field +0x64].
    pub fn event_open(&self, catalogue: &Catalogue, event_id: i32) -> bool {
        let Some(event) = catalogue.event(event_id) else {
            return false;
        };
        self.tier_open(catalogue, event.tier_id)
            && (!event.head_to_head || self.head_to_heads.contains(&event_id))
    }

    /// How many difficulty levels the Race Options offer, the
    /// `unlockedDifficulty` data of every ScreenPreEventOptions screen,
    /// career and Race Day alike (0x52EAE0 shows Ninja when 0x657280
    /// returns more than 5) [V]: 5 (Basic..Extreme), and 6 (Ninja) once the
    /// head-to-head under key (3, 3) of the career's head-to-head map +0x74
    /// was won (record +0x64). The key is (rank index, region index), so
    /// (3, 3) is the top rank's International tier (0x4DD090 fills the map
    /// with ranks 0..2 for the three regions) [V].
    pub fn unlocked_difficulties(&self, catalogue: &Catalogue) -> usize {
        let top = catalogue.ranks.iter().map(|r| r.id).max();
        let won = catalogue
            .tiers
            .iter()
            .filter(|t| !t.driver_offers && t.region == Region::International && Some(t.rank_id) == top)
            .flat_map(|t| catalogue.tier_events(t.id))
            .filter(|e| e.head_to_head)
            .any(|e| self.event_results.get(&e.id) == Some(&0));
        5 + usize::from(won)
    }

    /// The driver-offer tier of a slot (0 US, 1 Europe, 2 Japan by
    /// `tier.order_index`): the player's rank in that region, the
    /// International offer tiers at the top rank (0x651480, 0x6516A0) [V].
    fn offer_tier<'a>(&self, catalogue: &'a Catalogue, slot: usize) -> Option<&'a super::data::Tier> {
        let international = self.overall_rank(catalogue) == 3;
        catalogue.tiers.iter().find(|t| {
            t.driver_offers
                && t.order_index == slot as i32
                && match t.region {
                    Region::LeMans => false,
                    Region::International => international && t.rank_id == 4,
                    region => !international && t.rank_id as usize == self.rank(catalogue, region) + 1,
                }
        })
    }

    /// The offer a slot shows: its tier's offer at the slot's `order_index`,
    /// of any kind (a time trial or a speed test takes its turn like a race
    /// offer), or the first one past the end (0x650FA0, 0x651920) [V].
    fn offer_slot<'a>(&self, catalogue: &'a Catalogue, slot: usize) -> Option<&'a super::data::DriverOffer> {
        let tier = self.offer_tier(catalogue, slot)?;
        let mut offers: Vec<_> = catalogue.driver_offers.values().filter(|o| o.tier_id == tier.id).collect();
        offers.sort_by_key(|o| (o.order_index, o.id));
        match self.offer_slots {
            Some(slots) => offers.iter().find(|o| o.order_index == slots[slot]),
            // An older save of the port: the first offer not driven yet.
            None => offers.iter().find(|o| !self.completed_offers.contains(&o.id)),
        }
        .or(offers.first())
        .copied()
    }

    /// A slot moves to the next offer of its tier, after the last one back to
    /// the first (0x651920) [V].
    fn advance_offer_slot(&mut self, catalogue: &Catalogue, slot: usize) {
        let mut slots = self.shown_offer_slots(catalogue);
        slots[slot] += 1;
        self.offer_slots = Some(slots);
        self.offer_slots = Some(self.shown_offer_slots(catalogue));
    }

    fn shown_offer_slots(&self, catalogue: &Catalogue) -> [i32; 3] {
        std::array::from_fn(|slot| self.offer_slot(catalogue, slot).map_or(0, |o| o.order_index))
    }

    /// The driver offers on show (0x651480) [V]: one per slot, so three, in
    /// the order US, Europe, Japan.
    pub fn driver_offers_shown(&self, catalogue: &Catalogue) -> Vec<i32> {
        (0..3).filter_map(|slot| Some(self.offer_slot(catalogue, slot)?.id)).collect()
    }

    /// The season state (0x62C140) [V].
    pub fn season_state(&self) -> SeasonState {
        match (self.season.len(), self.lemans_refused) {
            (0..=3, _) => SeasonState::Running,
            (4, false) => SeasonState::LeMansPending,
            _ => SeasonState::Ended,
        }
    }

    /// The current season's figures.
    pub fn season_totals(&self) -> SeasonTotals {
        SeasonTotals {
            event_wins: self.season_event_wins,
            money: self.season_earnings,
            reputation: self.season_reputation,
        }
    }

    /// The Le Mans driver offers on show while Le Mans is pending (0x651A10)
    /// [V]: three slots by `tier.order_index`, each from the `le_mans`
    /// driver-offer tier of rank `overall rank + 1` (rank 1 when there is
    /// none), its first offer by `driver_offer.order_index`. [I] A driven
    /// offer is not skipped: each tier has one offer, offered again every
    /// season.
    pub fn lemans_offers_shown(&self, catalogue: &Catalogue) -> Vec<i32> {
        if self.season_state() != SeasonState::LeMansPending {
            return Vec::new();
        }
        let rank = self.overall_rank(catalogue) as i32 + 1;
        let mut shown = Vec::new();
        for slot in 0..3 {
            let in_slot = |rank_id: i32| {
                catalogue.tiers.iter().find(|t| {
                    t.driver_offers && t.region == Region::LeMans && t.order_index == slot && t.rank_id == rank_id
                })
            };
            let Some(tier) = in_slot(rank).or_else(|| in_slot(1)) else {
                continue;
            };
            if let Some(o) = catalogue
                .driver_offers
                .values()
                .filter(|o| o.tier_id == tier.id)
                .min_by_key(|o| (o.order_index, o.id))
            {
                shown.push(o.id);
            }
        }
        shown
    }

    /// Counts a finished event or offer into the season, only while the own
    /// team is active and the season has room (0x6427A0, 0x67BF2D) [V].
    pub fn count_in_season(&mut self, entry: SeasonEntry) {
        if self.team_founded && self.season.len() < 5 {
            self.season.push(entry);
        }
    }

    /// Refuses Le Mans: the season ends (0x4DBAD0) [V].
    pub fn refuse_lemans(&mut self) {
        self.lemans_refused = true;
    }

    /// Ends an ended season (0x4DBB20, 0x656760) [V]: archives it and
    /// increments the season number. Money, reputation and event
    /// availability are not reset [V by absence]. Every offer slot moves on.
    /// Returns false when the season has not ended.
    pub fn end_season(&mut self, catalogue: &Catalogue) -> bool {
        if self.season_state() != SeasonState::Ended {
            return false;
        }
        self.previous_season = std::mem::take(&mut self.season);
        self.previous_totals = self.season_totals();
        self.lemans_refused = false;
        self.season_earnings = 0;
        self.season_event_wins = 0;
        self.season_reputation = 0;
        self.season_number += 1;
        self.leaderboards.end_season();
        for slot in 0..3 {
            self.advance_offer_slot(catalogue, slot);
        }
        true
    }

    /// Makes a tier's head-to-head available when every other event of the
    /// tier has been won (0x656D40) [V; I "won"].
    fn update_head_to_head(&mut self, catalogue: &Catalogue, tier_id: i32) {
        let events = catalogue.tier_events(tier_id);
        let won = events
            .iter()
            .filter(|e| !e.head_to_head)
            .all(|e| self.event_results.get(&e.id) == Some(&0));
        if won {
            for e in events.iter().filter(|e| e.head_to_head) {
                self.head_to_heads.insert(e.id);
            }
        }
    }

    /// Sets aside the team's cars that `catalogue` does not sell, which only the
    /// extra content brings (`crate::extra_content`), and takes back those it
    /// sells again: turning that setting off and on loses no car. A listing of a
    /// car set aside ends without a sale.
    pub fn park_cars(&mut self, catalogue: &Catalogue) {
        let sold = |c: &OwnedCar| catalogue.vehicles.get(&c.vehicle_id).is_some_and(|v| v.purchasable);
        let (back, mut parked): (Vec<_>, Vec<_>) = std::mem::take(&mut self.parked_cars).into_iter().partition(sold);
        let (mut cars, gone): (Vec<_>, Vec<_>) = std::mem::take(&mut self.cars).into_iter().partition(sold);
        self.ebay.listings.retain(|l| !gone.iter().any(|c| c.vehicle_id == l.vehicle_id));
        cars.extend(back);
        parked.extend(gone);
        (self.cars, self.parked_cars) = (cars, parked);
    }

    /// 0x65AD90 [V]: every `purchasable` vehicle the team does not own joins
    /// the garage at no cost, with a fresh record (history zero). Returns the
    /// vehicles added, in table order. AUTHORED: livery 0 (the original
    /// touches no livery). Not ported: the bonus unlocks it also runs
    /// (0x65ABE0, `bonus_vehicle_unlock`), whose ids are filled at run time.
    pub fn unlock_all_cars(&mut self, catalogue: &Catalogue) -> Vec<i32> {
        let mut added = Vec::new();
        for v in catalogue.vehicles.values() {
            if v.purchasable && !self.cars.iter().any(|c| c.vehicle_id == v.id) {
                self.cars.push(OwnedCar {
                    vehicle_id: v.id,
                    livery: 0,
                    race_wins: 0,
                    event_wins: 0,
                    major_crashes: 0,
                    odometer_m: 0.0,
                    paid: 0,
                    carry: Default::default(),
                });
                added.push(v.id);
            }
        }
        added
    }

    /// Hands over the prize of a head-to-head ([`Prize`]); the money comes with
    /// the payout. The table's sums are far above the prizes, so it is an extra.
    fn win_prize(&mut self, catalogue: &Catalogue, event_id: i32) -> Option<Prize> {
        let &(vehicle_id, amount) = catalogue.head_to_head_rewards.get(&event_id)?;
        // The model counts: the database has some cars twice.
        let stem = |id| catalogue.vehicles.get(id).map(|v| &v.stem);
        let model = stem(&vehicle_id)?;
        if self.cars.iter().chain(&self.parked_cars).any(|c| stem(&c.vehicle_id) == Some(model)) {
            return Some(Prize::Money { vehicle_id, amount });
        }
        self.cars.push(OwnedCar {
            vehicle_id,
            livery: 0,
            race_wins: 0,
            event_wins: 0,
            major_crashes: 0,
            odometer_m: 0.0,
            paid: 0,
            carry: Default::default(),
        });
        self.car_won = Some(vehicle_id);
        Some(Prize::Car(vehicle_id))
    }

    /// Buys a car: `purchase_price` from the bank (0x65F652) [V]. The car
    /// must be `purchasable`.
    pub fn buy_car(&mut self, catalogue: &Catalogue, vehicle_id: i32) -> Result<(), String> {
        let v = catalogue
            .vehicles
            .get(&vehicle_id)
            .ok_or(format!("vehicle {vehicle_id} absent"))?;
        if !v.purchasable {
            return Err(format!("{} is not for sale", v.stem));
        }
        if self.money < v.purchase_price {
            return Err("insufficient funds".into());
        }
        self.money -= v.purchase_price;
        self.cars.push(OwnedCar {
            vehicle_id,
            livery: 0,
            race_wins: 0,
            event_wins: 0,
            major_crashes: 0,
            odometer_m: 0.0,
            paid: v.purchase_price,
            carry: Default::default(),
        });
        Ok(())
    }

    /// Counts a career race into an owned car's history: the metres driven,
    /// a win and a wreck. False when the team does not own the car.
    pub fn record_race(&mut self, vehicle_id: i32, distance_m: f64, won: bool, wrecked: bool) -> bool {
        let Some(car) = self.cars.iter_mut().find(|c| c.vehicle_id == vehicle_id) else {
            return false;
        };
        car.odometer_m += distance_m;
        car.race_wins += u32::from(won);
        car.major_crashes += u32::from(wrecked);
        true
    }

    /// Counts an event win into the car that drove it.
    pub fn record_event_win(&mut self, vehicle_id: i32) {
        if let Some(car) = self.cars.iter_mut().find(|c| c.vehicle_id == vehicle_id) {
            car.event_wins += 1;
        }
    }

    /// 0x60F950 [D]: a race end in an owned car's team livery adds the
    /// race's distance and terminal damage to that car's carried wear
    /// (career/carry.rs). False when the team does not own the car.
    pub fn record_carried_wear(&mut self, vehicle_id: i32, distance_m: f32, terminal_damage: u32) -> bool {
        let Some(car) = self.cars.iter_mut().find(|c| c.vehicle_id == vehicle_id) else {
            return false;
        };
        car.carry.record_race(distance_m, terminal_damage);
        true
    }

    /// 0x60F950 [D]: a race end packs the player's deformation body
    /// (0x98A5E0) into the owned car's vehicle history, whatever the livery.
    /// False when the team does not own the car.
    pub fn record_deformation(&mut self, vehicle_id: i32, snapshot: super::carry::Snapshot) -> bool {
        let Some(car) = self.cars.iter_mut().find(|c| c.vehicle_id == vehicle_id) else {
            return false;
        };
        car.carry.deformation = Some(snapshot);
        true
    }

    /// Whether the team may sell a car, to the dealer or on eBay: never its
    /// last one (`can_sell_vehicle` 0x500910, 0x4D5530, popup
    /// `cant_sell_last_vehicle`) [V; the least count, a config value, I].
    pub fn can_sell(&self) -> bool {
        self.cars.len() > 1
    }

    /// Wash Car (`wash_vehicle`, 0x4E26F0 → 0x656530) [V]: the distance since
    /// the last wash back to 0. Dents and broken parts stay.
    pub fn wash_car(&mut self, index: usize) -> Result<(), String> {
        self.cars.get_mut(index).ok_or("no such car")?.carry.wash_m = 0.;
        Ok(())
    }

    /// Sells a car for its `sale_price` ("You will receive [VALUE]") [D].
    pub fn sell_car(&mut self, catalogue: &Catalogue, index: usize) -> Result<i64, String> {
        if index >= self.cars.len() {
            return Err("no such car".into());
        }
        let car = self.cars.remove(index);
        let price = catalogue
            .vehicles
            .get(&car.vehicle_id)
            .map(|v| v.sale_price)
            .unwrap_or(0);
        self.money += price;
        Ok(price)
    }

    /// Hires a teammate for his `signing_fee` (0x6994E0) [V]; replaces the
    /// current one without refund, who can be hired again.
    pub fn hire(&mut self, driver_id: i32, signing_fee: i64, winnings_percentage: i32) -> Result<(), String> {
        if signing_fee > self.money {
            return Err("insufficient funds".into());
        }
        self.money -= signing_fee;
        self.team_mate_spending += signing_fee;
        self.team_mate_pool.retain(|&d| d != driver_id);
        let replaced = self.team_mate.replace(HiredTeamMate {
            driver_id,
            winnings_percentage,
        });
        self.team_mate_pool.extend(replaced.map(|t| t.driver_id));
        Ok(())
    }

    /// Places a received offer in a slot (`None` = major). The offer must
    /// have been received and may occupy one slot only.
    pub fn place_sponsor(&mut self, offer_id: i32, slot: Option<usize>) -> Result<(), String> {
        if !self.sponsor_offers.contains(&offer_id) {
            return Err(format!("sponsor offer {offer_id} not received"));
        }
        if slot.is_some_and(|i| i >= MINOR_SLOTS) {
            return Err("no such sponsor slot".into());
        }
        if self.major_sponsor == Some(offer_id) {
            self.major_sponsor = None;
        }
        for s in &mut self.minor_sponsors {
            if *s == Some(offer_id) {
                *s = None;
            }
        }
        match slot {
            None => self.major_sponsor = Some(offer_id),
            Some(i) => self.minor_sponsors[i] = Some(offer_id),
        }
        Ok(())
    }

    /// Each placed sponsor's objective and pay in one race (0x66DB80 per
    /// slot, 0x652010 pay) [V]: the player and the teammate are checked
    /// separately, the major slot pays double.
    pub fn sponsor_pay(&self, catalogue: &Catalogue, race: &RaceResult) -> Vec<SponsorPay> {
        let met = |who: Entrant, offer: &super::data::SponsorOffer| {
            race.order
                .iter()
                .enumerate()
                .find(|(_, c)| c.entrant == who)
                .is_some_and(|(pos, c): (usize, &Classified)| rules::sponsor_objective_met(offer, pos, c))
        };
        self.sponsor_slots()
            .filter_map(|(offer_id, major)| {
                let offer = catalogue.sponsor_offer(offer_id)?;
                let player_met = met(Entrant::Player, offer);
                let teammate_met = self.team_mate.is_some() && met(Entrant::TeamMate, offer);
                Some(SponsorPay {
                    offer_id,
                    sponsor_id: offer.sponsor_id,
                    major,
                    player_met,
                    teammate_met,
                    money: rules::sponsor_race_pay(offer, major, player_met, teammate_met),
                })
            })
            .collect()
    }

    /// Whether the teammate screen is open: from the first licence on, which
    /// brings the second garage [V recorded].
    pub fn can_hire(&self, catalogue: &Catalogue) -> bool {
        self.team_founded && self.garages(catalogue) >= 2
    }

    /// The next scene the garage has to show the player who enters the career,
    /// in the flow's order (`present_f_main_decide_*`) [D]; each plays once.
    pub fn due_scene(&self, catalogue: &Catalogue) -> Option<GarageScene> {
        GarageScene::ALL.into_iter().find(|&scene| self.scene_due(catalogue, scene))
    }

    fn scene_due(&self, catalogue: &Catalogue, scene: GarageScene) -> bool {
        let named = self.team_founded && !self.team_name.is_empty();
        !self.scene_seen(scene)
            && match scene {
                GarageScene::FirstGarage => self.first_race_done,
                // Between the name and the look of the new team.
                GarageScene::NewCar => named && self.team_livery.is_none(),
                _ if !named => false,
                GarageScene::SecondGarage => self.garages(catalogue) >= 2,
                GarageScene::ThirdGarage => self.garages(catalogue) >= 3,
                GarageScene::CarWon => self.car_won.is_some(),
                GarageScene::FirstSponsor => !self.sponsor_offers.is_empty(),
                GarageScene::InternationalShown => self.garages(catalogue) >= 3,
                GarageScene::International => self.overall_rank(catalogue) == 3,
                _ => scene.licence().is_some_and(|(region, rank)| self.rank(catalogue, region) >= rank),
            }
    }

    pub fn scene_seen(&self, scene: GarageScene) -> bool {
        self.presented.as_ref().is_some_and(|seen| seen.contains(&scene))
    }

    pub fn scene_shown(&mut self, scene: GarageScene) {
        // The one scene that can come again: the record is emptied (0x4CAE40) [V].
        if scene == GarageScene::CarWon {
            self.car_won = None;
            return;
        }
        self.presented.get_or_insert_default().insert(scene);
        self.licence_scenes |= scene.licence().is_some();
    }

    /// A save from before the scenes, or from before those of the licences:
    /// what the career has already passed does not play after the fact.
    pub fn ensure_scenes(&mut self, catalogue: &Catalogue) {
        if self.presented.is_none() {
            self.presented = Some(BTreeSet::new());
            while let Some(scene) = self.due_scene(catalogue) {
                self.scene_shown(scene);
            }
        } else if !self.licence_scenes {
            let passed: Vec<_> =
                GarageScene::ALL.into_iter().filter(|s| s.licence().is_some() && self.scene_due(catalogue, *s)).collect();
            passed.into_iter().for_each(|scene| self.scene_shown(scene));
        }
        self.licence_scenes = true;
    }

    /// Whether the way to GRID World leads over the team mate page: once,
    /// after the first Pro licence (`unlocked_first_pro_license` 0x57A280,
    /// then `force_buy_team_mates`) [V]. Not when the team has a mate, which
    /// only a save from before this rule can have.
    pub fn team_mate_due(&self, catalogue: &Catalogue) -> bool {
        !self.scene_seen(GarageScene::SecondGarage) && self.team_mate.is_none() && self.can_hire(catalogue)
    }

    /// Hires a driver of the pool by id (0x6994E0) [V].
    pub fn hire_driver(&mut self, catalogue: &Catalogue, driver_id: i32) -> Result<(), String> {
        if !self.can_hire(catalogue) {
            return Err("not ready to hire a team mate yet".into());
        }
        let h = catalogue
            .hireable
            .iter()
            .find(|h| h.driver_id == driver_id && self.team_mate_pool.contains(&driver_id))
            .ok_or(format!("driver {driver_id} cannot be hired"))?;
        self.hire(h.driver_id, h.signing_fee, h.winnings_percentage)
    }

    /// What the in-season Driver Rankings' Hire driver button
    /// (`driver_leaderboard_purchase_driver`, button4, 0x546ED0) does for
    /// the driver `driver_id` (a leaderboard id, [`super::leaderboard::PLAYER`]
    /// for the player) [V]:
    /// - [`LeaderboardHire::Unavailable`] for the player, the current team
    ///   mate (0x4D6300) and before the team takes a team mate (0x4DBE90;
    ///   [I] the port's [`Career::can_hire`]): the button is greyed and does
    ///   nothing;
    /// - [`LeaderboardHire::Rejected`] (`driver_cannot_be_hired`) unless the
    ///   driver's `can_be_hired` is set, his rank and region rows exist and
    ///   the player's rank in his region is at least his rank (0x4E1BC0);
    /// - [`LeaderboardHire::InsufficientFunds`] when the money is below his
    ///   `signing_fee` (0x4DA830);
    /// - else [`LeaderboardHire::Hire`] (`hire_confirm`, the team mate
    ///   screen with the driver chosen).
    pub fn leaderboard_hire(&self, catalogue: &Catalogue, driver_id: i32) -> LeaderboardHire {
        if driver_id == super::leaderboard::PLAYER
            || self.team_mate.as_ref().is_some_and(|t| t.driver_id == driver_id)
            || !self.can_hire(catalogue)
        {
            return LeaderboardHire::Unavailable;
        }
        let Some(h) = catalogue.hireable.iter().find(|h| h.driver_id == driver_id) else {
            return LeaderboardHire::Rejected;
        };
        // The rank as its index in the career_rank table (rookie 0).
        let rank = catalogue.ranks.iter().position(|r| r.id == h.rank_id);
        let region = Region::from_id(h.region_id).ok();
        match (rank, region) {
            (Some(rank), Some(region)) if self.rank(catalogue, region) >= rank => {}
            _ => return LeaderboardHire::Rejected,
        }
        if h.signing_fee > self.money {
            return LeaderboardHire::InsufficientFunds;
        }
        LeaderboardHire::Hire
    }

    /// The rejection popup's line (`leaderboards_driver_not_hireable_subtitle%d`,
    /// 0x547050) [V]: 1 once every licence is held (0x4DA670: countdown 0),
    /// else `draw(1, 4)`, the original's `range` (upper bound exclusive) on
    /// the career's generator.
    pub fn rejection_line(&self, catalogue: &Catalogue, draw: impl FnOnce(u32, u32) -> u32) -> u32 {
        if self.licence_countdown(catalogue) == 0 { 1 } else { draw(1, 4) }
    }

    /// The guest group races this own-team event (0x638FA0) [V]: the event
    /// tier's career rank has the group due and the primary team has not
    /// raced in a finished event of that rank yet.
    pub fn guests_due_in(&self, catalogue: &Catalogue, event_id: i32) -> bool {
        catalogue
            .event(event_id)
            .and_then(|e| catalogue.tier(e.tier_id))
            .filter(|t| t.region != Region::Extra)
            .and_then(|t| catalogue.rank_index(t.rank_id))
            .is_some_and(|r| self.guests_due[r] && !self.guests_raced[r])
    }

    /// The guest flags after a finished career event (0x649B70, called by
    /// the post-event processing 0x676C70 for events, not driver offers)
    /// [V]: the first finished event of a rank makes the group due; a later
    /// one whose field had a car of a `primary_key` team (0x647370) marks
    /// the rank raced.
    pub fn update_guests(&mut self, catalogue: &Catalogue, rank_id: i32, races: &[RaceResult]) {
        let Some(r) = catalogue.rank_index(rank_id) else {
            return;
        };
        if !self.guests_due[r] {
            self.guests_due[r] = true;
        } else if races.iter().flat_map(|race| &race.order).any(|c| {
            matches!(c.entrant, Entrant::Ai { team, .. } if catalogue.team_types.get(&team) == Some(&3))
        }) {
            self.guests_raced[r] = true;
        }
    }

    /// Takes a received offer off the car.
    pub fn remove_sponsor(&mut self, offer_id: i32) {
        if self.major_sponsor == Some(offer_id) {
            self.major_sponsor = None;
        }
        for s in &mut self.minor_sponsors {
            if *s == Some(offer_id) {
                *s = None;
            }
        }
    }

    /// The offer in designer slot `slot` ([`SPONSOR_SLOTS`] order).
    pub fn slot_sponsor(&self, slot: usize) -> Option<i32> {
        match slot {
            0 => self.major_sponsor,
            n => self.minor_sponsors.get(n - 1).copied().flatten(),
        }
    }

    fn slot_mut(&mut self, slot: usize) -> Option<&mut Option<i32>> {
        match slot {
            0 => Some(&mut self.major_sponsor),
            n => self.minor_sponsors.get_mut(n - 1),
        }
    }

    /// Places a received offer in designer slot `slot` (0x4E6EE0): the
    /// slot's previous offer goes back to the available list.
    pub fn place_in_slot(&mut self, offer_id: i32, slot: usize) -> Result<(), String> {
        if slot >= SPONSOR_SLOTS {
            return Err("no such sponsor slot".into());
        }
        self.place_sponsor(offer_id, slot.checked_sub(1))
    }

    /// Empties designer slot `slot` (Remove, then the confirm's "yes":
    /// 0x522490 sets the flag that 0x509030 acts on with 0x4E4A80) [V static].
    pub fn clear_sponsor_slot(&mut self, slot: usize) {
        if let Some(s) = self.slot_mut(slot) {
            *s = None;
        }
    }

    /// Swaps two designer slots' offers, either of which may be empty
    /// (0x5317E0: two 0x4E6EE0 calls) [V static].
    pub fn swap_sponsor_slots(&mut self, a: usize, b: usize) {
        if a == b || a >= SPONSOR_SLOTS || b >= SPONSOR_SLOTS {
            return;
        }
        let (x, y) = (self.slot_sponsor(a), self.slot_sponsor(b));
        if let Some(s) = self.slot_mut(a) {
            *s = y;
        }
        if let Some(s) = self.slot_mut(b) {
            *s = x;
        }
    }

    /// The offers not on the car, best first (0x4ED0B0) [V static]: the
    /// received ones sorted by `money_reward` (comparator 0x684110, then
    /// reversed), less every placed one. [I] The original first ranks
    /// offers by a flag (+9) not identified, and breaks money ties by a
    /// string; the port keeps arrival order for ties (AUTHORED).
    pub fn available_sponsors(&self, catalogue: &Catalogue) -> Vec<i32> {
        let placed: Vec<i32> = self.sponsor_slots().map(|(o, _)| o).collect();
        let mut out: Vec<i32> = self
            .sponsor_offers
            .iter()
            .copied()
            .filter(|o| !placed.contains(o))
            .collect();
        let money = |o: &i32| catalogue.sponsor_offer(*o).map_or(-1, |s| s.money_reward);
        out.sort_by_key(|o| std::cmp::Reverse(money(o)));
        out
    }

    /// `StateApplyBestSponsor` (enter 0x509930) [V static]: with nothing
    /// on the car, the best available offer goes in the Major slot.
    /// Returns the offer placed.
    pub fn apply_best_sponsor(&mut self, catalogue: &Catalogue) -> Option<i32> {
        if self.sponsor_slots().next().is_some() {
            return None;
        }
        let best = *self.available_sponsors(catalogue).first()?;
        self.place_sponsor(best, None).ok()?;
        Some(best)
    }

    /// Whether a sponsor on the car pays only for a race without damage.
    pub fn sponsor_forbids_damage(&self, catalogue: &Catalogue) -> bool {
        use super::data::SponsorObjective::{FinishNoDamage, FinishingPlaceNoDamage};
        self.sponsor_slots()
            .filter_map(|(offer, _)| catalogue.sponsor_offer(offer))
            .any(|o| matches!(o.objective, FinishNoDamage | FinishingPlaceNoDamage))
    }

    fn sponsor_slots(&self) -> impl Iterator<Item = (i32, bool)> + '_ {
        self.major_sponsor
            .map(|o| (o, true))
            .into_iter()
            .chain(self.minor_sponsors.iter().flatten().map(|&o| (o, false)))
    }
}

impl Default for Career {
    fn default() -> Self {
        Self::new()
    }
}

/// A line of an event's Hall of Fame: a legend, or the player (`None`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FameLine {
    pub driver_id: Option<i32>,
    pub wins: u32,
}

/// An event's Hall of Fame with `wins` wins of the player's: the database's
/// legends and, once they have won it, the player, by wins, the player first
/// among equals (sort 0x622910) [D]. Empty for an event without legends.
pub fn hall_of_fame(catalogue: &Catalogue, event_id: i32, wins: u32) -> Vec<FameLine> {
    let Some(legends) = catalogue.legends.get(&event_id) else {
        return Vec::new();
    };
    let mut lines: Vec<_> = legends.iter().map(|l| FameLine { driver_id: Some(l.driver_id), wins: l.wins }).collect();
    if wins > 0 {
        lines.push(FameLine { driver_id: None, wins });
    }
    lines.sort_by_key(|l| (std::cmp::Reverse(l.wins), l.driver_id.is_some()));
    lines
}

/// Whether the player's win number `wins` of an event moves them in its Hall
/// of Fame (0x611580: their place before and after differ, and the first win
/// adds them) [D]. The page is shown only then.
pub fn hall_of_fame_moved(catalogue: &Catalogue, event_id: i32, wins: u32) -> bool {
    let place = |wins| hall_of_fame(catalogue, event_id, wins).iter().position(|l| l.driver_id.is_none());
    wins > 0 && place(wins) != place(wins - 1)
}

/// One placed sponsor's result in one race.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SponsorPay {
    pub offer_id: i32,
    pub sponsor_id: i32,
    pub major: bool,
    pub player_met: bool,
    pub teammate_met: bool,
    pub money: i64,
}

/// The money and reputation an event paid, item by item (the bank screen's
/// lines, career +0x5C..+0x70) [V].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Payout {
    /// The player's 0-based reward position (championship rank).
    pub position: Option<usize>,
    pub prize: i64,
    pub team_mate_prize: i64,
    pub team_win_bonus: i64,
    /// The races' Flashback Bonus (career +0x68, summed by 0x652200 in all
    /// five reward routines) [V].
    pub flashback_bonus: i64,
    pub sponsor_money: i64,
    pub driver_offer_wages: i64,
    pub driver_offer_bonus: i64,
    pub reputation_base: i64,
    pub reputation_bonus: i64,
    pub driver_offer_reputation: i64,
    pub region: Option<Region>,
    pub new_sponsor_offers: Vec<i32>,
    pub team_founded: bool,
    /// A head-to-head event (paid by 0x6788D0): won when `position` is 0.
    pub head_to_head: bool,
    /// Vehicles the win of an International head-to-head put in the garage
    /// ([`Career::unlock_all_cars`]).
    pub unlocked_cars: Vec<i32>,
    /// What the first win of a head-to-head brings besides, with extra content.
    pub rival_prize: Option<Prize>,
}

/// The prize of a head-to-head (`head_to_head_rewards`). The original holds the
/// table, the scene of a car won and its spoken line, but never reads the table
/// [V by absence]. AUTHORED, with extra content only: the first win gives the
/// car, or the alternative sum to a team that has the car.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prize {
    Car(i32),
    Money { vehicle_id: i32, amount: i64 },
}

impl Payout {
    pub fn money(&self) -> i64 {
        self.prize
            + self.team_mate_prize
            + self.team_win_bonus
            + self.flashback_bonus
            + self.sponsor_money
            + self.driver_offer_wages
            + self.driver_offer_bonus
            + match self.rival_prize {
                Some(Prize::Money { amount, .. }) => amount,
                _ => 0,
            }
    }

    pub fn reputation(&self) -> i64 {
        self.reputation_base + self.reputation_bonus + self.driver_offer_reputation
    }
}

/// Pays a finished career event of the own team (reward routine A,
/// 0x6779C0) [V unless marked]:
/// - standings over the races by the event's points table; the player's
///   rank is the reward position;
/// - prize money and the remaining reputation pot (then reduced by the base
///   reputation, never below `reputation_pot_min`);
/// - reputation bonus for the race settings;
/// - the teammate's share and the team win bonus;
/// - each race's sponsor objectives for the player and the teammate;
/// - each race's Flashback Bonus ([`rules::flashback_bonus`]);
/// - sponsor offers unlocked by the player's position (0x673B20).
///
/// Head-to-head events pay `prize_money_for_first` for a win and no
/// reputation (0x6788D0) [V].
///
/// Every car counts in one class here; [`apply_event_in_classes`] takes the
/// cars' vehicle classes.
pub fn apply_event(
    catalogue: &Catalogue,
    career: &mut Career,
    event_id: i32,
    races: &[RaceResult],
    settings: &RaceSettings,
) -> Result<Payout, String> {
    apply_event_in_classes(catalogue, career, event_id, races, settings, &|_| None)
}

/// [`apply_event`] with each entrant's `vehicle_class_id` (none: unknown).
///
/// Routine B (0x6781F0) pays the events of `le_mans`-region tiers (the game
/// virtual 0x69B290 tests the tier's region index 4), so the Le Mans 24 Hours
/// [V]. It differs from routine A:
/// - the player's and the teammate's positions are class positions
///   ([`rules::class_position`]) and the team win counts the class only
///   (0x660E90); routine A does the same for `use_lemans_selection` events;
/// - reputation comes from the event's whole `reputation_pot`, which is never
///   reduced;
/// - no head-to-head unlock check (0x656D40) and no call of 0x65D440.
pub fn apply_event_in_classes(
    catalogue: &Catalogue,
    career: &mut Career,
    event_id: i32,
    races: &[RaceResult],
    settings: &RaceSettings,
    class_of: &dyn Fn(Entrant) -> Option<i32>,
) -> Result<Payout, String> {
    apply_event_outcome(catalogue, career, event_id, races, settings, class_of, None, false)
}

/// [`apply_event`] for a knockout ([`super::knockout`]): `races` are the
/// player's own, and the places are the final order of the tree (0x673630)
/// instead of the points' [D].
pub fn apply_knockout(
    catalogue: &Catalogue,
    career: &mut Career,
    event_id: i32,
    races: &[RaceResult],
    settings: &RaceSettings,
    order: &[Entrant],
) -> Result<Payout, String> {
    apply_event_outcome(catalogue, career, event_id, races, settings, &|_| None, Some(order), false)
}

/// Settles completed rounds after Retire from Event. Native routine A skips
/// placement rewards when called with the retirement flag (0x677A53), then
/// still sums sponsorship and flashback bonuses (0x677F96).
pub fn apply_retired_event(
    catalogue: &Catalogue,
    career: &mut Career,
    event_id: i32,
    races: &[RaceResult],
    settings: &RaceSettings,
) -> Result<Payout, String> {
    apply_event_outcome(catalogue, career, event_id, races, settings, &|_| None, None, true)
}

#[allow(clippy::too_many_arguments)]
fn apply_event_outcome(
    catalogue: &Catalogue,
    career: &mut Career,
    event_id: i32,
    races: &[RaceResult],
    settings: &RaceSettings,
    class_of: &dyn Fn(Entrant) -> Option<i32>,
    order: Option<&[Entrant]>,
    retired: bool,
) -> Result<Payout, String> {
    let event = catalogue
        .event(event_id)
        .ok_or(format!("event {event_id} absent"))?;
    let tier = catalogue
        .tier(event.tier_id)
        .ok_or(format!("tier {} absent", event.tier_id))?;
    let mut payout = Payout {
        region: Some(tier.region),
        ..Payout::default()
    };
    // 0x676C70 → 0x649B70 after the rewards; the flags touch nothing the
    // rewards read.
    let extra = tier.region == Region::Extra;
    if !extra {
        career.update_guests(catalogue, tier.rank_id, races);
    }

    // Sponsors pay per race (0x66DB80, 0x652010) [V].
    for race in races {
        payout.sponsor_money += career
            .sponsor_pay(catalogue, race)
            .iter()
            .map(|p| p.money)
            .sum::<i64>();
        payout.flashback_bonus +=
            rules::flashback_bonus(catalogue, tier.rank_id, settings.star_level, race);
        match race.position(Entrant::Player) {
            Some(0) => career.races_won += 1,
            _ => career.races_lost += 1,
        }
    }

    if event.head_to_head {
        payout.head_to_head = true;
        // No sponsor pays for it, and a lost one pays nothing [V 0x6788D0,
        // recorded].
        payout.sponsor_money = 0;
        let won = races
            .last()
            .and_then(|r| r.order.first())
            .is_some_and(|c| c.entrant == Entrant::Player && c.finished);
        if won {
            payout.prize = event.prize_money_for_first;
            payout.position = Some(0);
            let first_win = career.event_results.insert(event.id, 0) != Some(0);
            if first_win && catalogue.extras {
                payout.rival_prize = career.win_prize(catalogue, event.id);
            }
            // The International head-to-head completes the game (+0x89) [V].
            if tier.rank_id == 4 {
                career.game_completed = true;
            }
            // 0x674810: a won head-to-head of the International region
            // (index 3) unlocks every car (0x65AD90) [V].
            if tier.region == Region::International {
                payout.unlocked_cars = career.unlock_all_cars(catalogue);
            }
        } else {
            payout.flashback_bonus = 0;
        }
        career.guide.finished(payout.position.or((!retired).then_some(1)));
        career.count_in_season(SeasonEntry::Event(event.id));
        career.season_earnings += payout.money();
        career.season_event_wins += u32::from(payout.position == Some(0));
        // 0x6788D0 calls routine A without a teammate [V].
        career.update_leaderboards(catalogue, &payout, None, false, false);
        payout.team_founded = career.add_money(catalogue, payout.money());
        return Ok(payout);
    }

    let points = catalogue
        .points
        .get(&event.points_id)
        .cloned()
        .unwrap_or_default();
    let table = match order {
        Some(order) => rules::placed(&points, order),
        None => rules::event_standings(catalogue, event_id, &points, races),
    };
    let routine_b = tier.region == Region::LeMans;
    let by_class = routine_b || event.use_lemans_selection;
    let rank_of = |who: Entrant| {
        if by_class {
            return rules::class_position(&table, who, class_of);
        }
        table
            .iter()
            .find(|s| s.entrant == who && s.races > 0)
            .map(|s| s.rank)
    };
    if !retired {
        payout.position = rank_of(Entrant::Player);
    }
    let mut team_mate_reputation = None;
    if let Some(pos) = payout.position {
        payout.prize = rules::prize(event, pos);
        let pot = if routine_b {
            event.reputation_pot
        } else {
            *career
                .reputation_pots
                .entry(event.id)
                .or_insert(event.reputation_pot)
        };
        payout.reputation_base = rules::reputation_base(&catalogue.reputation_fractions, pot, pos);
        let factor = rules::bonus_factor(catalogue, tier.rank_id, settings);
        payout.reputation_bonus = rules::reputation_bonus(payout.reputation_base, factor);
        if !routine_b {
            career.reputation_pots.insert(
                event.id,
                (pot - payout.reputation_base).max(event.reputation_pot_min),
            );
        }
        if let (Some(tm), Some(tm_pos)) = (&career.team_mate, rank_of(Entrant::TeamMate)) {
            payout.team_mate_prize =
                rules::teammate_share(rules::prize(event, tm_pos), tm.winnings_percentage);
            // The teammate's leaderboard reputation (+0x70): the pot's share
            // for their place, no bonus factor [V].
            team_mate_reputation =
                Some(rules::reputation_base(&catalogue.reputation_fractions, pot, tm_pos));
        }
        let teams = if by_class {
            rules::in_class(&table, Entrant::Player, class_of)
        } else {
            table.clone()
        };
        if rules::player_team_first(&teams) {
            payout.team_win_bonus = catalogue
                .team_win_rewards
                .get(&tier.rank_id)
                .copied()
                .unwrap_or(0);
        }
        for offer in rules::unlocked_offers(event, pos) {
            if !career.sponsor_offers.contains(&offer.id) {
                career.sponsor_offers.push(offer.id);
                payout.new_sponsor_offers.push(offer.id);
            }
        }
        // The first sponsor presentation (flow.xml
        // `*_first_sponsor_speech` → `apply_first_sponsor`) puts the best
        // offer on the car. [I] That it runs when the first offers arrive.
        if career.sponsor_offers.len() == payout.new_sponsor_offers.len() && !payout.new_sponsor_offers.is_empty() {
            career.apply_best_sponsor(catalogue);
        }
        // "An extra sponsor": it comes with the first of the others.
        if catalogue.extras
            && matches!(career.off_road, OffRoad::Yes | OffRoad::Noted)
            && !payout.new_sponsor_offers.is_empty()
            && let Some(offer) = &catalogue.off_road_offer
        {
            career.off_road = OffRoad::Sponsor;
            career.sponsor_offers.push(offer.id);
            payout.new_sponsor_offers.push(offer.id);
        }
        let best = career.event_results.entry(event.id).or_insert(pos);
        *best = (*best).min(pos);
        // 0x611580, called from both routines [D].
        if pos == 0 && catalogue.legends.contains_key(&event.id) {
            *career.event_wins.entry(event.id).or_default() += 1;
        }
        if !routine_b {
            career.update_head_to_head(catalogue, tier.id);
        }
    }
    career.guide.finished(payout.position);
    if extra {
        // AUTHORED: an extra championship pays its money and nothing else.
        payout.team_founded = career.add_money(catalogue, payout.money());
        return Ok(payout);
    }
    career.count_in_season(SeasonEntry::Event(event.id));
    career.add_reputation(catalogue, tier.region, payout.reputation());
    career.season_earnings += payout.money();
    career.season_reputation += payout.reputation();
    career.season_event_wins += u32::from(payout.position == Some(0));
    // apply_event 0x6779C0 → routine A, Le Mans 0x6781F0 → routine B [V].
    career.update_leaderboards(catalogue, &payout, team_mate_reputation, false, routine_b);
    payout.team_founded = career.add_money(catalogue, payout.money());
    Ok(payout)
}

/// Pays a driver offer for another team (0x678BD0, 0x652270) [V]:
/// - `per_race_wage` for each race the player finished (0x66DB80), whatever
///   the kind of offer;
/// - `objective_money_bonus` when the objective was met;
/// - `objective_reputation_bonus` with the race settings' bonus factor on
///   top, as an event's reputation ([`rules::reputation_bonus`]);
/// - each race's Flashback Bonus.
///
/// An offer race that was retired from pays nothing. The team rankings leave
/// out an offer driven before the team exists and the one that founds it.
/// The offer's slot moves on whether the objective was met or not, except
/// when the season waits for Le Mans or is over: its end moves every slot
/// (0x676C70, 0x656760).
pub fn apply_driver_offer(
    catalogue: &Catalogue,
    career: &mut Career,
    offer_id: i32,
    objective_met: bool,
    races: &[RaceResult],
    settings: &RaceSettings,
) -> Result<Payout, String> {
    let offer = catalogue
        .driver_offers
        .get(&offer_id)
        .ok_or(format!("driver offer {offer_id} absent"))?;
    let tier = catalogue
        .tier(offer.tier_id)
        .ok_or(format!("tier {} absent", offer.tier_id))?;
    let finished = |r: &&RaceResult| r.order.iter().any(|c| c.entrant == Entrant::Player && c.finished);
    let finished = races.iter().filter(finished).count() as i64;
    let mut payout = Payout {
        region: Some(tier.region),
        driver_offer_wages: offer.per_race_wage * finished,
        ..Payout::default()
    };
    payout.flashback_bonus = races
        .iter()
        .map(|r| rules::flashback_bonus(catalogue, tier.rank_id, settings.star_level, r))
        .sum();
    if objective_met && finished > 0 {
        payout.driver_offer_bonus = offer.objective_money_bonus;
        payout.driver_offer_reputation = rules::offer_reputation(catalogue, offer, settings);
    }
    career.ensure_leaderboards(catalogue);
    career.add_reputation(catalogue, tier.region, payout.reputation());
    career.guide.finished(races.last().and_then(|r| r.position(Entrant::Player)));
    career.completed_offers.insert(offer_id);
    career.count_in_season(SeasonEntry::DriverOffer(offer_id));
    career.season_reputation += payout.reputation();
    let had_team = career.team_founded;
    payout.team_founded = career.add_money(catalogue, payout.money());
    if had_team {
        career.season_earnings += payout.money();
    }
    career.update_leaderboards(catalogue, &payout, None, !had_team, tier.region == Region::LeMans);
    if tier.region != Region::LeMans && career.season_state() == SeasonState::Running {
        career.advance_offer_slot(catalogue, tier.order_index.clamp(0, 2) as usize);
    }
    Ok(payout)
}

/// A one-car result helper for tests and simple callers.
pub fn result(order: &[Entrant]) -> RaceResult {
    RaceResult {
        order: order
            .iter()
            .map(|&entrant| Classified {
                entrant,
                finished: true,
                undamaged: true,
            })
            .collect(),
        flashbacks: None,
    }
}
