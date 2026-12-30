//! Recorded lines the original never plays (docs/EXTRA_SPEECH.md, backlog row 829), only with
//! extra content on ([`crate::extra_content`]).
//!
//! The lines join the loaded rule table: as further takes of a line in use, or as messages of
//! their own in the original's events. The queue, the silences and the play counts of
//! [`super::Manager`] stay as they are, and within an event an extra message ranks behind the
//! original's. Conditions and limits are AUTHORED; the original has none for these lines.
use super::{Bank, Condition, Message, Param, Params, RaceView, Rules, SLICE, Speech, UNSET};
use Param::*;

/// Further takes of a line in use: the speech, then its files, in the same folder unless named.
const TAKES: [(&str, &[&str]); 36] = [
    // The grid intro.
    (
        "AIgridQuick",
        &[
            "KeyTeamDriver_4", "KeyTeamDriver_5", "KeyTeamDriver_6", "KeyTeamDriver_7", "KeyTeamDriver_8", "KeyTeamDriver_9",
            "KeyTeamDriver_10", "KeyTeamDriver_11", "KeyTeamDriver_12", "KeyTeamDriver_13", "KeyTeamDriver_14",
            "KeyTeamDriver_15", "KeyTeamDriver_16", "KeyTeamDriver_17", "KeyTeamDriver_18", "KeyTeamDriver_19",
            "KeyTeamDriver_20",
        ],
    ),
    ("AIgridExpectation", &["DriverInPole_7", "DriverInPole_8", "DriverInPole_9", "DriverInPole_10"]),
    ("AIgridPreviousGood", &["EventChallenger_7", "EventChallenger_8", "EventChallenger_9", "EventChallenger_10"]),
    (
        "DemoDerbyHighlight",
        &[
            "Demo_Derby_01", "Demo_Derby_02", "Demo_Derby_03", "Demo_Derby_04", "Demo_Derby_05", "Demo_Derby_06",
            "Demo_Derby_07", "Demo_Derby_08", "Demo_Derby_09", "Demo_Derby_10",
        ],
    ),
    ("PlayergridDriverOfferNoDamage", &["Driver Offer_04"]),
    // The race.
    ("cleanStart", &["cleanStart_4"]),
    ("pos1st", &["pos1st_1"]),
    ("firstAnd2nd05s", &["firstAnd2nd05s_4", "firstAnd2nd05s_5"]),
    ("Team12Win", &["Team12Win_2"]),
    ("tyreLightDamage", &["tyreLightDamage_1", "tyreLightDamage_2"]),
    ("frontTyreLightDamage", &["frontTyreLightDamage_1"]),
    ("rearTyreLightDamage", &["rearTyreLightDamage_1"]),
    (
        "damage36",
        &[
            "03_Damage/HeavyDamageImpact_ok_1", "03_Damage/HeavyDamageImpact_ok_2", "03_Damage/HeavyDamageImpact_ok_3", "03_Damage/HeavyDamageImpact_ok_4",
            "03_Damage/HeavyDamageImpact_ok_5", "03_Damage/HeavyDamageImpact_ok_6",
        ],
    ),
    // `lossFrontWing` is `wing_fr`, the right half ([`super::part_id`]).
    ("carDamLossFrontWing", &["carDamLossRightWing_1", "carDamLossRightWing_2"]),
    ("driver17Term", &["driverTerm_1"]),
    ("teammate6_2nd", &["teammate6_2nd_1"]),
    ("teammate1_eb", &["team1BlownEng_2"]),
    ("teammate2_eb", &["team2BlownEng_2", "team2BlownEng_3"]),
    ("teammate3_eb", &["team3BlownEng_2"]),
    ("teammate4_eb", &["team4BlownEng_2"]),
    ("teammate5_eb", &["team5BlownEng_2"]),
    ("teammate6_eb", &["team6BlownEng_2"]),
    ("teammate7_eb", &["team7BlownEng_2"]),
    ("teammate8_eb", &["team8BlownEng_2"]),
    ("teammate9_eb", &["team9BlownEng_2"]),
    ("teammate10_eb", &["team10BlownEng_2"]),
    ("teammate11_eb", &["team11BlownEng_2"]),
    ("teammate12_eb", &["team12BlownEng_2"]),
    ("teammate13_eb", &["team13BlownEng_2"]),
    ("teammate14_eb", &["team14BlownEng_2"]),
    // Disciplines.
    ("greatDrift", &["Drift_Awesome_1", "Drift_Awesome_2", "Drift_Awesome_3"]),
    ("ddbigAccidentMany", &["ddbigAccident_3"]),
    ("CrossOverAccident", &["CrossOverAccident_1"]),
    ("leMansBodyDam", &["BodyDamLeMan2"]),
    // The garage.
    ("End_Event_Win", &["win_man_1", "win_man_2", "win_man_3", "win_man_4"]),
    // It has a message here only.
    ("driftFlag", &["drift_zone_3"]),
];

/// Speeches of our own: name, folder, files.
const SPEECHES: [(&str, &str, &[&str]); 12] = [
    (
        "extraEncourage",
        "07_performance",
        &["playerEncourage3", "playerEncourage5", "playerEncourage6", "playerEncourage8", "playerEncourage10"],
    ),
    ("extraEncourage4th", "07_performance", &["playerEncourage4"]),
    ("extraEncouragePack", "07_performance", &["playerEncourage7"]),
    ("extraEncourageGain", "07_performance", &["playerEncourage9"]),
    ("extraPos2ndGap5", "04_position", &["pos2ndGap5_1", "pos2ndGap5_2"]),
    ("extraRavenwest", "Extra_Lines", &["PU_Pit_Chief_11", "PU_Pit_Chief_12"]),
    ("extraBumperFront", "03_Damage", &["carDamBumper_1"]),
    ("extraBumperRear", "03_Damage", &["carDamBumper_2"]),
    // Take 2 of three: the other two claim a track record.
    ("extraMateFastest", "07_performance", &["teamLapRecord_2"]),
    ("extraFlagZone", "13_drift", &["drift_zone_1"]),
    ("extraOneOut", "14_dderby", &["ddbigAccident_1", "ddbigAccident_2"]),
    ("extraOnRoof", "14_dderby", &["DDroof_1", "DDroof_2", "DDroof_3"]),
];

/// The driver offers' introductions that `driver_offer.race_intro_speech` names and the bank
/// does not have: the name asked for, and the file.
const OFFERS: [(&str, &str); 2] = [("driverofferintro_21d", "driverofferintro_21"), ("driverofferintro_42", "driverofferintro_42")];

/// The derby's drivers whose name the lines say: `driver.id`, the wreck's line `DDAnTerminal` and
/// the barrier's `AI1HitBarrier_n`. The original pairs both sets with the same numbers, but the
/// recordings count from different drivers (docs/EXTRA_SPEECH.md section 1).
const DERBY: [(i32, u32, u32); 17] = [
    (547, 1, 1),
    (550, 3, 4),
    (551, 4, 5),
    (552, 5, 6),
    (553, 6, 7),
    (554, 7, 8),
    (555, 8, 9),
    (556, 9, 10),
    (557, 10, 11),
    (558, 11, 12),
    (559, 12, 13),
    (560, 13, 14),
    (561, 14, 15),
    (562, 15, 16),
    (563, 16, 17),
    (564, 17, 18),
    (565, 18, 19),
];

/// Le Mans teams whose loss has a line: `team.id`, the lines for a team with one car or more,
/// and those that say "both".
const TEAMS: [(i32, &[u32], &[u32]); 8] = [
    (17, &[2], &[1]),
    (28, &[3], &[4]),
    (39, &[6], &[5]),
    (45, &[7, 8], &[]),
    (61, &[], &[9, 10]),
    (62, &[11], &[]),
    (64, &[14], &[13]),
    (68, &[], &[15]),
];

/// What the guide says after a retired event, by whether an easier level is left. The original
/// has both speeches, a message for the second and nothing that posts it.
pub const RETIRED: [&str; 2] = ["End_Event_Retired_Easy", "extra_End_Event_Retired_Hard"];

/// Whether a derby driver has lines of his own.
pub(super) fn named_in_derby(driver: i32) -> bool {
    DERBY.iter().any(|d| d.0 == driver)
}

#[derive(Clone, Copy)]
enum Op {
    Over(f32),
    Under(f32),
    Is(f32),
    Not(f32),
    Same(Param),
}

impl Op {
    fn condition(self, param: Param) -> Condition {
        let (op, second, value) = match self {
            Self::Over(v) => (0, 0, v),
            Self::Under(v) => (1, 0, v),
            Self::Is(v) => (2, 0, v),
            Self::Not(v) => (3, 0, v),
            Self::Same(p) => (13, p as usize, UNSET),
        };
        Condition { param: param as usize, op, second, value }
    }
}

struct Extra {
    event: &'static str,
    group: &'static str,
    name: String,
    speech: String,
    /// Among the extra messages of the event; all of them rank behind the original's.
    priority: u32,
    /// Seconds the message may wait in the queue.
    queue: f32,
    repetition: f32,
    in_race: u16,
    /// The moment is over at once: conditions are not asked again before it plays.
    moment: bool,
    last: bool,
    /// None of its group again before other lines have played.
    exclusive: bool,
    when: Vec<(Param, Op)>,
}

fn extra(event: &'static str, group: &'static str, speech: &str, when: &[(Param, Op)]) -> Extra {
    Extra {
        event,
        group,
        name: format!("extra_{speech}"),
        speech: speech.to_owned(),
        priority: 4,
        queue: 3.,
        repetition: 20.,
        in_race: 1,
        moment: false,
        last: false,
        exclusive: false,
        when: when.to_vec(),
    }
}

impl Extra {
    fn named(mut self, name: &str) -> Self {
        self.name = format!("extra_{name}");
        self
    }
    fn priority(mut self, priority: u32) -> Self {
        self.priority = priority;
        self
    }
    fn waits(mut self, seconds: f32) -> Self {
        self.queue = seconds;
        self
    }
    fn times(mut self, in_race: u16, repetition: f32) -> Self {
        (self.in_race, self.repetition) = (in_race, repetition);
        self
    }
    fn moment(mut self) -> Self {
        self.moment = true;
        self
    }
    fn exclusive(mut self) -> Self {
        self.exclusive = true;
        self
    }
    fn last(mut self) -> Self {
        self.last = true;
        self
    }
}

fn messages() -> Vec<Extra> {
    use Op::*;
    let mut all = vec![
        extra("Position", "inRacePos2nd", "extraPos2ndGap5", &[(ExtraGapAhead, Over(4.7)), (ExtraGapAhead, Under(5.3))])
            .priority(2)
            .waits(2.)
            .times(2, 60.),
        extra("Position", "inRacePos4th", "pos4thGap3", &[(ExtraGapAhead, Over(2.7)), (ExtraGapAhead, Under(3.3))])
            .priority(2)
            .waits(2.)
            .times(2, 60.),
        // As the two original lines about the leading team, which a player in the lead never hears.
        extra(
            "Position",
            "inRaceCarFirst",
            "extraRavenwest",
            &[(LeadingCarTeam, Is(1.)), (LeadTimeInCurrentPos, Over(30.)), (RaceTime, Over(50.)), (PlayerPos, Not(1.))],
        )
        .priority(2)
        .times(1, 45.),
    ];
    // Encouragement: a clean stretch at speed, away from the last lap's own lines.
    let steady = [
        (RaceTime, Over(75.)),
        (NoCollisionTime, Over(20.)),
        (PlTimeInCurrentPos, Over(20.)),
        (PlayerCarSpeed, Over(60.)),
        (PlayerLapDist, Over(0.1)),
        (PlayerLapDist, Under(0.85)),
        (IsTestDrive, Is(0.)),
        (InIntroRace, Is(0.)),
        (IsHeadToHead, Is(0.)),
        (DroveOffTrack, Is(0.)),
        (WrongWayTime, Under(0.1)),
        (PlayerPos, Not(1.)),
    ];
    let steady_and = |more: &[(Param, Op)]| [&steady[..], more].concat();
    all.extend([
        extra("Performance", "extra", "extraEncourageGain", &steady_and(&[(ExtraGaining, Is(1.)), (ExtraGapAhead, Under(3.))])).times(2, 90.).exclusive(),
        extra("Performance", "extra", "extraEncourage4th", &steady_and(&[(PlayerPos, Is(4.)), (ExtraGapAhead, Under(3.))])).exclusive(),
        extra(
            "Performance",
            "extra",
            "extraEncouragePack",
            &steady_and(&[(PlayerPos, Over(4.)), (ExtraGapAhead, Under(1.5)), (ExtraGapBehind, Under(1.5))]),
        )
        .exclusive(),
        extra("Performance", "extra", "extraEncourage", &steady_and(&[(PlayerPos, Under(9.)), (TotalDam, Under(20.))]))
            .priority(5)
            .times(2, 120.)
            .exclusive(),
        // The original says as the lap begins that it is the last.
        extra(
            "Strategy",
            "extra",
            "mathChanceTop3",
            &[
                (InRace, Is(1.)),
                (IsFinalRace, Is(0.)),
                (PlayerLap, Same(CurrentTrackLaps)),
                (PlayerLapDist, Over(0.15)),
                (PlayerLapDist, Under(0.6)),
                (PlayerPos, Over(3.)),
                (PlayerPos, Under(7.)),
                (NumCarsInRace, Over(6.)),
            ],
        ),
        // Damage.
        extra("CarDamage", "extra", "carDamWindScreen", &[(ExtraWindscreen, Is(1.)), (IsPlayerCarOpenCockpit, Is(0.)), (InIntroRace, Is(0.))]).moment(),
        extra("CarDamage", "extra", "extraBumperFront", &[(ExtraBumperFront, Is(1.)), (InIntroRace, Is(0.))]).moment(),
        extra("CarDamage", "extra", "extraBumperRear", &[(ExtraBumperRear, Is(1.)), (InIntroRace, Is(0.))]).moment(),
        extra("CarDamage", "extra", "sponCarDamageLimit_4", &[(ExtraSponsorLimit, Is(1.)), (TotalDam, Over(70.))])
            .priority(2)
            .waits(5.),
        extra("LeMans", "leMansRace", "carDamHeadLight1", &[(ExtraHeadlights, Is(1.))]).moment(),
        extra("LeMans", "leMansRace", "carDamHeadLight2", &[(ExtraHeadlights, Is(2.))]).moment(),
        // The team mate, the first race, the finishes.
        extra("Teammates", "extra", "extraMateFastest", &[(ExtraMateFastest, Is(1.)), (InRace, Is(1.))])
            .waits(2.)
            .times(2, 90.)
            .moment(),
        extra(
            "IntroRace",
            "inIntroRace",
            "introCrash",
            &[(PlayerCollision, Is(1.)), (DamLastAccident, Over(8.)), (TerminalDam, Is(0.))],
        )
        .times(2, 30.)
        .moment(),
        extra("Touge", "extra", "posChangeDueToPenalties", &[(ExtraPenaltyCost, Is(1.))]).waits(5.).times(1, 0.),
        extra(
            "LeMans",
            "leMansEnd",
            "leMans24Hours",
            // The original announces every other place here.
            &[(Is24HourLeMans, Is(1.)), (PlayerPos, Over(6.)), (PlayerPos, Under(15.))],
        )
        .priority(1)
        .last(),
        // Drift.
        extra("Drift", "DrifBattle", "driftFlag", &[(ExtraFlagTouched, Is(1.))]).waits(1.).times(3, 25.).moment(),
        extra("Drift", "DrifBattle", "extraFlagZone", &[(ExtraFlagZone, Is(1.)), (RaceTime, Over(30.))]).waits(1.),
        extra(
            "Drift",
            "DrifBattle",
            "driftOffRacingLine",
            &[(IsDrifting, Is(1.)), (ExtraLineDistance, Over(6.)), (DroveOffTrack, Is(0.)), (RaceTime, Over(30.))],
        )
        .priority(5)
        .waits(1.)
        .times(2, 40.),
        // The derby.
        extra("DD", "ddRace", "extraOnRoof", &[(ExtraRoofTime, Over(0.6))]).priority(1).waits(1.).times(2, 20.),
        extra("DD", "extra", "extraEliminated", &[(TerminalDam, Is(1.))]).priority(1).moment().last(),
        extra("DD", "AICarOut", "extraOneOut", &[(ExtraOut, Is(-1.))]).waits(1.).times(4, 5.).moment(),
    ]);
    for (driver, wreck, barrier) in DERBY {
        let id = driver as f32;
        let wreck = extra("DD", "AICarOut", &format!("DDA{wreck}Terminal"), &[(ExtraOut, Is(id))]);
        let hit = format!("AI1HitBarrier{}", if barrier == 1 { String::new() } else { format!("_{barrier}") });
        let hit = extra("DD", "AIHitBarrier", &hit, &[(ExtraWallDriver, Is(id)), (ExtraOut, Not(id))]);
        all.push(wreck.named(&format!("out_{driver}")).priority(3).waits(1.).moment());
        all.push(hit.named(&format!("barrier_{driver}")).waits(1.).times(1, 5.).moment());
    }
    for (team, one, both) in TEAMS {
        let out = (ExtraTeamOut, Is(team as f32));
        if !one.is_empty() {
            let when = if both.is_empty() { vec![out] } else { vec![out, (ExtraTeamOutCars, Is(1.))] };
            all.push(extra("LeMans", "leMansRace", &format!("extraTeam{team}"), &when).moment());
        }
        if !both.is_empty() {
            all.push(extra("LeMans", "leMansRace", &format!("extraTeam{team}Both"), &[out, (ExtraTeamOutCars, Over(1.))]).moment());
        }
    }
    all.push(extra("FE_SPEECH", "General", "End_Event_Retired_Hard", &[]).priority(1).waits(0.5).times(0, 0.));
    all
}

/// Adds the extra takes and speeches to the bank.
pub(super) fn extend_bank(bank: &mut Bank) {
    for (name, files) in TAKES {
        if let Some(s) = bank.find(name) {
            let speech = &mut bank.speeches[s];
            speech.variations.extend(files.iter().map(|f| f.to_string()));
        }
    }
    let mut add = |name: &str, folder: &str, files: Vec<String>, pa: bool| {
        bank.speeches.push(Speech { name: name.to_owned(), folder: folder.to_owned(), long: None, variations: files, pa });
    };
    for (name, folder, files) in SPEECHES {
        // The derby's announcer speaks over the stadium's loudspeakers.
        add(name, folder, files.iter().map(|f| f.to_string()).collect(), folder == "14_dderby");
    }
    // The reminder borrows the first visit's line, which has one wording.
    add("extraOffersReminder", "00_garage", vec!["Driver_Offers_2".into(), "Driver_Offers".into()], false);
    // `ddEliminated` names files of another folder.
    add("extraEliminated", "14_dderby", (1..=3).map(|n| format!("Ddeliminated_{n}")).collect(), true);
    for (name, file) in OFFERS {
        add(name, "01_grd_highlights", vec![file.to_owned()], false);
    }
    for (team, one, both) in TEAMS {
        let files = |list: &[u32]| list.iter().map(|n| format!("LeMansTerm_{n}")).collect::<Vec<_>>();
        if !one.is_empty() {
            add(&format!("extraTeam{team}"), "08_accidents", files(one), false);
        }
        // With two cars the lines for one fit as well.
        add(&format!("extraTeam{team}Both"), "08_accidents", files(&[one, both].concat()), false);
    }
}

/// Adds the extra messages.
pub(super) fn extend(rules: &mut Rules) {
    // The original's derby lines by name: ours replace them, as most of them name another driver.
    let behind = |event: usize| rules.messages.iter().filter(|m| m.event == event).map(|m| m.priority).max().unwrap_or(0);
    let behind: Vec<u32> = (0..rules.events.len()).map(behind).collect();
    let named = |m: &Message| m.name.starts_with("bigAccident") || m.name.ends_with("HitBarrier");
    for g in 0..rules.groups.len() {
        let derby = rules.events[rules.groups[g].event].kind == "DD";
        if derby {
            let messages = &rules.messages;
            rules.groups[g].messages.retain(|&m| !named(&messages[m]));
        }
    }
    if let (Some(m), Some(s)) = (rules.message("Driver_Offers_Reminder"), rules.bank.find("extraOffersReminder")) {
        rules.messages[m].speech = Some(s);
    }
    for x in messages() {
        debug_assert!(SLICE.contains(&x.event) || x.event == "FE_SPEECH");
        let Some(event) = rules.events.iter().position(|e| e.kind == x.event) else { continue };
        let Some(speech) = rules.bank.find(&x.speech) else { continue };
        let found = rules.events[event].groups.iter().copied().find(|&g| rules.groups[g].name == x.group);
        let group = found.unwrap_or_else(|| {
            rules.groups.push(super::Group {
                name: x.group.to_owned(),
                event,
                delay: 0.,
                conditions: Vec::new(),
                messages: Vec::new(),
            });
            let g = rules.groups.len() - 1;
            rules.events[event].groups.push(g);
            g
        });
        rules.groups[group].messages.push(rules.messages.len());
        rules.messages.push(Message {
            name: x.name,
            event,
            group,
            speech: Some(speech),
            // The menus post by name, and there is no other line to give way to.
            priority: if x.event == "FE_SPEECH" { x.priority } else { behind[event] + x.priority },
            queue_value: x.queue,
            repetition: x.repetition,
            max_total: 0,
            max_race: x.in_race,
            max_event: 0,
            name_to_say: 4,
            linked: 0,
            user_data: 0.,
            delay: 0.,
            exclusive: x.exclusive,
            is_event: x.moment,
            keep: 0.,
            ignore_queue: false,
            // The menus' lines all do.
            ignore_silence: x.event == "FE_SPEECH",
            is_final: x.last,
            conditions: x.when.iter().map(|&(p, op)| op.condition(p)).collect(),
        });
    }
}

/// How the car of the race looks to the lines above, beyond what the original's collector reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    /// The player's windscreen is smashed, its headlights broken and present.
    pub windscreen: bool,
    pub headlights: [u32; 2],
    /// The front or the rear bumper came loose this tick.
    pub bumpers: [bool; 2],
    /// The player's car lies on its roof or side.
    pub on_roof: bool,
    /// Metres from the racing line; a flag of the drift event was touched; the car is near one.
    pub line_distance: f32,
    pub flag_touched: bool,
    pub flag_zone: bool,
    /// Touge: first on the road, second with the penalties.
    pub penalty_cost: bool,
    /// A sponsor on the car asks for no damage, and a damage light is on.
    pub sponsor_limit: bool,
    /// Where each race entry's car is (m).
    pub places: Vec<[f32; 3]>,
}

/// Seconds a passing event stays known, so that a message can meet it.
const HOLD: f32 = 1.5;
/// The same for what stays as it is, such as a broken windscreen: the line may come once the
/// engineer has finished another one.
const LASTING: f32 = 8.;
/// A gap nobody drives.
const NO_GAP: f32 = 1e6;

/// The state behind the `extra…` parameters.
#[derive(Clone, Debug)]
pub(super) struct Collector {
    clock: f32,
    seen: Option<View>,
    windscreen: f32,
    headlights: (f32, f32),
    bumpers: [f32; 2],
    flag: f32,
    roof: f32,
    /// The gaps ahead and behind (s), and the gap ahead of some seconds ago: when, to which car,
    /// in laps.
    gaps: [f32; 2],
    before: (f32, usize, f64),
    gaining: bool,
    /// The car out, the car at the wall, the team out and its cars: until when, and who.
    out: (f32, f32),
    wall: (f32, f32),
    team: (f32, f32, f32),
    /// The race's fastest lap, each car's laps, and until when the team mate's is news.
    fastest: f64,
    laps: Vec<u32>,
    mate: f32,
    /// Since when enough cars stand together, and until when the pile-up is news or old.
    pile: f32,
    pile_news: f32,
    pile_old: f32,
}
impl Default for Collector {
    fn default() -> Self {
        Self {
            clock: 0.,
            seen: None,
            windscreen: 0.,
            headlights: (0., 0.),
            bumpers: [0.; 2],
            flag: 0.,
            roof: 0.,
            gaps: [NO_GAP; 2],
            before: (0., usize::MAX, 0.),
            gaining: false,
            out: (0., 0.),
            wall: (0., 0.),
            team: (0., 0., 0.),
            fastest: f64::INFINITY,
            laps: Vec::new(),
            mate: 0.,
            pile: 0.,
            pile_news: 0.,
            pile_old: 0.,
        }
    }
}

impl Collector {
    pub(super) fn update(&mut self, v: &RaceView, dt: f32) {
        let Some(now) = &v.extra else { return };
        self.clock += dt;
        let until = self.clock + HOLD;
        let lasting = self.clock + LASTING;
        // What changed on the player's car. The first view of a race is no news.
        if let Some(old) = &self.seen {
            if now.windscreen && !old.windscreen {
                self.windscreen = lasting;
            }
            let [broken, of] = now.headlights;
            if broken > old.headlights[0] {
                self.headlights = (lasting, if broken >= of { 2. } else { 1. });
            }
        }
        for (held, loose) in self.bumpers.iter_mut().zip(now.bumpers) {
            if loose {
                *held = lasting;
            }
        }
        if now.flag_touched {
            self.flag = until;
        }
        self.roof = if now.on_roof { self.roof + dt } else { 0. };
        self.gaps(v);
        self.losses(v, until);
        self.laps(v, until);
        self.pile_up(v, now, dt);
        self.seen = Some(View { places: Vec::new(), ..now.clone() });
    }

    /// Real gaps: the progress between two cars at the player's last lap time. The original's
    /// `playerTime` parameters compare mean lap times instead.
    fn gaps(&mut self, v: &RaceView) {
        let Some(me) = v.entries.get(v.player) else { return };
        let mean = || if me.progress > 0.2 { me.time / me.progress } else { 0. };
        let lap = me.last_lap.unwrap_or_else(mean);
        let at = |position: usize| v.entries.iter().position(|e| e.position == position && !e.finished && !e.terminal);
        let laps = |car: Option<usize>| car.map(|k| (v.entries[k].progress - me.progress).abs());
        let seconds = |laps: Option<f64>| laps.filter(|_| lap > 0.).map_or(NO_GAP, |d| (d * lap) as f32);
        let ahead = me.position.checked_sub(1).filter(|&p| p > 0).and_then(at);
        self.gaps = [seconds(laps(ahead)), seconds(laps(at(me.position + 1)))];
        let car = ahead.unwrap_or(usize::MAX);
        let now = laps(ahead).unwrap_or(0.);
        let (when, who, old) = self.before;
        if who != car || self.clock - when > 15. {
            // Half a second won in the last quarter of a minute.
            self.gaining = who == car && ahead.is_some() && (old - now) * lap > 0.5;
            self.before = (self.clock, car, now);
        }
    }

    fn losses(&mut self, v: &RaceView, until: f32) {
        for &(car, status) in v.status_changes.iter().filter(|c| c.0 != v.player) {
            let Some(e) = v.entries.get(car).filter(|_| status != 7) else { continue };
            self.out = (until, if named_in_derby(e.driver) { e.driver as f32 } else { -1. });
            let team = || v.entries.iter().filter(|o| e.team > 0 && o.team == e.team);
            if team().count() > 0 && team().all(|o| o.terminal) {
                self.team = (until - HOLD + LASTING, e.team as f32, team().count() as f32);
            }
        }
        for c in v.contacts.iter().filter(|c| c.car != v.player && c.other.is_none()) {
            if let Some(e) = v.entries.get(c.car).filter(|e| !e.terminal && named_in_derby(e.driver)) {
                self.wall = (until, e.driver as f32);
            }
        }
    }

    fn laps(&mut self, v: &RaceView, until: f32) {
        self.laps.resize(v.entries.len(), 0);
        for (k, e) in v.entries.iter().enumerate() {
            if e.laps <= self.laps[k] {
                continue;
            }
            self.laps[k] = e.laps;
            let Some(time) = e.last_lap else { continue };
            if time < self.fastest {
                // The first lap counts, but starts from the grid.
                if e.laps > 1 && v.teammate == Some(k) {
                    self.mate = until;
                }
                self.fastest = time;
            }
        }
    }

    /// Four cars or more that stand within ten metres of one of them for half a second; news
    /// once a minute. The original's own count is reset with every sweep over the cars and
    /// never lasts that long.
    fn pile_up(&mut self, v: &RaceView, now: &View, dt: f32) {
        if !v.kind.derby || self.clock < self.pile_old {
            return;
        }
        let still = |k: usize| v.entries.get(k).is_some_and(|e| e.speed < 3.);
        let near = |a: [f32; 3], b: [f32; 3]| (a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2) < 100.;
        let standing: Vec<[f32; 3]> = now.places.iter().enumerate().filter(|(k, _)| still(*k)).map(|(_, &p)| p).collect();
        let most = standing.iter().map(|&a| standing.iter().filter(|&&b| near(a, b)).count()).max().unwrap_or(0);
        self.pile = if v.started && v.clock > 10. && most >= 4 { self.pile + dt } else { 0. };
        if self.pile > 0.5 {
            (self.pile, self.pile_news, self.pile_old) = (0., self.clock + HOLD, self.clock + 60.);
        }
    }

    pub(super) fn publish(&self, v: &RaceView, p: &mut Params) {
        let Some(now) = &v.extra else { return };
        let fresh = |until: f32| until > self.clock;
        let held = |(until, value): (f32, f32)| if until > self.clock { value } else { 0. };
        p.flag(ExtraWindscreen, fresh(self.windscreen));
        p.set(ExtraHeadlights, held(self.headlights));
        p.flag(ExtraBumperFront, fresh(self.bumpers[0]));
        p.flag(ExtraBumperRear, fresh(self.bumpers[1]));
        p.flag(ExtraSponsorLimit, now.sponsor_limit);
        p.set(ExtraGapAhead, self.gaps[0]);
        p.set(ExtraGapBehind, self.gaps[1]);
        p.flag(ExtraGaining, self.gaining);
        p.flag(ExtraMateFastest, fresh(self.mate));
        p.flag(ExtraPenaltyCost, now.penalty_cost);
        p.flag(ExtraFlagTouched, fresh(self.flag));
        p.flag(ExtraFlagZone, now.flag_zone);
        p.set(ExtraLineDistance, now.line_distance);
        p.set(ExtraRoofTime, self.roof);
        p.set(ExtraOut, held(self.out));
        p.set(ExtraWallDriver, held(self.wall));
        p.set(ExtraTeamOut, held((self.team.0, self.team.1)));
        p.set(ExtraTeamOutCars, held((self.team.0, self.team.2)));
        // The two values the original keeps at 0.
        p.set(NumPiledUpCars, if fresh(self.pile_news) { 4. } else { 0. });
        p.set(PileUpTime, if fresh(self.pile_news) { 1. } else { 0. });
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CareerRace, Contact, Entry, Kind, LINE_RATE, Line, Manager, read};
    use super::*;
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    fn root() -> PathBuf {
        std::env::var_os("GRID_GAME_ROOT").expect("GRID_GAME_ROOT").into()
    }
    /// The shipped table, and with the extra lines.
    fn tables(root: &Path) -> [Rules; 2] {
        let mut bank = Bank::parse(&read(root, "audioEventSpeech.bin").unwrap()).unwrap();
        let rules = |bank| Rules::parse(&read(root, "eventSpeech.bin").unwrap(), bank).unwrap();
        let shipped = rules(bank.clone());
        extend_bank(&mut bank);
        let mut extended = rules(bank);
        extend(&mut extended);
        [shipped, extended]
    }

    /// Extra content is off in the tests: what the game loads is the shipped table.
    #[test]
    #[ignore = "requires the purchased GRID installation (GRID_GAME_ROOT)"]
    fn without_extra_content_the_table_is_the_shipped_one() {
        let [shipped, extended] = tables(&root());
        let loaded = Rules::load(&root()).unwrap();
        assert_eq!(format!("{loaded:?}"), format!("{shipped:?}"));
        assert_ne!(format!("{loaded:?}"), format!("{extended:?}"));
        let bank = Bank::load(&root()).unwrap();
        assert_eq!(bank.speeches, shipped.bank.speeches);
    }

    /// Every name of the tables above is one of the shipped data, every file exists, and the
    /// original's messages keep their place, limits and conditions.
    #[test]
    #[ignore = "requires the purchased GRID installation (GRID_GAME_ROOT)"]
    fn the_extra_lines_exist_and_leave_the_shipped_messages_alone() {
        let root = root();
        let [shipped, extended] = tables(&root);
        for (name, _) in TAKES {
            assert!(shipped.bank.find(name).is_some(), "{name}");
        }
        let extra = messages();
        assert_eq!(extended.messages.len(), shipped.messages.len() + extra.len(), "an event or a speech is missing");
        // The play counts are kept by name; the shipped names repeat among themselves.
        let mut names: HashSet<_> = shipped.messages.iter().map(|m| &m.name).collect();
        for m in &extended.messages[shipped.messages.len()..] {
            assert!(names.insert(&m.name), "{}", m.name);
        }
        for (a, b) in shipped.messages.iter().zip(&extended.messages) {
            if a.name != "Driver_Offers_Reminder" {
                assert_eq!(format!("{a:?}"), format!("{b:?}"));
            }
        }
        for speech in &extended.bank.speeches {
            let shipped = shipped.bank.find(&speech.name).map(|s| &shipped.bank.speeches[s]);
            let known = |f: &String| shipped.is_some_and(|s| s.variations.contains(f));
            assert!(shipped.is_some() || !speech.variations.is_empty(), "{}", speech.name);
            for file in speech.variations.iter().filter(|f| !known(f)) {
                let line = speech.line("", file);
                assert!(grid_formats::game_fs::is_file(line.path(&root, "en")), "{}/{file}", speech.folder);
            }
        }
        // Within its event an extra message ranks behind every one of the original's.
        for m in &extended.messages[shipped.messages.len()..] {
            let first = shipped.messages.iter().filter(|o| o.event == m.event).all(|o| o.priority < m.priority);
            assert!(m.name.starts_with("extra_") && (first || extended.events[m.event].kind == "FE_SPEECH"), "{}", m.name);
        }
        assert!(super::RETIRED.iter().all(|m| extended.message(m).is_some()));
    }

    fn entry(position: usize, driver: i32, team: i32) -> Entry {
        Entry { position, driver, team, ai: true, racing: true, speed: 40., grid: position - 1, ..Default::default() }
    }

    /// The lines a race of `seconds` plays: eight cars, a minute a lap and two seconds apart,
    /// the player in `place`; `at` fills the view at each time.
    fn race(place: usize, seconds: f32, mut at: impl FnMut(f32, &mut RaceView)) -> Vec<(f32, String)> {
        let root = root();
        let [_, rules] = tables(&root);
        let mut manager = Manager::new(Arc::new(rules), 1);
        let mut collector = super::super::Collector::default();
        let exists = |line: &Line| grid_formats::game_fs::is_file(line.path(&root, "en"));
        let (dt, mut t, mut ends, mut played) = (1. / 60., 0f32, 0f32, Vec::new());
        while t < seconds {
            let mut others = (1..=8).filter(|&p| p != place);
            let mut v = RaceView {
                started: true,
                clock: f64::from(t),
                track_laps: 20,
                teammate_number: -1,
                extra: Some(View { places: vec![[0.; 3]; 8], ..Default::default() }),
                ..Default::default()
            };
            for k in 0..8 {
                let position = if k == 0 { place } else { others.next().unwrap() };
                let progress = (f64::from(t) - 2. * position as f64) / 60.;
                let mut e = entry(position, 546 + k, k + 2);
                e.ai = k != 0;
                (e.time, e.progress) = (f64::from(t), progress);
                (e.laps, e.arc) = (progress as u32, progress.rem_euclid(1.) as f32 * 1000.);
                e.last_lap = (e.laps > 0).then_some(60.);
                v.extra.as_mut().unwrap().places[k as usize] = [100. * k as f32, 0., 0.];
                v.entries.push(e);
            }
            at(t, &mut v);
            let params = collector.update(&v, dt).clone();
            if let Some(line) = manager.frame(dt, &params, t < ends, false, &exists).play {
                let bytes = grid_formats::game_fs::read(line.path(&root, "en")).unwrap().len();
                ends = t + bytes as f32 / 2. / LINE_RATE as f32;
                println!("speech version=1 t={t:.1} message={} file={}", line.message, line.file);
                played.push((t, line.message));
            }
            t += dt;
        }
        played
    }
    fn has(played: &[(f32, String)], names: &[&str]) {
        for name in names {
            assert!(played.iter().any(|(_, m)| m == &format!("extra_{name}")), "{name}: {played:?}");
        }
    }
    fn once(t: f32, at: f32) -> bool {
        (at..at + 1. / 60.).contains(&t)
    }

    /// Each situation speaks its line.
    #[test]
    #[ignore = "requires the purchased GRID installation (GRID_GAME_ROOT)"]
    fn the_situations_play_their_lines() {
        println!("== damage of the car");
        let played = race(6, 150., |t, v| {
            let x = v.extra.as_mut().unwrap();
            x.windscreen = t > 30.;
            x.bumpers = [once(t, 60.), once(t, 90.)];
            x.sponsor_limit = t > 120.;
            v.car = super::super::Car { components: [if t > 119. { 0.9 } else { 0. }; 6], engine: 0.8, limit: 1., density: 1., ..Default::default() };
        });
        has(&played, &["carDamWindScreen", "extraBumperFront", "extraBumperRear", "extraEncourage"]);
        println!("== encouragement: fourth, catching the car ahead, in the pack");
        let mut lines = race(4, 150., |_, _| {});
        lines.extend(race(6, 200., |t, v| {
            v.entries.iter_mut().filter(|e| e.position < 6).for_each(|e| e.progress += f64::from((4. - 0.05 * t).max(0.)) / 60.);
        }));
        lines.extend(race(7, 150., |_, v| {
            // The cars ahead and behind a second away.
            let near = |e: &Entry| if e.position == 6 { -1. } else if e.position == 8 { 1. } else { 0. };
            v.entries.iter_mut().for_each(|e| e.progress += near(e) / 60.);
        }));
        has(&lines, &["extraEncourage4th", "extraEncourageGain", "extraEncouragePack"]);
        println!("== Le Mans: a headlight, then both; the two cars of team 28 out");
        let played = race(3, 200., |t, v| {
            v.kind = Kind { le_mans: true, le_mans_24: true, ..Default::default() };
            v.extra.as_mut().unwrap().headlights = [u32::from(t > 30.) + u32::from(t > 60.), 2];
            v.entries[4].team = 28;
            v.entries[5].team = 28;
            v.entries[4].terminal = t > 100.;
            v.entries[5].terminal = t > 130.;
            v.status_changes = [(4, 100.), (5, 130.)].into_iter().filter(|&(_, at)| once(t, at)).map(|(k, _)| (k, 3)).collect();
        });
        has(&played, &["carDamHeadLight1", "carDamHeadLight2", "extraTeam28Both"]);
        println!("== a derby: driver 551 at the wall, 553 out, a driver without a name out, the roof");
        let played = race(3, 140., |t, v| {
            v.kind = Kind { derby: true, ..Default::default() };
            v.entries[7].driver = 548;
            v.contacts = if once(t, 30.) { vec![Contact { car: 5, other: None }] } else { Vec::new() };
            v.status_changes = [(7, 60.), (2, 90.)].into_iter().filter(|&(_, at)| once(t, at)).map(|(k, _)| (k, 3)).collect();
            v.entries[7].terminal = t > 60.;
            v.entries[2].terminal = t > 90.;
            v.extra.as_mut().unwrap().on_roof = t > 120.;
        });
        has(&played, &["barrier_551", "extraOneOut", "extraOnRoof"]);
        println!("== a Pro Touge the penalties lose");
        let played = race(2, 60., |t, v| {
            v.entries.truncate(2);
            v.entries[1].position = 1;
            v.kind = Kind { touge: true, ..Default::default() };
            v.extra.as_mut().unwrap().penalty_cost = t > 30.;
        });
        has(&played, &["posChangeDueToPenalties"]);
        println!("== a Drift Battle: a flag touched, then wide of the line");
        let played = race(3, 150., |t, v| {
            v.kind = Kind { drift: true, drift_battle: true, ..Default::default() };
            v.drift = Some(super::super::DriftState { ahead: 2, total: 4000., ..Default::default() });
            v.extra.as_mut().unwrap().flag_touched = once(t % 30., 20.);
        });
        has(&played, &["driftFlag"]);
        println!("== the gaps ahead, the last lap out of the podium places, the team mate's fastest lap");
        let far = |v: &mut RaceView, seconds: f64| {
            for e in v.entries[1..].iter_mut().filter(|e| e.position == 1) {
                e.progress += seconds / 60.;
            }
        };
        let mut lines = race(2, 150., |t, v| if t > 80. { far(v, 3.) });
        lines.extend(race(4, 150., |_, v| {
            // Fourth after fifth, and the car ahead a second further on.
            v.entries.iter_mut().filter(|e| e.position < 4).for_each(|e| e.progress += 1. / 60.);
        }));
        lines.extend(race(5, 160., |_, v| v.track_laps = 2));
        lines.extend(race(5, 200., |_, v| {
            (v.teammate, v.teammate_number) = (Some(3), 1);
            for (k, e) in v.entries.iter_mut().enumerate() {
                e.last_lap = (e.laps > 0).then_some(if k == 3 && e.laps > 1 { 58. } else { 60. });
            }
        }));
        has(&lines, &["extraPos2ndGap5", "mathChanceTop3", "extraMateFastest"]);
        println!("== a derby: four cars stand together; the player is out");
        let played = race(3, 90., |t, v| {
            v.kind = Kind { derby: true, ..Default::default() };
            if t > 30. {
                for k in 1..5 {
                    v.entries[k].speed = 0.;
                    v.extra.as_mut().unwrap().places[k] = [k as f32, 0., 0.];
                }
            }
            v.entries[0].terminal = t > 60.;
            if once(t, 60.) {
                v.status_changes = vec![(0, 3)];
            }
        });
        has(&played, &["extraEliminated"]);
        assert!(played.iter().any(|(_, m)| m == "bigPileUp"), "{played:?}");
        println!("== Le Mans: 24 hours completed in eighth place");
        let played = race(8, 60., |t, v| {
            v.kind = Kind { le_mans: true, le_mans_24: true, ..Default::default() };
            v.entries[0].finished = t > 40.;
            v.entries[0].racing = t <= 40.;
        });
        has(&played, &["leMans24Hours"]);
        println!("== the career's first race: a crash");
        let played = race(5, 60., |t, v| {
            v.career = Some(CareerRace { intro_race: true, ..Default::default() });
            v.contacts = if once(t, 30.) { vec![Contact { car: 0, other: Some(1) }] } else { Vec::new() };
            v.car = super::super::Car { components: [if t > 30. { 0.5 } else { 0. }; 6], engine: 0.8, limit: 1., density: 1., ..Default::default() };
        });
        has(&played, &["introCrash"]);
    }

    /// The seven seconds of silence hold with the extra lines, and nobody talks more than the
    /// limits allow in a long quiet race.
    #[test]
    #[ignore = "requires the purchased GRID installation (GRID_GAME_ROOT)"]
    fn the_extra_lines_keep_the_pauses() {
        let played = race(7, 900., |_, _| {});
        let extra: Vec<_> = played.iter().filter(|(_, m)| m.starts_with("extra_")).collect();
        assert!((1..=8).contains(&extra.len()), "{played:?}");
        let courage: Vec<_> = extra.iter().filter(|(_, m)| m.contains("Encourage")).collect();
        assert!(courage.windows(2).all(|w| w[1].0 - w[0].0 > 30.), "{courage:?}");
        for pair in played.windows(2) {
            assert!(!pair[1].1.starts_with("extra_") || pair[1].0 - pair[0].0 > 5., "{pair:?}");
        }
    }
}
