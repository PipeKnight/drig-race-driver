//! The career catalogue: everything the original's career ("GRID World")
//! reads from `database.bin` [D], as typed rows (docs/CAREER_RESEARCH.md §2).
//!
//! The rows are kept close to the tables; ids are the database ids so that
//! a saved career refers to events, vehicles and drivers the same way the
//! database does.
use grid_formats::database::{Database, Row, Table};
use std::collections::BTreeMap;

/// A data error: a table, row or column the catalogue needs is absent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub(super) type Result<T> = std::result::Result<T, Error>;

pub(super) fn table<'a>(db: &'a Database, name: &str) -> Result<&'a Table> {
    db.table(name)
        .ok_or_else(|| Error(format!("database table {name} absent")))
}

pub(super) fn int(row: &Row<'_>, column: &str) -> Result<i32> {
    row.int(column)
        .ok_or_else(|| Error(format!("database column {column} absent")))
}

pub(super) fn float(row: &Row<'_>, column: &str) -> Result<f32> {
    row.float(column)
        .ok_or_else(|| Error(format!("database column {column} absent")))
}

/// A number column read as a float, zero when absent (0x832AA0 leaves the
/// caller's value alone then).
fn number_or_zero(row: &Row<'_>, column: &str) -> f32 {
    row.float(column).or_else(|| row.int(column).map(|v| v as f32)).unwrap_or(0.)
}

pub(super) fn text(row: &Row<'_>, column: &str) -> Result<String> {
    row.text(column)
        .map(str::to_owned)
        .ok_or_else(|| Error(format!("database column {column} absent")))
}

/// A comma-separated list such as `event_money_reward.money_string`
/// (`"1.0,0.8, 0.6,0.4,0.2,0.1"`; spaces occur [D]). Empty items are skipped.
pub fn parse_list<T: std::str::FromStr>(list: &str) -> Result<Vec<T>> {
    list.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.parse::<T>()
                .map_err(|_| Error(format!("list item {s:?} in {list:?}")))
        })
        .collect()
}

/// `career_region` [D]: 1 europe, 2 united_states, 3 japan, 4 international,
/// 5 le_mans; the port's own 6 holds the extra content's championships.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Region {
    Europe,
    UnitedStates,
    Japan,
    International,
    LeMans,
    /// The championships of the extra content (`crate::extra_content`), outside
    /// the original's five regions: no licence, reputation or season.
    Extra,
}

impl Region {
    /// The original's regions, each with a reputation.
    pub const ALL: [Region; 5] = [
        Region::Europe,
        Region::UnitedStates,
        Region::Japan,
        Region::International,
        Region::LeMans,
    ];

    pub fn id(self) -> i32 {
        self as i32 + 1
    }

    pub fn from_id(id: i32) -> Result<Self> {
        Self::ALL
            .into_iter()
            .chain([Self::Extra])
            .nth((id - 1) as usize)
            .filter(|_| id >= 1)
            .ok_or_else(|| Error(format!("career region id {id}")))
    }

    /// The `career_region.name_string_id`.
    pub fn key(self) -> &'static str {
        ["europe", "united_states", "japan", "international", "le_mans", "extra"][self as usize]
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.key() == key)
    }
}

/// `career_rank` [D]: rookie, pro, expert, international, with the
/// reputation each one needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rank {
    pub id: i32,
    pub name: String,
    pub reputation_to_unlock: i64,
}

/// `tier` rows of the main career (`career_id` 1) [D].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tier {
    pub id: i32,
    pub name: String,
    pub rank_id: i32,
    pub region: Region,
    pub driver_offers: bool,
    pub order_index: i32,
}

/// One race of an event: an `event_track_pool` row [D].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventRace {
    pub id: i32,
    pub track_model_id: i32,
    pub laps: i32,
    pub time_limit_seconds: i32,
    pub order_index: i32,
    pub player_grid_position_base: i32,
    pub player_grid_position_range: i32,
    /// `base_result_list` (drift scores or touge times; empty for races).
    pub base_results: Vec<i64>,
}

/// `sponsor_objective_type` [D].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SponsorObjective {
    /// 1 `sponsor_offer_finishing_place`: finish no lower than N.
    FinishingPlace,
    /// 2 `sponsor_offer_finishing_place_no_damage`.
    FinishingPlaceNoDamage,
    /// 3 `sponsor_offer_finish`.
    Finish,
    /// 4 `sponsor_offer_finish_no_damage`.
    FinishNoDamage,
}

impl SponsorObjective {
    pub fn from_id(id: i32) -> Result<Self> {
        match id {
            1 => Ok(Self::FinishingPlace),
            2 => Ok(Self::FinishingPlaceNoDamage),
            3 => Ok(Self::Finish),
            4 => Ok(Self::FinishNoDamage),
            _ => Err(Error(format!("sponsor objective type {id}"))),
        }
    }

    pub fn id(self) -> i32 {
        self as i32 + 1
    }
}

/// An `event_sponsor_offer` row [D]: the sponsor deal an event can offer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SponsorOffer {
    pub id: i32,
    pub event_id: i32,
    pub sponsor_id: i32,
    pub objective: SponsorObjective,
    /// `objective_details`: the finishing place for the place objectives.
    pub objective_details: i32,
    /// `position_to_unlock`: the event result that unlocks the offer.
    pub position_to_unlock: i32,
    /// `money_reward`: paid per race when the objective is met.
    pub money_reward: i64,
}

/// The id of [`off_road_offer`], far above the table's own.
pub const OFF_ROAD_OFFER: i32 = 1_000_832;
/// Its sponsor's `file_string`: one that no event offers, with a logo for the
/// menus and one for the car (No Fear, the other choice, has none for the menus).
const OFF_ROAD_SPONSOR: &str = "interspares";

/// The extra sponsor of the engineer's line `dirtsave_sponsor` (row 832). The
/// game has the recording and nothing else, so the offer is AUTHORED: it pays
/// as much as the best one of the lowest events, for their easiest place.
fn off_road_offer(tiers: &[Tier], events: &BTreeMap<i32, Event>, sponsors: &BTreeMap<i32, Sponsor>) -> Option<SponsorOffer> {
    let sponsor_id = sponsors.values().find(|s| s.file == OFF_ROAD_SPONSOR)?.id;
    let rank = |e: &Event| tiers.iter().find(|t| t.id == e.tier_id).map(|t| t.rank_id);
    let lowest = events.values().filter(|e| !e.sponsor_offers.is_empty()).filter_map(rank).min()?;
    let offers: Vec<_> = events.values().filter(|e| rank(e) == Some(lowest)).flat_map(|e| &e.sponsor_offers).collect();
    let place = |o: &&&SponsorOffer| o.objective == SponsorObjective::FinishingPlace;
    Some(SponsorOffer {
        id: OFF_ROAD_OFFER,
        sponsor_id,
        money_reward: offers.iter().map(|o| o.money_reward).max()?,
        // For the rank the guide compares the sponsors on the car by.
        ..(*offers.iter().filter(place).max_by_key(|o| o.objective_details)?).clone()
    })
}

/// An `event_driver` row: one AI car of the event's field [D, V 0x663D40].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventDriver {
    pub driver_id: i32,
    pub livery_id: i32,
}

/// A `driver` row's career fields [D].
#[derive(Clone, Debug, PartialEq)]
pub struct Driver {
    pub id: i32,
    pub first_name: String,
    pub surname: String,
    pub team_id: i32,
    /// The grid key's skill (0x5C2E48) [V].
    pub skill: f32,
    /// `ai_driver.Virtual_Performance` (0x62B170), 1 without a row [D].
    pub virtual_performance: f32,
}

/// An `event_legend` row: a famous winner of the event, for its Hall of
/// Fame and the team mate's seat [D].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventLegend {
    pub driver_id: i32,
    pub wins: u32,
}

/// An `event_driver_grid_position` row: a named driver's grid slot on one
/// pool layout [D, V 0x5C2AC0].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NamedSlot {
    pub pool_id: i32,
    pub driver_id: i32,
    pub base: i32,
    pub range: i32,
}

/// A career event (`event` row with its races, cars and sponsor offers) [D].
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub id: i32,
    pub name: String,
    pub tier_id: i32,
    pub discipline_id: i32,
    /// `discipline.name_string_id` and `podium_image_file_string`, for the
    /// career podium.
    pub discipline: String,
    pub podium_picture: String,
    pub competition_format_id: i32,
    pub head_to_head: bool,
    pub use_lemans_selection: bool,
    pub order_index: i32,
    pub num_competitions: i32,
    pub percentage_towards_completion: i32,
    pub prize_money_for_first: i64,
    /// `event_money_reward.money_string` of `money_string_id`: the prize
    /// money fraction per finishing place (index 0 = winner).
    pub money_fractions: Vec<f64>,
    pub money_string_id: i32,
    pub reputation_pot: i64,
    pub reputation_pot_min: i64,
    pub points_id: i32,
    pub sponsor_id: i32,
    pub minor_sponsor_id: i32,
    pub player_livery_number: Option<i32>,
    pub teammate_livery_number: Option<i32>,
    pub races: Vec<EventRace>,
    /// `event_vehicle.vehicle_id` in row order: the cars allowed.
    pub vehicles: Vec<i32>,
    pub sponsor_offers: Vec<SponsorOffer>,
    /// `event_driver` rows in table order: the AI field [V 0x663D40].
    pub drivers: Vec<EventDriver>,
}

/// A `vehicle` row's career fields [D].
#[derive(Clone, Debug, PartialEq)]
pub struct Vehicle {
    pub id: i32,
    pub stem: String,
    pub region: Option<Region>,
    pub class_id: i32,
    pub purchasable: bool,
    pub purchase_price: i64,
    pub sale_price: i64,
    pub can_enter_le_mans: bool,
    /// The carried cosmetic maxima (0x63D0B0 reads them as floats; an absent
    /// value leaves the level at zero) [D] (career/carry.rs).
    pub max_maintained_dirt: f32,
    pub max_maintained_scratches: f32,
    pub max_maintained_dents: f32,
}

/// A `sponsor` row [D].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sponsor {
    pub id: i32,
    pub name: String,
    pub file: String,
    pub type_id: i32,
}

/// `driver_offer_objective_type` [D].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OfferObjective {
    /// 1 `race_offer_finishing_place`.
    FinishingPlace,
    /// 2 `race_offer_beat_rival`: finish ahead of a team.
    BeatRival,
    /// 3 `race_offer_no_damage`.
    NoDamage,
    /// 4 `test_offer_time_trial`: lap faster than a target.
    TimeTrial,
    /// 5 `test_offer_speed_test`: exceed a target speed.
    SpeedTest,
    /// 6 `race_offer_finishing_place_le_mans`.
    FinishingPlaceLeMans,
}

impl OfferObjective {
    pub fn from_id(id: i32) -> Result<Self> {
        match id {
            1 => Ok(Self::FinishingPlace),
            2 => Ok(Self::BeatRival),
            3 => Ok(Self::NoDamage),
            4 => Ok(Self::TimeTrial),
            5 => Ok(Self::SpeedTest),
            6 => Ok(Self::FinishingPlaceLeMans),
            _ => Err(Error(format!("driver offer objective type {id}"))),
        }
    }
}

/// A `driver_offer` row with its `driver_offer_track` races [D].
#[derive(Clone, Debug, PartialEq)]
pub struct DriverOffer {
    pub id: i32,
    pub tier_id: i32,
    pub event_id: i32,
    pub team_id: i32,
    pub vehicle_livery_id: i32,
    /// The offered car: `vehicle_livery.vehicle_id` of `vehicle_livery_id` [D].
    pub vehicle_id: Option<i32>,
    /// `vehicle_livery.file_string` (`bmw_02`: car stem and livery) [D].
    pub livery: String,
    pub order_index: i32,
    pub per_race_wage: i64,
    pub objective: OfferObjective,
    pub objective_finishing_place: i32,
    pub objective_team_id: i32,
    pub objective_money_bonus: i64,
    pub objective_reputation_bonus: i64,
    /// `race_intro_speech`: the speech over the race's intro (0x4CF680), empty for none.
    pub intro_speech: String,
    /// `target_time_secs`: the lap time to beat per difficulty star level
    /// 0..5 (six values, e.g. `108, 107, 106, 105, 104, 103`) [D].
    pub target_times: Vec<f32>,
    /// `target_speed_mph`: the speed to exceed per star level [D].
    pub target_speeds_mph: Vec<f32>,
    pub races: Vec<EventRace>,
}

/// A driver the player can hire: a `driver` row with `can_be_hired` (the
/// candidate pool 0x662850, object 0x649320) [V]. The `team_mate` table is
/// not read by the original [V by absence], see [`TeamMate`].
#[derive(Clone, Debug, PartialEq)]
pub struct Hireable {
    pub driver_id: i32,
    pub first_name: String,
    pub surname: String,
    pub rank_id: i32,
    /// `driver.region_id`; 0 (none) for some rows [D].
    pub region_id: i32,
    pub signing_fee: i64,
    pub winnings_percentage: i32,
    /// `driver.skill`: the grid key of the career field (0x5C2E48) [V].
    pub skill: f32,
    pub team_id: i32,
}

/// A `team_mate` row joined to `driver` [D]. Unused by the original (no
/// table-name string in the exe), kept for reference.
#[derive(Clone, Debug, PartialEq)]
pub struct TeamMate {
    pub id: i32,
    pub driver_id: i32,
    pub first_name: String,
    pub surname: String,
    pub rank_id: i32,
    pub region: Region,
    pub signing_fee: i64,
    pub skill: f32,
    /// Share of the teammate's own prize money he keeps, in percent.
    pub winnings_percentage: i32,
}

/// A `difficulty` row [D]: the six star levels per rank.
#[derive(Clone, Debug, PartialEq)]
pub struct Difficulty {
    pub id: i32,
    pub rank_id: i32,
    pub star_level: i32,
    pub ai_ratio: f32,
    pub available_flashbacks: i32,
    pub flashback_bonus: i64,
    pub rep_bonus_factor: f32,
}

/// `gameconfig/rewards.xml` [D]: the reputation bonus, in percent, for each
/// harder setting. The shipped values are the defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AssistRewards {
    pub realistic_damage: i32,
    pub fix_head_camera: i32,
    pub pro_mode: i32,
    pub surface_assist: i32,
    pub traction_control: i32,
    pub manual_gears: i32,
    pub steering_assist: i32,
    pub braking_assist: i32,
}

impl Default for AssistRewards {
    fn default() -> Self {
        Self {
            realistic_damage: 5,
            fix_head_camera: 10,
            pro_mode: 20,
            surface_assist: 5,
            traction_control: 5,
            manual_gears: 5,
            steering_assist: 5,
            braking_assist: 5,
        }
    }
}

impl AssistRewards {
    /// The values of a decoded `rewards.xml` (root `rewards`); absent
    /// attributes keep the shipped values.
    pub fn from_document(doc: &grid_formats::binxml::Document<'_>) -> Result<Self> {
        let e = doc
            .elements
            .iter()
            .find(|e| e.name == "rewards")
            .ok_or_else(|| Error("rewards.xml has no rewards element".into()))?;
        let mut r = Self::default();
        let fields: [(&str, &mut i32); 8] = [
            ("realisticDamage", &mut r.realistic_damage),
            ("fixHeadCamera", &mut r.fix_head_camera),
            ("proMode", &mut r.pro_mode),
            ("surfaceAssist", &mut r.surface_assist),
            ("tractionControl", &mut r.traction_control),
            ("manualGears", &mut r.manual_gears),
            ("steeringAssist", &mut r.steering_assist),
            ("breakingAssist", &mut r.braking_assist),
        ];
        for (name, slot) in fields {
            if let Some((_, v)) = e.attributes.iter().find(|(k, _)| *k == name) {
                *slot = v
                    .trim()
                    .parse()
                    .map_err(|_| Error(format!("rewards.xml {name}={v:?}")))?;
            }
        }
        Ok(r)
    }
}

/// The whole career catalogue.
/// The livery designer's choices (`livery_pattern`, `livery_colour`,
/// `livery_number`), each table in its `order` column [D].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveryChoices {
    /// (id, `fe_image_name`).
    pub patterns: Vec<(i32, String)>,
    /// (id, `livery_image_name`), the pattern file under
    /// `cars/user_liveries/liveries` (docs/TEAM_LIVERY.md), in the same order.
    pub pattern_files: Vec<(i32, String)>,
    /// (id, [red, green, blue]).
    pub colours: Vec<(i32, [u8; 3])>,
    /// (id, `number_string`).
    pub numbers: Vec<(i32, String)>,
}

impl LiveryChoices {
    /// The pattern file of `livery_pattern.id`.
    pub fn pattern_file(&self, id: i32) -> Option<&str> {
        self.pattern_files.iter().find(|p| p.0 == id).map(|p| p.1.as_str())
    }

    /// The RGB of `livery_colour.id`.
    pub fn colour(&self, id: i32) -> Option<[u8; 3]> {
        self.colours.iter().find(|c| c.0 == id).map(|c| c.1)
    }

    fn from_database(db: &Database) -> Result<Self> {
        fn ordered<T>(mut rows: Vec<(i32, i32, T)>) -> Vec<(i32, T)> {
            rows.sort_by_key(|r| (r.0, r.1));
            rows.into_iter().map(|r| (r.1, r.2)).collect()
        }
        let byte = |r: &Row<'_>, c: &str| int(r, c).map(|v| v.clamp(0, 255) as u8);
        Ok(Self {
            patterns: ordered(
                table(db, "livery_pattern")?
                    .rows()
                    .map(|r| Ok((int(&r, "order")?, int(&r, "id")?, text(&r, "fe_image_name")?)))
                    .collect::<Result<_>>()?,
            ),
            pattern_files: ordered(
                table(db, "livery_pattern")?
                    .rows()
                    .map(|r| Ok((int(&r, "order")?, int(&r, "id")?, text(&r, "livery_image_name")?)))
                    .collect::<Result<_>>()?,
            ),
            colours: ordered(
                table(db, "livery_colour")?
                    .rows()
                    .map(|r| {
                        let rgb = [byte(&r, "red")?, byte(&r, "green")?, byte(&r, "blue")?];
                        Ok((int(&r, "order")?, int(&r, "id")?, rgb))
                    })
                    .collect::<Result<_>>()?,
            ),
            numbers: ordered(
                table(db, "livery_number")?
                    .rows()
                    .map(|r| Ok((int(&r, "order")?, int(&r, "id")?, text(&r, "number_string")?)))
                    .collect::<Result<_>>()?,
            ),
        })
    }
}

/// A `lemans_restrictions` row [D]: a rival of the Le Mans field met by a
/// player in `player_vehicle_id` (`career::field::lemans_field`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeMansRival {
    pub player_vehicle_id: i32,
    /// The 24 Hours' field, else the Le Mans Series'.
    pub lemans_24: bool,
    pub driver_id: i32,
    /// `entrant_vehicle_livery_id`: the car and its livery.
    pub livery_id: i32,
    /// The hired team mate takes this seat.
    pub teammate_replace: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Catalogue {
    /// The songs of the key races (`career::music`).
    pub key_songs: super::music::KeySongs,
    pub ranks: Vec<Rank>,
    pub tiers: Vec<Tier>,
    pub events: BTreeMap<i32, Event>,
    pub vehicles: BTreeMap<i32, Vehicle>,
    pub sponsors: BTreeMap<i32, Sponsor>,
    pub driver_offers: BTreeMap<i32, DriverOffer>,
    /// `team.name_string_id` by team id (driver-offer teams and rivals) [D].
    pub teams: BTreeMap<i32, String>,
    /// `team.team_type_id` by team id: 1 normal, 2 key, 3 primary_key,
    /// 4 various_team [D].
    pub team_types: BTreeMap<i32, i32>,
    /// `driver` rows by id.
    pub drivers: BTreeMap<i32, Driver>,
    /// `vehicle_livery` (vehicle id, file string) by livery id [D].
    pub liveries: BTreeMap<i32, (i32, String)>,
    /// The cars that eBay's pictures are drawn from.
    pub sale_pictures: super::ebay::Pictures,
    /// `track_model.track_id` (the venue) by track model id [D].
    pub venues: BTreeMap<i32, i32>,
    /// `event_driver_grid_position` rows [D].
    pub named_slots: Vec<NamedSlot>,
    /// `event_legend` rows by event id, table order [D].
    pub legends: BTreeMap<i32, Vec<EventLegend>>,
    /// `lemans_restrictions` rows, table order [D].
    pub lemans_rivals: Vec<LeMansRival>,
    /// `vehicle_class.lemans_sort_order` by class id (LMP1 1, LMP2 2, GT1 3,
    /// GT2 4) [D].
    pub lemans_class_order: BTreeMap<i32, i32>,
    pub team_mates: Vec<TeamMate>,
    /// Hireable drivers in `driver` row order.
    pub hireable: Vec<Hireable>,
    /// `team_mate_fee_range` (min, max) by `index` [D]: the search ranges.
    pub fee_ranges: Vec<(i64, i64)>,
    pub difficulties: Vec<Difficulty>,
    /// `event_reputation_reward.percentage_string`: the reputation share per
    /// finishing place (index 0 = winner).
    pub reputation_fractions: Vec<f64>,
    /// `points` tables by id.
    pub points: BTreeMap<i32, Vec<i32>>,
    /// `team_win_rewards` by rank id.
    pub team_win_rewards: BTreeMap<i32, i64>,
    /// `head_to_head_rewards`: event id -> (vehicle id, alternative money).
    pub head_to_head_rewards: BTreeMap<i32, (i32, i64)>,
    /// Whether extra content is on: a won head-to-head gives the car of
    /// `head_to_head_rewards` ([`Prize`](super::state::Prize)) and has a readable
    /// name.
    pub extras: bool,
    /// The sponsor an off-road past brings ([`off_road_offer`]).
    pub off_road_offer: Option<SponsorOffer>,
    /// `career_global_settings`.
    pub initial_vehicle_id: i32,
    pub start_money: i64,
    pub assist_rewards: AssistRewards,
    /// `currency.conversion_rate` of every row: the price rounding step
    /// (`ebay::currency_round`, 0x639A80) [D].
    pub currency_rates: Vec<f64>,
    /// What the pages show money in.
    pub currency: super::currency::Currency,
    /// The nationalities the player can choose from.
    pub nations: Vec<super::currency::Nation>,
    /// The flag of the player's nationality (`nationality.file_string`), once
    /// chosen.
    pub player_flag: Option<String>,
    /// `gameconfig/ebay.xml` (the shipped values when absent).
    pub ebay: super::ebay::Settings,
    pub livery_choices: LiveryChoices,
    /// The livery a new profile starts with (`<default_livery>`), of an
    /// installation; [`Catalogue::start_livery`].
    pub default_livery: Option<super::state::TeamLivery>,
    /// `driver.leaderboard_rank` of the rows that have one, table order [D]
    /// (the driver leaderboard's start values, 0x66E990).
    pub driver_leaderboard: Vec<(i32, u32)>,
    /// `team.leaderboard_rank` of every `team` row, table order [D].
    pub team_leaderboard: Vec<(i32, u32)>,
    /// The Le Mans teams (0x66E990) [V]: the teams of the drivers of the
    /// Le Mans region's non-offer tiers' events, in tier, event and
    /// `event_driver` table order, at most 64 drivers and 32 teams, no
    /// `various_team`.
    pub le_mans_teams: Vec<i32>,
    /// `gameconfig/season_leaderboards_setup.xml` (the shipped values when
    /// absent).
    pub leaderboard_setup: super::leaderboard::Setup,
}

impl Catalogue {
    /// Takes the currency's symbols from the language and replaces the names that are language keys: the database has the key
    /// itself (`leg_1a`) for the legends of an event, the language file the
    /// name under `db_<key>` [D]. `text` looks a language key up.
    pub fn localize_names(&mut self, text: impl Fn(&str) -> Option<String>) {
        self.currency.localize(&text);
        for nation in &mut self.nations {
            nation.currency.localize(&text);
        }
        let names = self
            .drivers
            .values_mut()
            .flat_map(|d| [&mut d.first_name, &mut d.surname])
            .chain(self.team_mates.iter_mut().flat_map(|d| [&mut d.first_name, &mut d.surname]))
            .chain(self.hireable.iter_mut().flat_map(|d| [&mut d.first_name, &mut d.surname]));
        for name in names {
            if let Some(local) = text(&format!("db_{name}")) {
                *name = local.trim().to_owned();
            }
        }
        // AUTHORED: the packs give most of their drivers a key and no text;
        // these race under the name of their team.
        for driver in self.drivers.values_mut().filter(|d| d.first_name.contains('_') && d.surname.contains('_')) {
            if let Some(team) = self.teams.get(&driver.team_id).and_then(|t| text(&format!("db_{t}"))) {
                driver.first_name = team.replace('\u{a0}', " ").trim().to_owned();
                driver.surname.clear();
            }
        }
    }

    /// Gives the player the nationality of that name
    /// (`nationality.name_string_id`): the money and the flag follow it. An
    /// unknown one changes nothing and returns false.
    pub fn set_nationality(&mut self, key: &str) -> bool {
        let Some(nation) = self.nations.iter().find(|n| n.key.eq_ignore_ascii_case(key)) else { return false };
        self.currency = nation.currency.clone();
        self.player_flag = Some(nation.flag.clone());
        true
    }

    /// Takes the choice back: the money of
    /// [`super::currency::PLAYER_NATIONALITY`], and no flag.
    pub fn clear_nationality(&mut self) {
        if let Some(nation) = self.nations.iter().find(|n| n.id == super::currency::PLAYER_NATIONALITY) {
            self.currency = nation.currency.clone();
        }
        self.player_flag = None;
    }

    /// Stored money as the pages write it (`FEMoney`, 0x4DF4A0) [V].
    pub fn money(&self, stored: i64) -> String {
        self.currency.text(stored)
    }

    /// The index of a career rank (0x62C280: the rank's place among the
    /// `career_rank` rows, 0..3) [V].
    pub fn rank_index(&self, rank_id: i32) -> Option<usize> {
        self.ranks.iter().position(|r| r.id == rank_id).filter(|&i| i < 4)
    }

    /// The guest group (0x664310) [V]: the drivers of the career's first
    /// team, in `driver` order. [I] The original's list head is the first
    /// `team` row, the `primary_key` team (Ravenwest); the port takes the
    /// first `primary_key` team, which is the same row in the shipped data.
    pub fn guest_group(&self) -> (i32, Vec<i32>) {
        let Some((&team, _)) = self.team_types.iter().find(|(_, t)| **t == 3) else {
            return (0, Vec::new());
        };
        (team, self.drivers.values().filter(|d| d.team_id == team).map(|d| d.id).collect())
    }

    /// A vehicle's first livery whose file string contains `_hero`
    /// (0x62BD60) [V]: the guest group's livery on that car.
    pub fn hero_livery(&self, vehicle_id: i32) -> Option<i32> {
        self.liveries
            .iter()
            .find(|(_, (v, file))| *v == vehicle_id && file.contains("_hero"))
            .map(|(&id, _)| id)
    }

    /// Reads `database/database.bin` and `gameconfig/rewards.xml` of an
    /// installation.
    pub fn load(root: &std::path::Path) -> std::result::Result<Self, Box<dyn std::error::Error>> {
        let mut catalogue = Self::from_database(&crate::read_database(root)?)?;
        let rewards = root.join("gameconfig/rewards.xml");
        if rewards.exists() {
            let bytes = grid_formats::game_fs::read(rewards)?;
            catalogue.assist_rewards =
                AssistRewards::from_document(&grid_formats::binxml::read(&bytes)?)?;
        }
        let ebay = root.join("gameconfig/ebay.xml");
        if ebay.exists() {
            let bytes = grid_formats::game_fs::read(ebay)?;
            catalogue.ebay = super::ebay::Settings::from_document(&grid_formats::binxml::read(&bytes)?)?;
        }
        let setup = root.join("gameconfig/season_leaderboards_setup.xml");
        if setup.exists() {
            let bytes = grid_formats::game_fs::read(setup)?;
            catalogue.leaderboard_setup =
                super::leaderboard::Setup::from_document(&grid_formats::binxml::read(&bytes)?)?;
        }
        catalogue.read_default_livery(root)?;
        Ok(catalogue)
    }

    /// Reads the default livery of `frontend/persistentdataupdate.xml`.
    pub fn read_default_livery(&mut self, root: &std::path::Path) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let profile = root.join("frontend/persistentdataupdate.xml");
        if grid_formats::game_fs::exists(&profile) {
            let new = grid_formats::default_livery::read(&grid_formats::game_fs::read_to_string(profile)?)?;
            self.default_livery =
                Some(super::state::TeamLivery { pattern: new.pattern, colours: new.colours, number: new.number });
        }
        Ok(())
    }

    /// The team's livery until the player designs one.
    pub fn start_livery(&self) -> Option<super::state::TeamLivery> {
        self.default_livery.or_else(|| super::state::TeamLivery::first(&self.livery_choices))
    }

    pub fn from_database(db: &Database) -> Result<Self> {
        let ranks = table(db, "career_rank")?
            .rows()
            .map(|r| {
                Ok(Rank {
                    id: int(&r, "id")?,
                    name: text(&r, "name_string_id")?,
                    reputation_to_unlock: int(&r, "reputation_to_unlock")? as i64,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let mut tiers = Vec::new();
        for r in table(db, "tier")?.rows() {
            if int(&r, "career_id")? != 1 {
                continue;
            }
            tiers.push(Tier {
                id: int(&r, "id")?,
                name: text(&r, "name_string_id")?,
                rank_id: int(&r, "career_rank_id")?,
                region: Region::from_id(int(&r, "career_region_id")?)?,
                driver_offers: int(&r, "is_driver_offer_tier")? != 0,
                order_index: int(&r, "order_index")?,
            });
        }
        tiers.sort_by_key(|t| t.id);

        let money: BTreeMap<i32, Vec<f64>> = table(db, "event_money_reward")?
            .rows()
            .map(|r| Ok((int(&r, "id")?, parse_list(&text(&r, "money_string")?)?)))
            .collect::<Result<_>>()?;
        let reputation_fractions = table(db, "event_reputation_reward")?
            .rows()
            .next()
            .map(|r| text(&r, "percentage_string"))
            .transpose()?
            .map(|s| parse_list(&s))
            .transpose()?
            .ok_or_else(|| Error("event_reputation_reward has no row".into()))?;

        let race = |r: &Row<'_>| -> Result<EventRace> {
            let base = r.text("base_result_list").unwrap_or("");
            Ok(EventRace {
                id: int(r, "id")?,
                track_model_id: int(r, "track_model_id")?,
                laps: int(r, "num_laps")?,
                time_limit_seconds: int(r, "time_limit_seconds")?,
                order_index: int(r, "order_index")?,
                player_grid_position_base: int(r, "player_grid_position_base")?,
                player_grid_position_range: int(r, "player_grid_position_range")?,
                base_results: parse_list(base)?,
            })
        };
        let mut event_races: BTreeMap<i32, Vec<EventRace>> = BTreeMap::new();
        for r in table(db, "event_track_pool")?.rows() {
            event_races
                .entry(int(&r, "event_id")?)
                .or_default()
                .push(race(&r)?);
        }
        let mut event_vehicles: BTreeMap<i32, Vec<i32>> = BTreeMap::new();
        for r in table(db, "event_vehicle")?.rows() {
            event_vehicles
                .entry(int(&r, "event_id")?)
                .or_default()
                .push(int(&r, "vehicle_id")?);
        }
        let mut event_drivers: BTreeMap<i32, Vec<EventDriver>> = BTreeMap::new();
        for r in table(db, "event_driver")?.rows() {
            event_drivers
                .entry(int(&r, "event_id")?)
                .or_default()
                .push(EventDriver {
                    driver_id: int(&r, "driver_id")?,
                    livery_id: int(&r, "vehicle_livery_id")?,
                });
        }
        let mut event_offers: BTreeMap<i32, Vec<SponsorOffer>> = BTreeMap::new();
        for r in table(db, "event_sponsor_offer")?.rows() {
            let offer = SponsorOffer {
                id: int(&r, "id")?,
                event_id: int(&r, "event_id")?,
                sponsor_id: int(&r, "sponsor_id")?,
                objective: SponsorObjective::from_id(int(&r, "sponsor_objective_type_id")?)?,
                objective_details: int(&r, "objective_details")?,
                position_to_unlock: int(&r, "position_to_unlock")?,
                money_reward: int(&r, "money_reward")? as i64,
            };
            event_offers.entry(offer.event_id).or_default().push(offer);
        }
        let livery = |r: &Row<'_>, c: &str| r.int(c).filter(|n| *n > 0);
        let disciplines = table(db, "discipline")?
            .rows()
            .map(|r| Ok((int(&r, "id")?, text(&r, "name_string_id")?)))
            .collect::<Result<BTreeMap<_, _>>>()?;
        let mut events = BTreeMap::new();
        for r in table(db, "event")?.rows() {
            let id = int(&r, "id")?;
            let money_string_id = int(&r, "money_string_id")?;
            let mut races = event_races.remove(&id).unwrap_or_default();
            races.sort_by_key(|x| (x.order_index, x.id));
            let mut sponsor_offers = event_offers.remove(&id).unwrap_or_default();
            sponsor_offers.sort_by_key(|o| o.id);
            events.insert(
                id,
                Event {
                    id,
                    name: text(&r, "name_string_id")?,
                    tier_id: int(&r, "tier_id")?,
                    discipline_id: int(&r, "discipline")?,
                    discipline: disciplines.get(&int(&r, "discipline")?).cloned().unwrap_or_default(),
                    podium_picture: r.text("podium_image_file_string").unwrap_or_default().to_owned(),
                    competition_format_id: int(&r, "competition_format_id")?,
                    head_to_head: int(&r, "head_to_head")? != 0,
                    use_lemans_selection: int(&r, "use_lemans_selection")? != 0,
                    order_index: int(&r, "order_index")?,
                    num_competitions: int(&r, "num_competitions")?,
                    percentage_towards_completion: int(&r, "percentage_towards_completion")?,
                    prize_money_for_first: int(&r, "prize_money_for_first")? as i64,
                    money_fractions: money.get(&money_string_id).cloned().unwrap_or_default(),
                    money_string_id,
                    reputation_pot: int(&r, "reputation_pot")? as i64,
                    reputation_pot_min: int(&r, "reputation_pot_min")? as i64,
                    points_id: int(&r, "points_id")?,
                    sponsor_id: int(&r, "sponsor_id")?,
                    minor_sponsor_id: int(&r, "minor_sponsor_id")?,
                    player_livery_number: livery(&r, "player_livery_number"),
                    teammate_livery_number: livery(&r, "teammate_livery_number"),
                    races,
                    vehicles: event_vehicles.remove(&id).unwrap_or_default(),
                    sponsor_offers,
                    drivers: event_drivers.remove(&id).unwrap_or_default(),
                },
            );
        }

        let vehicles = table(db, "vehicle")?
            .rows()
            .map(|r| {
                let region = int(&r, "career_region_id")?;
                Ok((
                    int(&r, "id")?,
                    Vehicle {
                        id: int(&r, "id")?,
                        stem: text(&r, "file_string")?,
                        region: Region::from_id(region).ok(),
                        class_id: int(&r, "vehicle_class_id")?,
                        purchasable: int(&r, "purchasable")? != 0,
                        purchase_price: int(&r, "purchase_price")? as i64,
                        sale_price: int(&r, "sale_price")? as i64,
                        can_enter_le_mans: int(&r, "can_enter_le_mans")? != 0,
                        max_maintained_dirt: number_or_zero(&r, "max_maintained_dirt"),
                        max_maintained_scratches: number_or_zero(&r, "max_maintained_scratches"),
                        max_maintained_dents: number_or_zero(&r, "max_maintained_dents"),
                    },
                ))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;

        let sponsors = table(db, "sponsor")?
            .rows()
            .map(|r| {
                Ok((
                    int(&r, "id")?,
                    Sponsor {
                        id: int(&r, "id")?,
                        name: text(&r, "name_string_id")?,
                        file: text(&r, "file_string")?,
                        type_id: int(&r, "sponsor_type_id")?,
                    },
                ))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;

        let mut offer_races: BTreeMap<i32, Vec<EventRace>> = BTreeMap::new();
        for r in table(db, "driver_offer_track")?.rows() {
            let x = EventRace {
                id: int(&r, "id")?,
                track_model_id: int(&r, "track_model_id")?,
                laps: int(&r, "num_laps")?,
                time_limit_seconds: int(&r, "time_limit_seconds")?,
                order_index: int(&r, "order_index")?,
                player_grid_position_base: int(&r, "player_grid_position_base")?,
                player_grid_position_range: int(&r, "player_grid_position_range")?,
                base_results: Vec::new(),
            };
            offer_races
                .entry(int(&r, "driver_offer_id")?)
                .or_default()
                .push(x);
        }
        let liveries: BTreeMap<i32, (i32, String)> = table(db, "vehicle_livery")?
            .rows()
            .map(|r| Ok((int(&r, "id")?, (int(&r, "vehicle_id")?, text(&r, "file_string")?))))
            .collect::<Result<_>>()?;
        let mut sale_pictures = super::ebay::Pictures {
            liveries: table(db, "vehicle_livery")?
                .rows()
                .map(|r| {
                    let file = text(&r, "file_string")?;
                    let shown = r.int("not_in_free_race") != Some(1) && !["hero", "user"].iter().any(|kind| file.contains(kind));
                    Ok((int(&r, "id")?, int(&r, "vehicle_id")?, shown.then_some(file)))
                })
                .collect::<Result<_>>()?,
            ..Default::default()
        };
        for r in table(db, "event_driver")?.rows() {
            sale_pictures.races.entry(int(&r, "driver_id")?).or_default().push(int(&r, "vehicle_livery_id")?);
        }
        let mut driver_offers = BTreeMap::new();
        for r in table(db, "driver_offer")?.rows() {
            let id = int(&r, "id")?;
            let mut races = offer_races.remove(&id).unwrap_or_default();
            races.sort_by_key(|x| (x.order_index, x.id));
            // The target columns are string lists; empty when unused [D].
            let targets = |c: &str| parse_list::<f32>(r.text(c).unwrap_or(""));
            let livery_id = int(&r, "vehicle_livery_id")?;
            let livery = liveries.get(&livery_id);
            driver_offers.insert(
                id,
                DriverOffer {
                    id,
                    tier_id: int(&r, "tier_id")?,
                    event_id: int(&r, "event_id")?,
                    team_id: int(&r, "team_id")?,
                    vehicle_livery_id: livery_id,
                    vehicle_id: livery.map(|l| l.0),
                    livery: livery.map(|l| l.1.clone()).unwrap_or_default(),
                    order_index: int(&r, "order_index")?,
                    per_race_wage: int(&r, "per_race_wage")? as i64,
                    objective: OfferObjective::from_id(int(&r, "objective_type_id")?)?,
                    objective_finishing_place: int(&r, "objective_finishing_place")?,
                    objective_team_id: int(&r, "objective_team_id")?,
                    objective_money_bonus: int(&r, "objective_money_bonus")? as i64,
                    objective_reputation_bonus: int(&r, "objective_reputation_bonus")? as i64,
                    intro_speech: r.text("race_intro_speech").unwrap_or("").trim().to_owned(),
                    target_times: targets("target_time_secs")?,
                    target_speeds_mph: targets("target_speed_mph")?,
                    races,
                },
            );
        }

        let teams = table(db, "team")?
            .rows()
            .map(|r| Ok((int(&r, "id")?, text(&r, "name_string_id")?)))
            .collect::<Result<BTreeMap<_, _>>>()?;
        let team_types = table(db, "team")?
            .rows()
            .map(|r| Ok((int(&r, "id")?, int(&r, "team_type_id")?)))
            .collect::<Result<BTreeMap<_, _>>>()?;
        let performance = |id: Option<i32>| {
            let row = db.table("ai_driver")?.rows().find(|r| r.int("id") == id && id.is_some())?;
            row.float("Virtual_Performance")
        };
        let all_drivers = table(db, "driver")?
            .rows()
            .map(|r| {
                Ok((
                    int(&r, "id")?,
                    Driver {
                        id: int(&r, "id")?,
                        first_name: text(&r, "first_name_string_id")?,
                        surname: text(&r, "surname_string_id")?,
                        team_id: int(&r, "team_id")?,
                        skill: float(&r, "skill")?,
                        virtual_performance: performance(r.int("ai_driver_id")).unwrap_or(1.).clamp(0., 1.),
                    },
                ))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        let leaderboard_rank = |r: &Row<'_>| r.int("leaderboard_rank").unwrap_or(0).max(0) as u32;
        let driver_leaderboard = table(db, "driver")?
            .rows()
            .filter(|r| leaderboard_rank(r) != 0)
            .map(|r| Ok((int(&r, "id")?, leaderboard_rank(&r))))
            .collect::<Result<Vec<_>>>()?;
        // Every team of the original has a rank.
        let team_leaderboard = table(db, "team")?
            .rows()
            .filter(|r| leaderboard_rank(r) != 0)
            .map(|r| Ok((int(&r, "id")?, leaderboard_rank(&r))))
            .collect::<Result<Vec<_>>>()?;
        let le_mans_teams = {
            use super::leaderboard::{LE_MANS_DRIVER_CAP, LE_MANS_TEAM_CAP};
            let (mut drivers, mut teams) = (Vec::new(), Vec::new());
            for t in table(db, "tier")?.rows() {
                if int(&t, "career_region_id")? != Region::LeMans.id()
                    || int(&t, "is_driver_offer_tier")? != 0
                {
                    continue;
                }
                let tier = int(&t, "id")?;
                for e in table(db, "event")?.rows() {
                    if int(&e, "tier_id")? != tier {
                        continue;
                    }
                    let event = int(&e, "id")?;
                    for d in table(db, "event_driver")?.rows() {
                        let driver = int(&d, "driver_id")?;
                        if int(&d, "event_id")? != event
                            || drivers.contains(&driver)
                            || drivers.len() >= LE_MANS_DRIVER_CAP
                        {
                            continue;
                        }
                        drivers.push(driver);
                        let Some(team) = all_drivers.get(&driver).map(|d| d.team_id) else {
                            continue;
                        };
                        if !teams.contains(&team)
                            && team_types.get(&team) != Some(&4)
                            && teams.len() < LE_MANS_TEAM_CAP
                        {
                            teams.push(team);
                        }
                    }
                }
            }
            teams
        };
        let venues = table(db, "track_model")?
            .rows()
            .map(|r| Ok((int(&r, "id")?, int(&r, "track_id")?)))
            .collect::<Result<BTreeMap<_, _>>>()?;
        let named_slots = table(db, "event_driver_grid_position")?
            .rows()
            .map(|r| {
                Ok(NamedSlot {
                    pool_id: int(&r, "event_track_pool_id")?,
                    driver_id: int(&r, "driver_id")?,
                    base: int(&r, "grid_position_base")?,
                    range: int(&r, "grid_position_range")?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let mut legends: BTreeMap<i32, Vec<EventLegend>> = BTreeMap::new();
        for r in table(db, "event_legend")?.rows() {
            legends
                .entry(int(&r, "event_id")?)
                .or_default()
                .push(EventLegend { driver_id: int(&r, "driver_id")?, wins: int(&r, "event_wins")?.max(0) as u32 });
        }
        let lemans_rivals = table(db, "lemans_restrictions")?
            .rows()
            .map(|r| {
                Ok(LeMansRival {
                    player_vehicle_id: int(&r, "player_vehicle_id")?,
                    lemans_24: int(&r, "lemans_24")? != 0,
                    driver_id: int(&r, "driver_id")?,
                    livery_id: int(&r, "entrant_vehicle_livery_id")?,
                    teammate_replace: int(&r, "teammate_replace")? != 0,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let lemans_class_order = table(db, "vehicle_class")?
            .rows()
            .filter_map(|r| Some((r.int("id")?, r.int("lemans_sort_order")?)))
            .collect();
        let drivers = table(db, "driver")?;
        let mut team_mates = Vec::new();
        for r in table(db, "team_mate")?.rows() {
            let driver_id = int(&r, "driver_id")?;
            let d = drivers
                .rows()
                .find(|d| d.int("id") == Some(driver_id))
                .ok_or_else(|| Error(format!("team_mate driver {driver_id} absent")))?;
            team_mates.push(TeamMate {
                id: int(&r, "id")?,
                driver_id,
                first_name: text(&d, "first_name_string_id")?,
                surname: text(&d, "surname_string_id")?,
                rank_id: int(&r, "rank_id")?,
                region: Region::from_id(int(&r, "region_id")?)?,
                signing_fee: int(&r, "signing_fee")? as i64,
                skill: float(&r, "skill")?,
                winnings_percentage: int(&r, "winnings_percentage")?,
            });
        }
        team_mates.sort_by_key(|t| t.id);
        let mut hireable = Vec::new();
        for d in drivers.rows() {
            if d.int("can_be_hired") != Some(1) {
                continue;
            }
            hireable.push(Hireable {
                driver_id: int(&d, "id")?,
                first_name: text(&d, "first_name_string_id")?,
                surname: text(&d, "surname_string_id")?,
                rank_id: int(&d, "rank_id")?,
                region_id: int(&d, "region_id")?,
                signing_fee: int(&d, "signing_fee")? as i64,
                winnings_percentage: int(&d, "winnings_percentage")?,
                skill: float(&d, "skill")?,
                team_id: int(&d, "team_id")?,
            });
        }
        let mut ranges: Vec<(i32, (i64, i64))> = table(db, "team_mate_fee_range")?
            .rows()
            .map(|r| {
                Ok((
                    int(&r, "index")?,
                    (int(&r, "teammate_fee_min")? as i64, int(&r, "teammate_fee_max")? as i64),
                ))
            })
            .collect::<Result<_>>()?;
        ranges.sort_by_key(|r| r.0);
        let fee_ranges = ranges.into_iter().map(|r| r.1).collect();

        let mut difficulties = table(db, "difficulty")?
            .rows()
            .map(|r| {
                Ok(Difficulty {
                    id: int(&r, "id")?,
                    rank_id: int(&r, "career_rank_id")?,
                    star_level: int(&r, "star_level")?,
                    ai_ratio: float(&r, "ai_ratio")?,
                    available_flashbacks: int(&r, "available_flashbacks")?,
                    flashback_bonus: int(&r, "flashback_bonus")? as i64,
                    rep_bonus_factor: float(&r, "rep_bonus_factor")?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        difficulties.sort_by_key(|d| d.id);

        let points = table(db, "points")?
            .rows()
            .map(|r| Ok((int(&r, "id")?, parse_list(&text(&r, "points")?)?)))
            .collect::<Result<BTreeMap<_, _>>>()?;
        let team_win_rewards = table(db, "team_win_rewards")?
            .rows()
            .map(|r| Ok((int(&r, "rank_id")?, int(&r, "reward")? as i64)))
            .collect::<Result<BTreeMap<_, _>>>()?;
        let head_to_head_rewards = table(db, "head_to_head_rewards")?
            .rows()
            .map(|r| {
                Ok((
                    int(&r, "event_id")?,
                    (int(&r, "vehicle_id")?, int(&r, "alt_reward_amount")? as i64),
                ))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        let global = table(db, "career_global_settings")?
            .rows()
            .next()
            .ok_or_else(|| Error("career_global_settings has no row".into()))?;

        let songs: BTreeMap<i32, u32> = table(db, "audio_index")?
            .rows()
            .map(|r| Ok((int(&r, "id")?, int(&r, "audio_index")? as u32)))
            .collect::<Result<_>>()?;
        let song = |r: &Row<'_>, column: &str| Ok::<_, Error>(songs.get(&int(r, column)?).copied());
        let mut key_songs = super::music::KeySongs { founding: song(&global, "start_team_audio_index_id")?, ..Default::default() };
        for r in table(db, "event")?.rows() {
            if let Some(song) = song(&r, "audio_index_id")? {
                key_songs.events.insert(int(&r, "id")?, song);
            }
        }
        for r in table(db, "license_audio")?.rows() {
            let rank_id = int(&r, "career_rank_id")?;
            if let (Some(rank), Some(song)) = (ranks.iter().position(|r| r.id == rank_id), song(&r, "audio_index_id")?) {
                key_songs.licences.insert((rank, int(&r, "career_region_id")?), song);
            }
        }

        let off_road_offer = off_road_offer(&tiers, &events, &sponsors);
        Ok(Self {
            key_songs,
            ranks,
            tiers,
            events,
            vehicles,
            sponsors,
            driver_offers,
            teams,
            team_types,
            drivers: all_drivers,
            liveries,
            sale_pictures,
            venues,
            named_slots,
            legends,
            lemans_rivals,
            lemans_class_order,
            team_mates,
            hireable,
            fee_ranges,
            difficulties,
            reputation_fractions,
            points,
            team_win_rewards,
            head_to_head_rewards,
            extras: crate::extra_content::cut_content(),
            off_road_offer,
            initial_vehicle_id: int(&global, "initial_vehicle_id")?,
            start_money: int(&global, "start_race_team")? as i64,
            assist_rewards: AssistRewards::default(),
            currency_rates: table(db, "currency")?
                .rows()
                .map(|r| float(&r, "conversion_rate").map(f64::from))
                .collect::<Result<_>>()?,
            currency: super::currency::Currency::of_nationality(db, super::currency::PLAYER_NATIONALITY)?,
            nations: super::currency::nations(db)?,
            player_flag: None,
            ebay: super::ebay::Settings::default(),
            livery_choices: LiveryChoices::from_database(db)?,
            default_livery: None,
            driver_leaderboard,
            team_leaderboard,
            le_mans_teams,
            leaderboard_setup: super::leaderboard::Setup::default(),
        })
    }

    /// The vehicle of the model `stem` that `event_id` allows. An event can
    /// list a model more than once, among them rows that are not for sale; the
    /// one on sale comes first, so that Buy New has it.
    pub fn event_vehicle(&self, event_id: i32, stem: &str) -> Option<&Vehicle> {
        let event = self.event(event_id)?;
        let rows = event.vehicles.iter().filter_map(|id| self.vehicles.get(id)).filter(|v| v.stem == stem);
        rows.min_by_key(|v| !v.purchasable)
    }

    pub fn event(&self, id: i32) -> Option<&Event> {
        self.events.get(&id)
    }

    /// An `event_sponsor_offer` row by id.
    pub fn sponsor_offer(&self, id: i32) -> Option<&SponsorOffer> {
        self.events
            .values()
            .flat_map(|e| e.sponsor_offers.iter())
            .chain(&self.off_road_offer)
            .find(|o| o.id == id)
    }

    pub fn tier(&self, id: i32) -> Option<&Tier> {
        self.tiers.iter().find(|t| t.id == id)
    }

    /// The events of a tier in `order_index` order.
    pub fn tier_events(&self, tier_id: i32) -> Vec<&Event> {
        let mut v: Vec<&Event> = self
            .events
            .values()
            .filter(|e| e.tier_id == tier_id)
            .collect();
        v.sort_by_key(|e| (e.order_index, e.id));
        v
    }

    pub fn difficulty(&self, rank_id: i32, star_level: i32) -> Option<&Difficulty> {
        self.difficulties
            .iter()
            .find(|d| d.rank_id == rank_id && d.star_level == star_level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0x660E90 keys each AI car by `team.id` of its driver's `team_id`
    /// (0x81AAD0 writes only on a hit, so a missing driver or team leaves
    /// key 0, the player's key) [V]. In the shipped data every AI driver of
    /// a career field (`event_driver`, `event_legend`, the Le Mans fields of
    /// `lemans_restrictions`, 0x663860) has a team row with a non-zero id,
    /// so no AI car merges into the player's team [D].
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn every_career_ai_driver_has_a_team() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let db = crate::read_database(&root).unwrap();
        let teams: std::collections::BTreeSet<i32> =
            table(&db, "team").unwrap().rows().filter_map(|r| r.int("id")).collect();
        assert!(!teams.contains(&0));
        let team_of: BTreeMap<i32, i32> = table(&db, "driver")
            .unwrap()
            .rows()
            .filter_map(|r| Some((r.int("id")?, r.int("team_id")?)))
            .collect();
        let mut checked = 0;
        for name in ["event_driver", "event_legend", "lemans_restrictions"] {
            for r in table(&db, name).unwrap().rows() {
                let driver = r.int("driver_id").unwrap();
                let team = team_of.get(&driver).copied();
                assert!(
                    team.is_some_and(|t| teams.contains(&t)),
                    "{name}: driver {driver} has team {team:?}"
                );
                checked += 1;
            }
        }
        eprintln!("every_career_ai_driver_has_a_team: {checked} rows, {} teams", teams.len());
    }

    /// Row 832's own offer stands on the shipped tables: a sponsor that no
    /// event offers, the best pay of the lowest events, their easiest place.
    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn the_off_road_sponsor_is_one_nobody_offers() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let cat = Catalogue::load(&root).unwrap();
        let own = cat.sponsor_offer(OFF_ROAD_OFFER).unwrap();
        let offers = || cat.events.values().flat_map(|e| &e.sponsor_offers);
        assert!(offers().all(|o| o.id < OFF_ROAD_OFFER && o.sponsor_id != own.sponsor_id));
        assert_eq!((own.money_reward, own.objective, own.objective_details), (5250, SponsorObjective::FinishingPlace, 5));
        assert_eq!(cat.sponsors[&own.sponsor_id].file, "interspares");
        assert!(grid_formats::game_fs::is_file(root.join("cars/user_liveries/sponsors/interspares_0.pssg")));
        let garage = grid_formats::game_fs::read(root.join("frontend/b_garage.pssg")).unwrap();
        let logo = b"sponsor_logo_interspares_0";
        assert!(garage.windows(logo.len()).any(|w| w == logo), "the menus' logo");
    }
}
