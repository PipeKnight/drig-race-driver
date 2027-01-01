# Career ("GRID World") of the original

18 October 2026, Claude Code (F416). How Race Driver: GRID's career works: regions, ranks and
licences, seasons, events and unlocks, money and reputation, the own team (cars, sponsors,
teammates), driver offers, Le Mans and the save. Static research only; the original was not run.
Port: `grid_tools::career` (§10).

Labels:
- **[V]** verified in a decompilation or disassembly of the hash-pinned analysis image
  (`local/compatibility/grid-unpacked.exe`, as in docs/RACE_RULES_RESEARCH.md), with addresses;
- **[D]** read from shipped data;
- **[I]** interpretation;
- **AUTHORED** a choice of this port, not the original's.

## Sources and tools

- Shipped data, decoded privately with the existing independent decoders (docs/RACE_RULES_RESEARCH.md):
  - `database.bin` dumped to one TSV per table: `local/career/data/tables/` (78 tables), in the main
    checkout's `local/`;
  - event inventory per tier: `local/career/data/inventory.txt` (script `local/career/scripts/inventory.py`);
  - `gameconfig/rewards.xml`, `season_leaderboards_setup.xml`, `ebay.xml`;
  - English text (`language_eng.lng`) and the front-end flow graph (`system/flow.bin`, decoded in
    `local/pause-menu/flow.xml`).
- grid.exe: Ghidra 12.1.4 headless, `-readOnly -noanalysis`, on private copies of the disciplines project
  (`local/career/ghidra-project`, `local/career/agent-{a,b,c,d}/`); Capstone 5.0.6. No tool was installed.
- Four parallel read-only research passes wrote detailed notes with every address:
  `local/career/notes/{REWARDS,PROGRESSION,TEAM,SAVE}.md`. This document is their summary; the notes
  hold the pseudocode references.
- Save evidence: the private backup of a freshly created profile from docs/AUTOSAVE_INPUT.md, copied to
  `local/career/agent-d/save-copy/` and only read.

Database fields are fetched by name at run time (0x832900 table, 0x81AAD0/0x8329C0 field getters), so
a field-name string's references find every use of a field [V]. `event.percentage_towards_completion`
and the `team_mate` table have no name string in the exe: they are **not read** [V by absence].

## 1. Structure

### 1.1 Regions [D]

`career_region`: 1 europe, 2 united_states, 3 japan, 4 international, 5 le_mans. Each region has
its own reputation (§3). International and Le Mans have no licences of their own; their reputation
only counts towards the total.

### 1.2 Ranks and licences [D, V]

`career_rank` (reputation_to_unlock): rookie 0, pro 80,000, expert 250,000, international 1,000,000.

| Rank | Europe | United States | Japan |
|---|---|---|---|
| rookie | Rookie (Euro R) | Rookie | Rookie |
| pro | Euro B Licence | ARL Pro Badge | J-Speed Super Two |
| expert | Euro A Licence | ARL National | J-Speed Super One |
| international | Global Race Permit (all regions) | | |

- Region rank (0x639150) [V]: the highest of rookie/pro/expert whose threshold the **region's**
  reputation reaches. Le Mans is always rookie. If the **sum of all five regions** reaches 1,000,000
  the rank is international in every region.
- Overall rank (0x6391B0) [V]: international by the total, else the best region rank.
- "[AMOUNT] required" (0x6392A0) [V]: threshold − region reputation for pro and expert; 1,000,000 −
  total for international.
- Licence countdown (profile +0x1694, 0x66B1D0) [V]: starts at 7. Each new regional pro or expert
  licence takes 1 off, and the Global Race Permit sets it to 0.
  - Garages: 1 at first, 2 after the first licence, 3 after the fourth (0x4DA640).
  - The International tier is first shown after the fourth licence (`itl_presented_check`) and opens at
    overall rank 3 (`itl_unlocked_check`).
  - [V] The Last Licence fact (`0x4E63E3–0x4E6468`) displays 10 − countdown out of 10,
    counting the three rookie licences too. The career overview uses the same display count;
    garage and tier progression still use the seven-promotion countdown.
- Rookie licences in all three regions come with founding the team (0x66F640) [V].

### 1.3 Tiers [D]

`tier` of the main career (`career_id` 1):
- own-team tiers 1–9: europe/us/japan × rookie/pro/expert;
- 14 international;
- Le Mans 10–13: gt2 (rookie), gt1 (pro), lmp2 (expert), lmp1 (international);
- driver-offer tiers (`is_driver_offer_tier`):
  - per rank one per region, with `order_index` 0 US, 1 Europe, 2 Japan; the international offer
    tiers have region 4;
  - twelve Le Mans offer tiers 30–41 (three per rank).

The other `career` rows (garage, network, skipfe, testdrive, freerace, firstrace) are the front end's
other modes; each has one technical tier and event.

### 1.4 Events [D]

71 events (`local/career/data/inventory.txt`). Per own-team tier there are 3–7 events, one of them a
head-to-head:
- rookie events: 1–2 races, prize for first 15,000–35,000, reputation pot 40,000;
- pro events: 3 races, 85,000–200,000, pot 80,000;
- expert events: 1–4 races, 1–2 million, pot 200,000;
- international: five 5-race events, 3 million, pot 1,000,000, and the 10-million final head-to-head.

Event fields:
- `num_competitions` races are drawn from the event's `event_track_pool`, which is usually larger
  (bmw_si_tour: 2 races from 4 layouts) [D]. How the original draws them was not traced.
- `event_vehicle` lists the cars allowed.
- `event_sponsor_offer` has three offers per event (§5.1).
- `points_id` is 6 for every event: 20, 18, 16, 14, 12, 10, 8, 6, 5, 4, 3, 2. (Extra content uses the
  other tables: [CUT_CONTENT.md](CUT_CONTENT.md) section 4.2.)
- `money_string_id` chooses the prize split (§3.1).
- `reputation_pot` and `reputation_pot_min` (§3.2).
- `head_to_head`; `use_lemans_selection` (Le Mans Series events).

All disciplines appear: circuit series, Stock Car demolition, Drift Battle, Drift GP, Freestyle, Pro and
Midnight Touge, Downhill Drift.

## 2. Progress through the career

### 2.1 Arc 1: driving for other teams [V]

A new career has no team and no money. The player drives **driver offers** (§6). Their money builds up
until AddMoney (0x674610) sees the bank reach `career_global_settings.start_race_team` (40,000). Then:
- 40,000 is spent and the team is activated (0x66F640);
- rookie licences are granted in all three regions;
- the free `initial_vehicle_id` 43 (`bos`, a US muscle car listed at 55,000) is given (0x656100).

The flow then asks for a team name (`unlocked_second_arc`, while `Player_TeamName` is empty) and
offers the livery designer.

### 2.2 Arc 2: the own team

- Own-team events are entered with an owned car from the event's `event_vehicle` list.
- Offer races driven while the team exists count for the season; the offer that founds it does not (§16).
- [I] A regional tier opens when the region's rank reaches the tier's rank, the International tier at
  overall rank 3 (the port's rule). §14.1 traces the original: tiers open by granted per-region
  licences, not the live rank; 0x6766B0 and 0x675F40 are not availability code.
- [I] Every event of an open tier is offered and can be repeated: the per-event records only
  accumulate, and no lockout was found. Repeats pay less reputation (§3.2).
- **Head-to-head** (0x656D40, after every event) [V]: a tier's head-to-head becomes available when
  every other event of the tier has its event-record field +0x64 set. [I] That field means "won"; its
  writer was not found.
- **Game completion** [V]: winning the head-to-head of an international-rank tier (`i_h2h`, event 78,
  10,000,000) sets profile +0x89 ("won_final_h2h"), which plays the completion video
  (`game_completed_check`).

### 2.3 Seasons [V]

A season is not a calendar.
- The season object (profile +0x1620) holds up to five (kind, id) entries. An entry is added when an own
  event or a driver offer starts its first race **while the team is active** (0x6427A0, 0x67BF2D).
- Season state (0x62C140):

  | Counted entries | Le Mans refused | State |
  |---|---|---|
  | fewer than 4 | – | running |
  | 4 | no | Le Mans pending: the Le Mans 24 Hours is offered |
  | 4 | yes | ended |
  | 5 | no | ended |

- End of season (0x4DBB20, 0x656760):
  - the leaderboard's season fields are cleared;
  - each of the three driver-offer slots moves on by one (0x651920) [V, §16];
  - the season is copied to "previous" (+0x1650);
  - the season number (+0x1680, starts at 1) is incremented.
- No reset of money, reputation or event availability was found.
- While Le Mans is pending or the season has ended, finishing a regular driver offer does not refresh
  its slot (0x676DA4).
- The flow shows `season_end_info`, then `end_season`, then `season_start_info`.
- Both info pages are one screen class, ScreenSeasonInfo [I]: loader 0x508EB0, vtable 0xCCFAC8, factory 0xC72470;
  the byte +0x200 selects the end-of-season variant. Between `season_end_info` and `end_season` the original shows the
  end-of-season leaderboards `eos_driver_leaderboard` and `eos_team_leaderboard` (ScreenTeamLeaderboard loader 0x509BA0,
  ScreenDriverLeaderboard loader 0x50FB40 [V]); the port shows them too (§7).
- Port (docs/CAREER_SCREEN.md, season end): `Career::season_totals` (event wins, money won, reputation earned this season,
  AUTHORED counters: the original's own counters were not traced) and `Career::end_season`, which also keeps the
  ended season's totals for the Start Of Season page.

### 2.4 Le Mans 24 Hours [V, D]

- It is offered once per season, when the state is "Le Mans pending" (`le_mans_entry_decision`, 0x58A200).
- The player can:
  - take a Le Mans driver offer (three extra slots from tiers 30–41, 0x651A10);
  - enter the own team with an owned car that has `vehicle.can_enter_le_mans`, in the class tier
    10–13;
  - refuse (0x4DBAD0), which ends the season.
- The Le Mans events 13–16 are single 8-lap races with `time_limit_seconds` 720 on Circuit de la Sarthe
  (docs/DISCIPLINES.md) and `reputation_pot_min` 5000 (100 elsewhere).
- Their reputation goes to the le_mans region, so it only counts towards the international total.
- `lemans_restrictions` builds the multi-class field (docs/SERIES.md); its career consumer was not
  traced.
- `lemans_select` offers Driver Offers, Team Entry and Skip; Skip opens `confirm_reject_lemans`, whose Yes runs 0x4DBAD0
  [D flow, I]. The port shows this page while Le Mans is pending (docs/CAREER_SCREEN.md).

## 3. Money and reputation of an event

The end-of-event dispatcher 0x67B910 runs only in career mode [V]. It calls:
- the head-to-head routine 0x6788D0;
- routine B 0x6781F0 when the game-mode virtual +0x98 (0x69B290) returns true: the current tier's
  region index (+0x48) is 4, `le_mans` [V]. Only tiers 10–13 are in that region, so B pays only the
  Le Mans 24 Hours events 13–16; the Le Mans Series events (31, 35, 50, 51) use A with class position;
- otherwise routine A 0x6779C0;
- driver-offer routines 0x678BD0 and 0x678EE0 for event kinds 1 and 2.

Routines A and B share the arithmetic below; B reads the pot directly, without the depletion of §3.2.
The differences are listed in §3.4.

### 3.1 Position and prize [V]

- **Reward position** (0-based): the player's **championship rank** over the event's races, not the
  last race.
  - Standings (0x66FF70): per race, points from table 6 (13th and lower score 0), plus races and wins.
  - Order (0x4FDB10, 0x4F9CE0) [D]: more points first; at equal points the player first, the others as they
    came in the event's first race.
  - Rank (0x6478E0): dense, so equal points share a rank.
  - In a multi-class event (routine B, or routine A with the flag at run +0x48) the position within
    the player's vehicle class is used instead (0x66BBA0).
- **Prize** (0x6395E0): `trunc(prize_money_for_first × money[pos])`, computed in f64. Places past the list
  pay 0 (0x826700).
  - `money` is `event_money_reward.money_string` of the event's `money_string_id`. It is chosen per
    event, not by the actual grid size: 4 "12_Car_grid", 5 "20_Car_grid", 6 "8_Car_grid",
    7 "6_Car_grid", 8 "h2h" [D].
  - The list for 6-car grids is `1.0,0.8, 0.6,0.4,0.2,0.1`, with a space [D].
- **Teammate's prize** (0x677D87): the team gets `trunc(prize(teammate pos) × (1 − winnings_percentage
  × 0.01))`. The teammate keeps their percentage of their own prize.
- **Team Win Bonus** (0x639760): `team_win_rewards` by the tier's rank (20,000 / 150,000 / 1,000,000 /
  3,000,000), paid when 0x660E90 returns 0.
  - 0x660E90 sums a per-car value per team within the player's class (player and teammate are one
    team) and ranks the teams.
  - [I] The value is the event points, and the bonus is paid when the player's team leads.
  - [V] A tie goes to the player's team (§14.2).
- **Money credited** (0x674610) = prize + teammate share + Team Win Bonus + sponsor money (§5.1) +
  the Flashback Bonus (career +0x68, the sum 0x652200 of the per-race records' +0x5C).
- **Flashback Bonus** [V, 20 October 2026; corrects the earlier "not paid"]:
  - The per-race recorder 0x66DB80 stores the award 0x6A22A0 of the race's flashback manager in the
    race record (+0x5C) when the player's result is final (result +0x11; [I] finished). There is no
    position or win condition.
  - 0x6A22A0: `maximum > 0 ? (maximum − used) × max_award / maximum : max_award` (i32 `imul`, `idiv`,
    truncated). With no flashbacks at all (Ninja, Pro Mode) the whole award is paid.
  - `max_award` is the `difficulty` row's `flashback_bonus` (3,000 / 12,000 / 30,000 / 60,000 by the
    tier's rank), `maximum` its `available_flashbacks` (0x6AF7C0). Example: rank 1, 4 flashbacks,
    1 used: 3 × 3,000 / 4 = 2,250.
  - All five reward routines sum it: A 0x677F98, B 0x6786E0, head-to-head 0x6788DD, driver offers
    0x678CEE and 0x678FFE (calls of 0x652200).
  - Not traced: where the per-race records (career +0x90, saved) are cleared between events, and a
    proof that career +0x30 is the manager 0x6AF7C0 sets up.
- **Bank screen** `ScreenRewardsBankAccount` (factory near 0x571400, constructor 0x5554F0, vtable
  0xCD4AE8, filler 0x555620) [V]: rows prize (+0x5C), sponsorship (0x652010), Team Win Bonus (+0x64),
  Flashback Bonus (+0x68), then the teammate's share (+0x60) only with a team mate. A driver offer
  shows wages (0x4E1B50) and objectives (0x652270) in the first two rows. Total is the rows' sum;
  balance and Season's Earnings count up from value − total.
- **Season's Earnings** [V]: the player's entry (id −2, field +4) of the money leaderboard at career
  +0xB0 (0x4CB040). Routine A (0x665560) and B (0x665890) add the event's credited money after each
  event; the season end (0x4DBB20 → 0x66E2E0 → 0x665BA0) zeroes every entry. The row shows only while
  0x4DA430 is true; otherwise the balance shown adds `start_race_team` (40,000) [I: the flag is "own
  team founded"].

### 3.2 Reputation [V]

```
pot   = routine A: the event's remaining pot (record 0x65F130, created at reputation_pot)
base  = trunc(pot × rep[pos])        rep = 0.5,0.4,0.3,0.2,0.17,0.14,0.12,0.1,0.08,0.06,0.05,0.04,0.03,0.02,0.01
bonus = floor(base × F + 0.5)        f32
gain  = base + bonus                 to the reputation of the event's tier region (0x66E1C0 -> 0x642850)
pot   = max(pot − base, reputation_pot_min)
```

Notes on the formula:
- **Repeats pay less.** bmw_si_tour pays 20,000 for the first win, then 10,000, then 5,000, and so on,
  never below 50 (half of the minimum pot of 100).
- Places 16 and lower get no reputation.
- Head-to-heads give no reputation.
- Negative amounts are ignored and there is no cap.

Bonus factor F (0x64A3F0, from the race settings) [V]:

```
F = 0.01 × ( 10 if locked to the head camera   (fixHeadCamera)
           + 20 if pro mode                    (proMode)
           +  5 each if traction control, steering assist or braking assist is off
           +  5 if manual gears                [I: the parser's `transmission` flag]
           + floor(difficulty.rep_bonus_factor × 100 + 0.5) )
```

- `difficulty` is the row for the tier's rank and the star level (Basic … Ninja = 0 … 5).
- **Ninja unlock** (`unlockedDifficulty`; 0x52EAE0 shows Ninja when 0x657280 returns more than 5)
  [V] (F1134): 6 levels once the head-to-head under key (3, 3) of the career's head-to-head map
  (+0x74) was won (record +0x64), else 5. The key is (rank index, region index): the top rank's
  International tier (0x4DD090 fills ranks 0..2 for the three regions). Every ScreenPreEventOptions
  reads it, career and Race Day alike.
  `rep_bonus_factor` is −0.2, −0.1, 0, 0.1, 0.2, 0.3 by star level for every rank [D].
- The point values come from `rewards.xml` [D], with the same defaults in the constructor (0x677718).
- `realisticDamage` and `surfaceAssist` are loaded but **never read**. The menu says realistic damage
  "will add an additional reputation reward", but the code does not pay one. (Extra content does:
  [CUT_CONTENT.md](CUT_CONTENT.md) section 6.6.)
- F is 0 in the non-career game modes 1, 3, 4, 5 and 6.

The total reputation shown ("Reputation: [REP] pts") is the sum of the five regions (0x62C4A0). The
teammate's reputation goes only to the leaderboards (0x665890).

Worked examples (first play):

| Event | Place | Money | Base reputation |
|---|---|---|---|
| bmw_si_tour (7) | 1st | 30,000 | 20,000 |
| | 2nd | 25,500 | 16,000 |
| | 5th | 18,000 | 6,800 |
| | 16th | 1,500 | 0 |
| lms_gt2 (31) | 1st | 150,000 | 40,000 |
| | 3rd | 112,500 | 24,000 |
| | 10th | 45,000 | 4,800 |

- A bmw_si_tour win at star 2 with all aids off and manual gears gives F = 0.2, so 24,000 reputation.
- With a teammate finishing 2nd at 20 %, the team also gets 20,400.

### 3.3 Head-to-head [V]

A win pays `prize_money_for_first` (500,000 to 10,000,000) and no reputation (0x6788D0), on every win
(no first-win gate), plus the races' Flashback Bonus (§3.1). A lost one pays nothing, the Flashback Bonus
included, and no sponsor pays for a head-to-head, whatever his goal [V 0x6788D0 and recorded, §16].

The win and the unlock [V, 20 October 2026; research notes `H2H_REWARD.md`]:
- 0x6788D0 calls 0x674810(event), which credits the prize. When the event's region is International
  (index 3), it first calls 0x65AD90.
- 0x65AD90 runs the bonus unlocks 0x65ABE0, whose `bonus_vehicle_unlock` ids are filled at run time.
- It then puts every `purchasable` vehicle the team does not own into the garage, at no cost and with
  a fresh record. No livery is set.
- So winning the International head-to-head (event 78) unlocks every car.
- `head_to_head_rewards` (a car and `alt_reward_amount` per head-to-head) is **never read**: neither
  the table name nor the field names appear in the executable (ASCII or UTF-16), and the database API
  looks tables up by name [V by absence]. Ten other shipped tables, among them `vehicle_unlock`, are
  absent too [I: leftover data].
- Winning the final also plays the speech `Reward_Head_To_Head_Won_Final` once
  (`played_game_complete_speech`). No car-reward popup exists.

### 3.4 Routine B and class position [V, 20 October 2026]

- **Selection.** The game virtual +0x98 is 0x69B290: the current tier's region index (tier +0x48, from
  table 0xDB4C4C: europe 0, united_states 1, japan 2, international 3, le_mans 4) equals 4. Only tiers
  10–13 are in `le_mans`, and their only events are 13–16, the four Le Mans 24 Hours (one race each).
  The Le Mans Series events 31, 35, 50 and 51 are in Europe tiers and use routine A.
- **A against B** (Capstone of 0x6779C0 and 0x6781F0):

  | | A | B |
  |---|---|---|
  | player position | class position if `use_lemans_selection`, else the dense rank | always class position |
  | team win | 0x660E90 in the class if `use_lemans_selection`, else the dispatcher's flag | always 0x660E90 in the class |
  | reputation pot | the event's remaining pot (§3.2) | the event's whole `reputation_pot` |
  | pot depletion | yes | none |
  | teammate position | as the player's | class position |
  | 0x65D440, head-to-head unlock 0x656D40 | called | not called |
  | leaderboard update | 0x665560 | 0x665890 |

  Prize, team-win amount, Flashback Bonus, sponsors, bonus factor and the money credit are shared.
- **Class position** (0x66BBA0):
  1. A driver's class is the `vehicle_class_id` of the vehicle of their `vehicle_livery` row (driver
     +0x20).
  2. Standings entries of another class are removed; the driver being placed always stays.
  3. The rest are sorted by points, descending; on equal points the player (driver type 2 [I]) goes
     first. Other ties are left to an unstable sort.
  4. The position is the driver's 0-based index, so the player's class position is the number of
     same-class drivers with more points.
- 0x660E90 applies the same class filter before summing points per team.

## 4. Cars [V, D]

- **Buying** (0x6569C0): `vehicle.purchase_price` from the bank, only if it is affordable.
- **Selling** (0x656B20): the fixed `sale_price`, with no wear factor.
- The cars allowed in an event are listed in `event_vehicle` [D].
- Not traced:
  - region garage restrictions on buying;
  - eBay (`ebay.xml`: auctions, mileage, crash chances, performance changes; event 22 is unlocked by
    eBay, `event_unlock`).

## 5. The team

### 5.1 Sponsors [V]

- **Slots:** one major slot (sponsor manager +0x44) and seven minor slots (+0x48).
- **Offers:** each event has three offers with `position_to_unlock` 1, 2 and 3 [D].
  - After an event, 0x673B20 → 0x699A20 → 0x67F000 unlocks every pool offer of that event with
    `pos < position_to_unlock`. A win brings all three, 2nd place two, 3rd place one; "Finish in the
    top three and sponsorship offers will start rolling in".
  - Each offer unlocks once. No limit on received offers was found.
- **Objectives** (0x639820 / 0x66E3A0, evaluators 0x655960, 0x655A10, 0x655AC0, 0x655B60):
  - finishing place: finished and `pos ≤ objective_details − 1`;
  - finish: finished;
  - the "no damage" variants also need the result's damage flag (+0x10) clear. It is set when any damage icon of the HUD's
    dial is lit as the results open: 0x583B00 → 0x670D00 → 0x650A30 → 0x640FD0 → 0x8EEF60, for the
    player and the hired team mate only [D].
- **Pay** (0x66DB80, 0x652010, 0x642570): per race and per slot, `money_reward × (2 in the major slot)
  × (player met + teammate met)`.
  - The teammate's car carries the same sponsors and earns for them too ("pays double" is the major
    slot).
  - Multi-race events pay per race.
- `event.sponsor_id` and `minor_sponsor_id` are the event's trackside branding
  (`track_sponsors/%s/*.pssg`), not money.

### 5.2 Teammates [V]

- **Pool:** the `driver` rows with `can_be_hired` (345 rows, 0x662850), opened by the licences; the
  `team_mate` table is unused. A licence adds its rank and region in table order (0x662AB0): 131 rookies
  when the team is founded, 175 with Europe Pro, all with the first International licence. Hiring takes a
  driver out, a replaced team mate goes to the end [V recorded, §16].
  - Each candidate has `signing_fee`, `winnings_percentage`, rank, region and the linked
    `ai_driver.Virtual_Performance` (0x649320).
  - Search (0x638A60) filters by fee range (`team_mate_fee_range`), percentage range and region
    (or Any), shows the pool's first three in its order (0x6630D0) and widens the ranges while nobody
    fits (0x67F140); [CAREER_SCREEN.md](CAREER_SCREEN.md) "Team mate and sponsors".
- **Hiring** (0x6994E0): the signing fee is paid once and added to a spend total. Firing and replacing
  give no refund.
- [I] The teammate screen is forced right after the first licence and the second-garage presentation.
  The "not ready to hire" predicate was not found.

### 5.3 Liveries [D]

The livery designer is shown after the team is named:
- patterns, three colours and a number (`livery_pattern`, `livery_colour`, `livery_number`);
- per-car `vehicle_livery` rows have a `livery_price`.

No livery rule was traced. The port (docs/CAREER_SCREEN.md) cycles each part through its table and keeps the
choice in the save (`team_livery`, AUTHORED); it does not charge `livery_price`.

## 6. Driver offers [V]

- **Slots:** three, one per region by `tier.order_index` (US, Europe, Japan); a second set of three holds
  the Le Mans offers. The career unit saves each slot's rank and `driver_offer.order_index` (§9.3).
  - A slot shows its tier's offer with its `order_index` (0x651480, 0x650FA0). The loader 0x66BF60 puts time
    trials and speed tests into the same list as the races, so they take their turn [V static, not seen
    in a run].
  - After an offer race the slot goes to the next one, after the last back to 0, whether the goal was met
    or missed or the race retired from (0x676C70, 0x651920) [V recorded]. It stays while the season waits
    for Le Mans or is over (0x4F10B0 is the season state, not a test-offer flag); the season end moves all three.
  - A new licence sets its region's slot back to 0, the International one all three; a higher overall rank
    also resets the Le Mans slots (0x66B1D0, 0x6516A0).
- **Pay** (0x678BD0 for races, 0x678EE0 for tests, the same arithmetic; 0x652270):
  - Wages: `per_race_wage` for every race the player finished (record +0x58, 0x66DB80), tests included. A
    race that was retired from pays nothing.
  - Objective met: `objective_money_bonus`, and `objective_reputation_bonus` with the bonus factor of §3.2 on
    top (`base + floor(base × F + 0.5)`: 225 pays 203 at Normal with every aid on).
  - The reputation goes to the offer tier's region. No event prize or reputation pot.
- **Objectives:**
  - finishing place (Le Mans: class position): `pos ≤ place − 1`;
  - no damage;
  - beat rival (0x6556B0): finish ahead of every car of `objective_team_id`;
  - time trial (0x655D20): lap faster than `target_time_secs[star level]`;
  - speed test (0x655C80): top speed ≥ `target_speed_mph[star level]`.
  - The targets are six comma-separated values, one per difficulty star level [D].

## 7. Leaderboards [V, I where marked] (10 November 2026)

The SeasonLeaderboards object at career +0xB0 (constructor 0x674EE0) holds two lists of 16-byte
entries {id, value u32, rank, change i16}; the player's id is −2 in both.

| List | Value | Data, count | Capacity |
|---|---|---|---|
| teams | season earnings | +0x20, +0x28 | 350 |
| drivers | reputation | +0x1620, +0x1628 | 600 |
| Le Mans teams | team ids | +0x3C04, +0x3D84 | 32 |

The Le Mans driver list holds up to 64. A counter at +0x3D98 seeds the global Mersenne Twister
(`Mt::new(counter)`) at every update and is then incremented; the save holds the lists and the counter
(0x64A660 writes, 0x64A6B0 appends the player's team).

**Init** (0x66E990):
- drivers: the player (−2, 0), then every `driver` row with `leaderboard_rank` ≠ 0 (value = that rank),
  pushed by 0x685030;
- teams: every `team` row whose type is not `various_team` (value 0), pushed by 0x684EF0;
- the Le Mans team list: the teams of the Le Mans tiers' events that are not driver-offer tiers, in table
  order, without `various_team`; the shipped data gives teams 62, 64, 54 and 68;
- the team list is sorted and ranked (0x67D540);
- 0x665C50 follows when +0x3D94 is set.
- The player's team (−2, 0) is appended by 0x64A6B0, called only from the found-team step of 0x674610
  (at 0x674744, after 0x66F640), when the bank reaches `start_race_team`.

**Targets** (0x665C50), single precision, from `SeasonLeaderboardsSetup` in
`gameconfig/season_leaderboards_setup.xml` [D]:

```
N = the team table's row count
t = (N − leaderboard_rank) / N
s = t^bias
E = t^(bot + (top − bot)·s) · (0.25·max − 0.25·min) + 0.25·min
E = E · 0.8 for a Le Mans team (0x62CEB0 scans the Le Mans list)
R = trunc((botRand + (topRand − botRand)·s) · E); E is stored truncated;
    R on the x87 (double) without rounding its factor to single [V recorded, §16]
```

Shipped values: teamMaxSeasonEarnings 40,000,000, teamMinSeasonEarnings 120,000, topCurveFactor 12,
botCurveFactor 1, topRand 0.05, botRand 0.2, driverLowerFactor 1.0, driverUpperFactor 1.3, bias 0.5.
Team 1 (rank 1) gets E, R = 9,532,667, 479,496; team 377 gets 30,505, 5,522.

**Update A** (0x665560), arguments (reputation, money, teammate reputation, teammate, flag):
1. The player's driver entry gains the reputation; the teammate's entry gains the teammate reputation.
2. Every other driver draws v = `int(trunc(rank · lower), trunc(rank · upper))` (0xA68410). The entry
   takes v only if v ≤ the player's new value or the player's old value < the entry's value: a rival
   never jumps past a player who was ahead.
3. Without the flag, the player's team gains the money and every AI team gains `int(E − R, E + R)`
   (0x652400).
4. Both lists are sorted descending and ranked (0-based rank; change = new rank − old rank).

The flag is set by a driver offer before the team exists and by the one whose pay founds it (0x678BD0).

In `apply_event` the teammate reputation is career +0x70, the pot's reputation share for the
teammate's place, read before the pot is reduced (the pushes at 0x6780A1–0x6780E4: +0x6C, the money,
+0x70, the teammate, 0). **Routine B** (0x665890, Le Mans) is the same, but pays only the Le Mans teams, in the
Le Mans list's order.

**Season end** (0x665BA0, from 0x4DBB20 → 0x66E2E0): every team's value, rank and change return to 0
and the list is resorted; the drivers keep their values.

Interpretations and open points [I]:
- Answered by the recordings (§16): both lists stand from the first day of a career, and both are sorted at
  init. Equal values take the order of the compiler's introsort (0x693BF0), which the port reproduces.
- The FUN_007f7d80 filter in the init loop was not resolved.
- `teamMaxSeasonEarnings` reads as a per-season figure, but E is added at every update; the 0.25
  factor may spread it over the four events of a season.
- The player's team joins the end of the list with place 0 until the next update.

- **Hire driver** (`driver_leaderboard_purchase_driver`, the in-season Driver Rankings' button4,
  0x546ED0) [V] (F1134): greyed for the player, the current team mate (0x4D6300) and before the
  team takes a team mate (0x4DBE90). Otherwise `driver_cannot_be_hired` unless the driver's
  `can_be_hired` is set, his rank and region rows exist and the player's rank in his region is at
  least his (0x4E1BC0); the popup line `leaderboards_driver_not_hireable_subtitle%d` is 1 once every
  licence is held (0x4DA670), else `range(1, 4)` on the career generator (0x547050). Then
  Insufficient Funds below the `signing_fee` (0x4DA830), else the team mate screen with him chosen.
- **Leaderboard speech** (`StateDriverLeaderboardSpeech`, 0x59B3B0) [V; data D]: on entering the
  in-season Driver Rankings, with no best place yet only the current place is kept
  (`best_driver_leaderboard_pos`, 99999 = none). After a climb: the first `Milestones` entry
  (1, 10, 20, 50; stored 0-based by 0x5A1970) at or below the current place when the best place was
  below it, else the climbing line for a gain of at least `minimumGainForSpeech`; the best place then
  becomes the current one. [I] Where the original stores the best place was not traced; the port
  keeps it in the save (`lb_best_driver`).

Port: `grid_tools::career::leaderboard` (docs/CAREER_SCREEN.md, "Rankings"). With the shipped data,
founding and one update of 2,000 reputation and $30,000 put the player 459th of 500 drivers and the
team 221st.

## 8. Career-only race rules

What a career race adds to the race rules of docs/RACE_RULES_RESEARCH.md:
- the event's races are a championship with points table 6, and rewards follow the championship rank
  (§3.1);
- race settings change reputation (§3.2);
- pro mode forbids restarting from the pause menu (`help_info_event_options_pro_mode_toggle`) [D];
- flashbacks are limited by `difficulty.available_flashbacks` (5 … 0 by star level) [D,
  docs/FLASHBACK.md];
- a teammate races in the field;
- sponsor objectives (with no-damage variants) are checked per race;
- the pause menu shows sponsor objectives (`ScreenPauseSponsorObjectives`);
- "Retire" can retire from the race or the whole event;
- [D] the player's grid slot comes from `event_track_pool.player_grid_position_base/range`
  (docs/RACE_RULES_RESEARCH.md §5);
- named drivers have their own slots (`event_driver_grid_position`), and the career grid is filled by
  0x5C7D40 (docs/SERIES.md).

## 9. Save format

### 9.1 Container [V, D]

Every save unit is one file in `Documents\Codemasters\GRID\savegame\Autosave0\`:

```
u32 checksum   wrapping sum of the u32 words from 0x10 over the unit's capacity (0x7F07D0)
u32 version    0x1FD
u64 profile id the PROFILE unit's profile_id
N × { u32 length (0x400, or 0 if never written), 1024 bytes }   N = capacity / 1024, rounded up
```

- The 1024-byte chunks are encrypted with **AES-256-ECB** under one static key for every unit and every
  installation.
  - The key is an ASCII hex string in the exe at 0xD04C00. It is not reproduced here; the private
    tools in `local/career/agent-d/` use it.
  - Encrypting zeros gives the repeated block seen in the files [D].
- There is no MAC.
- Unit sizes are fixed capacities, so files do not grow.
- The tail of the last chunk is stale memory.
- The private tools decrypt all 15 units of the new-profile backup, and re-encrypt them byte for byte
  identically [D].

### 9.2 File names and units [V, D]

- A file's name is its unit name upper-cased and shifted letter by letter with the key "YGPNELSQZIK"
  (0x7F0D00).
- `CAREER MANAGER SDU NAME` holds the career: `main_career` (0x6501B0) and `garage_career`.
- The other units:
  - `RACEHISTORY` (statistics, the `fact_*` screens);
  - `EBAY_MANAGER_SAVE` (eBay sale listings, 0x60 bytes each, and the bought cars' records; §13);
  - `REWARDS_SAVE` (season leaderboards);
  - `UNLOCKS` (52 vehicle and 15 bonus records);
  - `PROFILE` (a `<PlayerProfile>` XML of typed items: settings, livery, names, once-only presentation
    flags such as `done_first_career_race`, `presented_first_sponsor`, `unlocked_international`, and
    `PercentageComplete`, `RacesWon`, `RacesLost`);
  - `SYSTEMFILE` (slot title "Reputation: 0 pts, Season: 1");
  - `INPUTDATA` (controls);
  - seven small counter units.

### 9.3 Career unit, new profile (0x111 bytes) [V, D]

| Offset | Field |
|---|---|
| 0x000 | teammates: withdrawn-driver list, hired-teammate list, a map of int pairs, total signing fees |
| 0x010 | sponsors: received offers {id, new flag}, major {id, value}, 7 minor {id, value}, a progress map |
| 0x058 | per-region driver-offer board: 3 ints + 2 × 3 `order_index` references |
| 0x07C | 4 × 2 per-region flag bytes |
| 0x084 | **money** (i32) |
| 0x088 | **reputation** i32[5] (europe, united_states, japan, international, le_mans) |
| 0x09C | current and previous season (48 bytes each: 5 (kind, id) pairs, count, Le Mans refused) [I layout from §2.3] |
| 0x0FC | **season number** |
| 0x100 | pending rank promotion (rank, region, licence countdown 7) |
| 0x10C | event-in-progress flag and optional event snapshot |
| 0x10D | garage_career field |

The fields were checked against saves of a running career on 27 December 2026 (§16). The board at 0x058 is
three ranks, three offer slots and three Le Mans slots. A season entry's kind is 0 for an event and 1 for a
driver offer. The reputation pots and both rankings are in `REWARDS_SAVE` (§16).

### 9.4 The port's save [AUTHORED]

The port does not reuse the container (`grid_tools::career::save`). It writes:
- a versioned UTF-8 document (`grid-career 1`);
- one `key value…` line per field, referring to database ids;
- an FNV-1a 64 checksum line at the end;
- atomically (a temporary file, then rename).

It holds every field the rules use:
- money, the five reputations, the season number;
- the team (founded, name), cars, teammate and signing fees;
- received and placed sponsors, the reputation pots;
- completed offers and best event results;
- the current and previous seasons, the Le Mans refusal;
- open head-to-heads, game completion, races won and lost.

## 10. Port (F416)

`grid_tools::career`:
- **`data::Catalogue`** reads the career tables of `database.bin` and `rewards.xml` (ranks, tiers,
  events with their track pools, cars and sponsor offers, vehicles, sponsors, driver offers with races,
  teammates, difficulty, points, team-win and head-to-head rewards, global settings).
- **`rules`** has the traced formulas: `prize`, `reputation_base`, `bonus_factor`, `reputation_bonus`,
  `standings` (dense ranks), the sponsor objectives, unlocks and per-race pay, `teammate_share`,
  `player_team_first` [I], the driver-offer objectives and `appearance_fee`.
- **`state::Career`** holds money, regional reputation, ranks, licences and garages, seasons, the team,
  cars (buy and sell), the teammate and sponsors. Results are applied with:
  - `apply_event`: routine A, including pot depletion, sponsor unlocks, head-to-head availability and
    game completion;
  - `apply_driver_offer`: the fee and bonus. Money from offers founds the team at 40,000.
- **`save`**: §9.4.

Tests:
- worked examples on a small catalogue: prize and reputation, bonus factor, tied standings, pot
  depletion, sponsor and teammate money, founding, licences, seasons, head-to-head, cars, save round
  trip and tampering;
- two ignored tests on the purchased data: the catalogue, and a rookie career from driver offers to a
  won bmw_si_tour.

AUTHORED or [I] in the port:
- [I] tier availability and repeatable events;
- equal-points order in the standings;
- [I] the team-win test;
- the offer that founds the team does not count in the season (ordering not traced);
- [I] head-to-head "won";
- no routine B, Flashback Bonus or eBay;
- the race draw from the event pool and the AI field of a career event are left to the app.

## 11. Open questions

1. Routine A vs B (game-mode virtual +0x98) and the class-position flag at run +0x48.
2. Answered in §14.1: tier availability (granted licences). Still open: the initial licence value
   (-1 or 0) and the "Licences" fact formula.
3. The writer of event record +0x64 (head-to-head unlock). The `head_to_head_rewards` car branch is answered: nothing gives a car (GARAGE_WORLD.md "Presentations").
4. Answered in §5.1: the no-damage flag. Still open: 0x652200 (record +0x5C) in the event money.
5. Answered in §6 and §16: the offer slots move on after every offer; no event pot.
6. Answered in §7: N, 0x62CEB0 and the update. Still open: the meaning of the 0.25 factor, the init trigger and
   the FUN_007f7d80 filter.
7. Answered in §12: the race draw and the career field. Still open there: whether the drawn race
   list is saved; the Le Mans 24 Hours flag (+0x98); the tie order of the grid ranking 0x5B6340; the
   player's car and livery in an own-team field.
8. Answered in §16: `REWARDS_SAVE` with the rankings and the reputation pots. Still open: the car record in
   `EBAY_MANAGER_SAVE` and the `RACEHISTORY` statistics.
9. Answered in §16: four rookie events' figures against §3.

## 12. Race draw and career field (19 October 2026)

Static research (agent pass, `local/career/notes/DRAW_FIELD.md` with every address and worked examples).

### 12.1 Race draw [V 0x67BC80, 0x664E30, 0x66D800]

- `N` races: `event.num_competitions`; for a driver offer, its number of `driver_offer_track` rows
  (0x637980).
- The event's pool rows (table order) are sorted, stably (pools have at most 11 rows, so only the
  insertion sort of std::sort runs):
  - an event never completed (profile event record +0x60 == 0): by `order_index`;
  - an event completed before, and every driver offer: by the profile's race count on each
    `track_model` (incremented after every race, 0x61017D).
- Pick: first every entry whose venue (`track_id`) is not taken yet, then fill from the sorted list.
- No RNG. The list is built when the event is entered (0x67BE50).
- bmw_si_tour on a first entry: Nürburgring Sprint (3 laps), then Nürburgring GP reverse (2 laps).
  All four layouts share one venue.

### 12.2 Career field [V 0x676A80, 0x673F20, 0x663D40, 0x66D350]

- One AI car per `event_driver` row of the event, in table order (driver, `vehicle_livery_id`). The
  car count is the row count (mostly 12; 20 for events 7, 28, 29, 34).
- Each AI car's team is `driver.team_id` (0x62AC70). The beat-rival objective and the Team Win
  Bonus use it.
- **The player's team takes over a team's cars:**
  - The candidate teams are those with at least as many eligible cars as the group (player, plus the
    team mate if hired), in team id order, excluding `key` and `primary_key` team types.
  - One is drawn with the field generator: `cand[rng(0, k)]`, MT19937 seeded in milliseconds.
  - The player overwrites that team's lowest-index car, and the team mate the next one.
- **Legend substitution:** if an event driver is the player's hired team mate, a random `event_legend`
  driver of the event takes the seat and keeps the original driver's team.
- **Ravenwest guest cars** [V 0x638FA0, 0x649B70, 0x664310, 0x62BD60] (F1134):
  - Two flags per career rank in the profile (+0x10 and +0x14 plus the rank index 0x62C280: the
    rank's place among the `career_rank` rows): *due* and *raced*.
  - After each finished career event (0x676C70 → 0x649B70, not after driver offers): the first
    finished event of a rank sets *due*; a later one whose field had a car of a `primary_key` team
    (0x647370) sets *raced*.
  - An own-team event (no driver offer) of a rank that is *due* and not *raced* (0x638FA0) draws the
    guest group: the drivers of the first `team` row (the list head of 0x664310; Ravenwest,
    `primary_key`), in `driver` order. They take over a team's cars like the player's group (the
    same candidate rule and draw), each in the car's first livery whose file string contains `_hero`
    (0x62BD60).
  - [I] The port takes the first `primary_key` team, the same row in the shipped data.
- **The player's car and livery in an own-team field** [V 0x649C60]: the player entry (0x664030) sets
  neither vehicle nor livery. After the field of an own-team event is built, 0x676A80 calls 0x649C60,
  which writes the career's one livery id (field manager +0x18) into the entries of kind 2 (player) and
  kind 1 (hired team mate), +0x20, and paints the team livery on both when its file string ends in
  `_user`. So **the team mate drives the player's car model**, whatever model the seat had. The step is
  skipped for head-to-heads and driver offers. The port gives the player the car chosen on Select Car,
  in the team livery (F798), a driver offer's livery, or a mod livery chosen for the model
  (docs/MODS.md section 5); the race profile carries it as `livery = N`.
- **Race offers** (0x674020): the offer event's `event_driver` field. The player takes the offer's
  livery and overwrites the lowest-index car of `driver_offer.team_id` (key teams allowed). That
  team's other cars are the player's team mates, and the own hired team mate does not race.
- **Other formats:**
  - Test offers: the player alone.
  - Head-to-head: the rows plus the player.
  - `use_lemans_selection` events and offers: the Le Mans field below.
- **Le Mans field** [V 0x676A80 → 0x663860] (port: `career::field::lemans_field`):
  - The player, then one car per `lemans_restrictions` row with the player's `player_vehicle_id` and the
    race's `lemans_24`, in table order: `driver_id` in `entrant_vehicle_livery_id`. No draw, no car
    limit, no legend substitution and no guest cars.
  - Own-team event: with a hired team mate (0x649E60, 0x6494D0(0)) the row with `teammate_replace` gives
    the mate its seat; 0x649C60 then puts the mate in the player's car. Without one the row's own driver races.
    [D] Each of the 13 cars that can be bought for these events has one such row per kind.
  - Driver offer: called with the offer's vehicle and livery. The row in that livery is left out (the
    player drives the car), and the own team mate does not race. [D] In each of the 6 beat-rival
    offers of these events the rival team has a car in the field.
  - An own-team event compares the rows with the team's own livery instead. That is a `_user` livery,
    which no row names [D], so none is left out.
- **Le Mans grid** [V 0x5D7630 → 0x5BDCF0] (port: `career::field::lemans_grid`), for own-team events and
  offers alike:
  - The cars start in field order. Then n passes over the slots each swap a neighbouring pair when
    `int(0, 10)` (0xA68410) is above 5.
  - A stable bubble sort by `vehicle_class.lemans_sort_order` (car +0x2E58) follows.
  - The player gets no slot of their own: `player_grid_position_base` of the pool row and the free
    race's grid option (0x5BDF10) do not count. So the player starts anywhere within the class.
- **Grid** (0x5C7D40):
  - the player's slot from the current layout's pool row (§RACE_RULES 5);
  - named drivers from `event_driver_grid_position` (same formula);
  - everyone else ranked into the free slots by
    `n − 1 − trunc((n − 1) · clamp(driver.skill + U(−0.2, 0.2), 0, 1))`.

## 13. eBay Motors used-car market (19 October 2026)

Static analysis of the eBay manager (ctor 0x675210, item vtable 0xCEA68C); private notes and
addresses in the main checkout's `local/career/notes/EBAY.md` (Ghidra 12.1.4 headless, read-only, on
the hash-pinned image; Capstone checks of the float code). Ported as `grid_tools::career::ebay`.

### 13.1 Settings and generators [V, D]
- `gameconfig/ebay.xml` (`EbaySettings`, parser 0x631E60) holds 32 values [D]. Among them:
  3 cars per model, 10..100 events, crash chances 3 % / 40 %, Buy It Now 88..100 %, auction
  length 4, value 70..130 % with noise −10..0 %, bids from 70 % in steps of 10 %, and
  0.33 / 3.0 / 500.0 "for one percent".
- `winningChancePercentage` is parsed but never read [V by absence].
- Two MT19937 generators, seeded by the original's rule (`mt[0] = seed | 1`, `mt[i] = mt[i−1]·69069`; `series::Mt`).
  - #1 makes the offers, the value noise and the buyers. #2 makes only the per-model seeds.
  - Reset seeds: 0x6529A9 and 0x221C63.
- `int(lo, hi)` = `lo + genrand % (hi − lo)`; `float(lo, hi)` = `lo + genrand·2⁻³²·(hi − lo)`.

### 13.2 Buying: fixed-price offers [V]
- There is no bidding for the buyer.
- Per-model seeds (0x65E9E0): `int(0, 0xFFFF)` per `vehicle` row in table order. They are redrawn:
  - after each career event (hook 0x587580);
  - after each eBay purchase;
  - at load, by replaying the saved refresh count from the reset seed.
- Showing a model's offers (0x668BB0) reseeds #1 with the model's seed and generates 3 cars
  (0x653360). The draws, in order:
  1. a seller among the `can_be_hired` drivers;
  2. N = 10..100 events;
  3. miles = U[250, 499]·N;
  4. event wins = trunc(U(0, 0.5)·N);
  5. race wins = U[1, 5]·event wins;
  6. per event, a major crash below 3 %, capped at N − wins;
  7. per event, a minor crash below 40 % (unused).
- Performance %, with f = wins / N:
  - f > 0.3: `1 + (f − 0.3)·10`, at most 5;
  - f < 0.2: `−(1 + (0.2 − f)·9/0.19)`, at most −10;
  - otherwise 0.
- Damageability %, with g = major / N, when g > 0.01: `1 + (g − 0.01)·(10 − 0.01)/0.49`, at most 10.
  The numerator `max − minMajorDamageFraction` is the original's own, kept.
- Price: `trunc(purchase_price · f32((100 − (miles − 500)·12/49500 + 0.33·wins − 3·major)·0.01))`,
  floored to the currency step (0x639A80: 50000 / gcd of the `currency` rates ×100 = 1000).
- Buying (0x65F540) is refused for a model already owned or a price above the bank. Otherwise
  the car joins the garage with its history (odometer in metres = miles·1609.344), the
  {model, performance, damageability} record is kept, and the seeds are redrawn.

### 13.3 Selling: an auction over career events [V]
- The player sets the duration (at most 4), a start price and a fixed price (0x65F390).
- Value (0x631B60) = `trunc((clamp(100 + race wins·0.6/0.33 − major·10/3 − miles·0.5/500, 70, 130) + U(−10, 0))
  · purchase_price·0.01f)`. The value is redrawn every event.
- Each event (0x64E760) `bid = trunc(value·(70 + 10k)·0.01f)` for k = 0..duration − 1, chop rounding
  (control word | 0xC00), floored to 1000.
  - Below the start price there is no bid.
  - At or above the fixed price the car sells at the fixed price.
  - At the end it sells at the last bid if the start price was ever reached, else it stays unsold.
  - Each step draws a random buyer.
- States 1 bid in progress, 2 fixed price met, 3 sold, 4 ended unsold, 5 no bids. Each has an
  `ebay_msg_*` popup.
- Completion (0x655F60) removes the car and its record, pays the money, and counts sold and earned
  (`fact_ebay_earnings`).
- Saved (`EBAY_MANAGER_SAVE`): sold count, spent, earned, refresh count, the bought cars' records
  and the active listings (the 0x60-byte list is the listings, not garage cars as §9 said).

### 13.4 Not traced / not ported
- What the bought car's percentages change: race setup 0x5F8940 writes `(100 + perf)/100` to
  physics +0x188C and `dmg/100` to damage model +0x434 (meanings unknown). The port keeps the
  record but does not apply it.
- Which models the eBay list shows (unlock, licence, region filters), the event-22 eBay unlock,
  whether the hook runs per race or per event (the port: per event and per driver offer), and
  how the garage car's history grows with races (the port: only eBay cars carry one).

## 14. Tier licences and the team win (10 November 2026)

Static analysis of the master Ghidra project (no live run), for the GRID World front end (backlog
row 60). Labels as above.

### 14.1 Tier tiles open by granted licences [V]

- 0x4D27F0 (`tier_tile_unlocked`): a tier tile is unlocked when the tile is valid and 0x628EF0
  (`licence_covers_rank`) holds: `tier.rank <= licence[tier.region]`. The licence array has one entry
  per region (Europe, USA, Japan, International, Le Mans).
- 0x669060 (`grant_licence`) raises `licence[region]`, opens every tier with that rank and region,
  and marks their events available except the head-to-heads (0x64E9B0, `set_event_available`).
  When a region's licence reaches 3, every other region (0..4) is granted ranks 0..3: the first
  rank-3 licence cascades to International and Le Mans.
- Callers: 0x66B1D0 (a countdown), 0x66F640 (`found_team_grant_rookie`: founding the team grants
  the rookie licence in Europe, USA and Japan) and 0x4DD090 (`grant_all_global`, grants all; [I] a
  cheat or debug path). 0x4E4890 (`fill_required_to_unlock`) fills the tile's "required to unlock"
  text.
- Roles corrected: 0x6766B0 is `key_race_song` (it names the race music of a key race, [MUSIC_RESEARCH.md](MUSIC_RESEARCH.md) §4), and
  0x675F40 is `win_earns_next_licence`, not availability code. 0x58A200 (named `tier_open` after the
  port function) is `le_mans_flow_branch`: it branches on `season_state == 1`.
- 0x656D40 (head-to-head, §2.2) is unchanged: a head-to-head opens when every other event of its tier
  has its record set.
- Where the licences live [V]: in the career-mode object (`L = *(*(P+0x1684)+0x2c)`, vtable
  0xCEA508, built by 0x66F4F0 and 0x668F90), not in the main_career unit (0x6501B0, §9.3). The array
  is five `{rank vtable 0xD0BD54, value}` pairs at L+0x34 (value at L+0x38 + region*8); L+0x30 is
  the team-active byte that 0x66F640 sets. The constructor 0x66F4F0 and the reset 0x64EC60 (vtable
  slot 2) set every value to -1 and team-active to 0; the serialiser 0x64EB60 (vtable slot 1) reads
  the team-active byte, the five values and a count of per-event flag bytes (the map at L+0x5C,
  0x68ADA0 lookup; [I] the available flags 0x64E9B0 sets). So the original saves the licences.
- Who raises them [V]: 0x669060 checks only the ranges (0x62C380 rank <= 3, 0x62C270 region <= 4)
  and raises `licence[region]` only when it is below the new rank (0x67C440). Its callers are
  0x66B1D0, the rank-promotion check run by the event reputation gain 0x66E1C0 (for each rank between
  the old and the new one it records the pending promotion at P+0x168C/+0x1690, lowers the countdown
  +0x1694, and grants that licence), 0x66F640 (founding: rookie in Europe, Japan and USA), and
  itself (the rank-3 cascade). 0x4DD090 has no direct callers.
- Consequence for the port [V reasoning, no live check]: reputation never falls and every promotion
  grants, so after founding `licence[r]` equals the region's rank (0x639150), with rookie as the
  floor founding grants; the first rank 3 comes from the total reputation, which 0x639150 also turns
  into rank 3 everywhere, matching the cascade. `Career::tier_open` therefore tests `rank(region)`
  and needs no saved licence array (§9.4). Before founding the original's licences are -1 and the
  port requires `team_founded`. Le Mans is not entered through tier tiles but through the Le Mans
  flow (§2.4, `le_mans_entry_decision` / `lemans_select`, the event picked by the car's class); the
  port opens the Le Mans tiers only while the entry is pending. If a later rule lets reputation
  fall, the port must start saving the licences.

### 14.2 Team win: ties go to the player [V]

- 0x6779C0 tests 0x660E90 (`player_team_position`) only when its flag +0x48 is set.
- 0x660E90 keeps the cars of the player's class, sums each team's value, and sorts the teams by the
  sum, descending, with the insertion sort 0x68F970 (`team_sum_insertion_sort`), which keeps the
  player's team (inserted first) ahead of an equal sum. The bonus is paid when the player's team is
  at index 0, so a tie pays.
- Keys [V, 10 November 2026]: the player and the teammate (car types 1 and 2) have key 0. An AI car
  takes its team override (car +0x14), else its driver's `team_id`, and its key is that row's
  `team.id` read by 0x81AAD0, which writes only on a hit; the key starts at 0. So an AI car without a
  driver or team, or whose team has no row, has key 0, the player's key, and adds to the player's
  sum. The new entry's "player" flag is `key == 0`. Le Mans fields (0x663860) give each AI car its
  `lemans_restrictions.driver_id`, so they follow the same rule.
- [D] In the shipped data no career AI car has key 0: every `event_driver`, `event_legend` and
  `lemans_restrictions` driver has a team row, and no team row has id 0 (test
  `data::tests::every_career_ai_driver_has_a_team`). The rule changes no shipped event.
- [I] The car fields +0x0C (tested before the driver) and +0x14 (team override) are read from this
  routine only.
- Port: `rules::player_team_first` pays on a tie (test `a_tied_team_standing_goes_to_the_player`)
  and adds an AI car of team 0 to the player's sum (test
  `an_ai_car_without_a_team_counts_for_the_player`).

## 15. Money on screen (27 December 2026)

### 15.1 The conversion [V]
- The database, the saves and every rule hold pounds. Only the text is converted, by one routine:
  `FEMoney` 0x4DF4A0 (20 callers: the header and its "Cash required" 0x4E3C60, driver offers, event prizes, car
  prices, fee ranges, sponsors 0x4E1F80 and 0x54E580, the bank 0x555620, eBay messages, loading facts 0x4E4ED0).
- The currency is the player's: 0x4D65B0 reads the profile's `player_nationality_id`, 0x4D57F0 that
  `nationality` row's `currency_id`. Neither the language nor a setting takes part.
- Shown amount: `(int)(stored × conversion_rate + 0.5f)` in single precision (0x4DF637), digits in groups of three
  with the currency's separator, put into the language's `currency_value_string` (`[SYMBOL][VALUE]` in English).

| `currency` row | rate | separator | nationalities |
|---|---|---|---|
| pounds_sterling | 1 | comma | 4 (English, Scottish, Welsh, Northern Irish) |
| dollars | 2 | comma | 24 (American, Japanese and others) |
| euros | 1.5 | dot | 32 |
| yen | 230 | dot | none |

- The eBay price step (1000, §13.2) keeps every shown price whole at all four rates.
- The bank speech's milestones use the same rate (0x521EA0, docs/CAREER_GUIDE_SPEECH.md).

### 15.2 Stored and shown in the running original [V]
An American profile; the bank read from memory at each step, the page photographed.

| Where | stored | shown |
|---|---|---|
| Header | 900,000 / 4,960,000 / 40,797,500 | $1,800,000 / $9,920,000 / $81,595,000 |
| Offer 2 (Hudson Tech): fee, bonus | 4,000 / 1,000 | $8,000 / $2,000 |
| Its bank page: wages, rewards, team win, flashback, total | 4,000 / 1,000 / 0 / 3,000 / 8,000 | $8,000 / $2,000 / $0 / $6,000 / $16,000 |
| A sold Mustang Boss 302: bank before and after, "Sale Value" | + 29,000 | $58,000 |
| "Cash required" with a bank of 0 and of 8,000 | 40,000 / 32,000 | $80,000 / $64,000 |

- So `start_race_team` = 40,000 stands. Founding took 40,000 from a bank of 5,000,000.
- "Cash required" is what is still missing, not the whole sum.
- A driver offer's bank page keeps the Team Win Bonus row, at 0.
- An offer race that was retired from fails both goals and pays 0 in every row.

### 15.3 Port
- `career::currency::Currency` (rate, symbol, separator, pattern) sits in the catalogue; `Catalogue::money` is the only
  way the career pages, the pause menu, the reward pages and the sponsor update write money. Saves, prices and rules
  are unchanged.
- The player's nationality is `[game] nationality` (`Catalogue::set_nationality`). AUTHORED: without one the amounts are
  in dollars, as for an American (`PLAYER_NATIONALITY`), and the rankings show the Earth as the player's flag.
- The original's setter (0x4C7C60) writes `player_nationality_id` and then `imperialunits`: the unit row of the
  nationality (`units_id`) is anything but `metric` [D]. Both stay separate options after that.
  PC Settings does the same (`pause_menu::change`).
- Every other number is grouped with the currency's separator too (0x4E3660, 0x4DF2F0) [D]: `nationality::separator`.
- A length is miles or kilometres by the units option (0x4C8430) [D]: `nationality::length`. The offers' page used miles
  for everyone before.

### 15.4 Corrections and addresses from the same runs [V]
- Career profile (0x61C810): the five reputations are at +0x15FC to +0x160C and the thresholds from +0x1610, not
  at +0x15F0.
- The player's car has a controller that swaps between a human and a computer driver (0x81C140). The game asks for the
  computer when a race is retired from (0x585E96), and a computer driver finishes whole career races.

## 16. The original's career, recorded (27 December 2026)

In the night of 27 December the original was driven through a career 18 times by a recorder, from new
profiles and prepared banks: pages, bank, save and rankings at each step. The material stays private. This
section holds what it shows against the port; `career/recorded.rs` replays the runs through the port's
rules and compares amounts, slots, pool sizes and a digest of both ranking lists.

### 16.1 What the runs show [V]

| Run | Bank and reputation |
|---|---|
| Offer 2 met at Normal, no flashback used, no team | 4,000 + 1,000 + 3,000 = 8,000; 225 becomes 203 |
| Offer 12 retired from | 0 and 0; the slot moves on |
| Offer 5 met with a team | 7,500; 135; it counts for the season |
| Offer 2 founding the team | 39,500 + 8,000 − 40,000 = 7,500; not in the season, the team has earned 0 |
| Event 27 won, two races | 20,000 + 20,000 team win + 6,000 flashbacks; 18,000; next pot 20,000 |
| Event 7 won, goal of the major sponsor met once | 30,000 + 20,000 + 6,000 + 5,000; Pro licence of Europe |
| Event 7 second, minor sponsor content twice | 25,500 + 4,000 + 6,000; 14,400; next pot 24,000 |
| Head-to-head 69 lost, won | 0; 500,000 + 3,000; no reputation |

- **`REWARDS_SAVE`** holds the per-race records, the reputation pots {event, pot, minimum, first pot}, then the
  500 drivers and the teams (count, then 14 bytes each: id, value, place, change) and the update counter.
- A race of an own event joins the season when it **starts**: the count is one higher on the loading screen.
  0x67BDA0 adds it through 0x689660 and nothing takes it back [D]. The port adds it with the result, or when the
  player abandons the event.
- The offers of a won event arrive in the order third place, second place, first place.

### 16.2 The port against it

| Part | Original | Port before | Now |
|---|---|---|---|
| Driver offers on show | three, one per slot; the lists go round | up to six, each once | as the original |
| Offer reputation | with the bonus factor | bare | as the original |
| Retired offer race | pays nothing | paid the wages | as the original |
| Test offers' wages | paid | none | as the original [V static] |
| Season's Earnings | nothing from before the team or from its founding offer | counted | as the original |
| Rankings | from the first day, exact order | from the founding, other order of ties | as the original, digests equal |
| Team mates for hire | by licence: 131, 175, … | all 345 | as the original |
| Owned cars' history | counts the team's races | only what an eBay car came with | as the original |
| Head-to-head | prize and Flashback Bonus for a win only | sponsors paid too, and a lost one its Flashback Bonus | as the original |
| New sponsor offers | easiest first | hardest first | as the original |
| First team livery | `<default_livery>` | first choice of each table | as the original |
| Before the team exists | the career opens on Driver Offers; Back leaves it | GRID World | as the original |
| Pages after an event | drivers, teams, Hall of Fame if moved, sponsors, team mate's sponsors, reputation, bank, new sponsor offers, garage scenes, eBay, season end | standings and sponsors a second time as text; no page for new sponsors | as the original, except the garage scenes |
| After a head-to-head | its closing scene, then the menu | a bank page | as the original |
| Reputation of an offer | on the list and on Race Options, with the factor | not shown | on the offer's page and on Race Options; the list is row 781 |
| eBay sale | the seller sets length (one event), start price (40 % of the price as new) and Buy It Now (the price as new) | four events at fixed prices | as the original |
| Wash Car | on the car's page | missing | as the original |
| Garage scenes | first, second and third garage, team founded, licences, first sponsor; the second one asks for a team mate | none | as the original. No car is ever won (GARAGE_WORLD.md "Presentations") |
| Season count | when the race starts | when it pays | row 853 |
| Team mate page | three results and the current one; also searched by winnings | the whole list | row 854 |
| Event page | tabs for history, Hall of Fame and tracks | one page | row 856 |

Equal already: every sum of 16.1 except the offer reputation, the shrinking pot, the founding price, the
season's length and its end after a refused Le Mans, the direct sale price, the eBay price step.

## 17. Knockouts: career Drift GP and touge (29 December 2026)

Eight career events are knockouts: 21 and 37 (Drift GP, 8 drivers), 12, 46 and 59 (Drift GP, 16), 40 and 45 (Pro
Touge, 8) and 10 (Midnight Touge, 8). Their `num_competitions` is 1. Read from `grid.exe`, `flow.bin`,
`states.bin` and `database.bin`, and compared with two recorded runs of 29 December (17.4). Port: `career/knockout.rs`.

### 17.1 The tree [D]

- The event's competition (vtable 0xCE93F0, constructor 0x66CD80) is a list of rounds (vtable 0xCEA128), each a list
  of matches (constructor 0x66BA00).
- 0x672240 fills a round. The number of entrants goes up to 2, 4, 8 or 16 (0x62B400); match i takes entrants 2i and
  2i + 1 in list order. No pair is drawn.
- The first list is the career field, and the player heads it (0x649E90). So the player always drives in the first
  match, first against the event's first remaining `event_driver`, then against the winner of the neighbouring match.
- 0x672590 runs when every match of a round is over: 0x671950 collects the winners in match order, marks the losers as
  out (driver +0x1A9) and the next round is filled. After the last round the event ends.
- 0x673630 makes the final places, from the last round back: the winner of the final, the loser of the final, then the
  losers of each earlier round. 0x661E90 walks the matches of a round from the last to the first, so the loser of the
  first match stands last of that round. A player who loses with 8 drivers is therefore 8th, 4th [V, both recorded]
  or 2nd [D].
- The standings give the places their points from the ordinary table, and the event pays by the standings: places
  without points are equal. Event 46 has 16 drivers and points for 12, so a player beaten in the first round got the
  prize and the reputation of the 13th place [V, 31 December].
- The page swaps some pairs of the first round: bit m of a mask that the event draws once (+0x60 of the competition,
  read by 0x4D8B90) puts the second driver of match m on top. In later rounds the place in the tree decides. This
  changes only the picture.

### 17.2 The matches without the player [D]

0x66B410 builds a temporary virtual race (DISCIPLINES.md 4.2) and 0x661720 gives every entrant of the match one result
of it through 0x640D90. A Drift GP takes the score branch. The touges take the time branch of 0x680B20:

- n = 8 − (`star_level` + the career rank's place, counted from 0 [I]);
- low = 1 + 0.05 n, held within 1 and 1.4; high = 1.15 + 0.0625 n, held within 1.15 and 1.65 (without a difficulty
  object 1.0 and 1.2);
- time = base · low + s · (base · high − base · low), with the draw s of 0x67D6C0.

A Pro Touge match has two legs and takes two results, the other two formats one.

### 17.3 The pages [D]

- After a race the player's entry in an unfinished event leads from `post_race_exit` (0x584AF0) through `next_ko_round`
  to the tree page: `knockout_tree_small` for 8 drivers, `knockout_tree_full` for 16. The guide says
  `Knock_Out_Player_Won` or `Knock_Out_Player_Lost` there.
- 0x547460 fills the page (glyph `comp_tree`). Colours: `ko_tree_player`, `ko_tree_unraced_known`, `ko_tree_race_loser`
  and `ko_tree_winner`. A beaten player or team mate keeps their colour. The arrow behind a bar shows only for a driver
  who goes on, and only the lines on the player's own way light up.
- The page opens (0x535AF0) on the player's last match and then runs by itself (0x548A40), with the `ko_tree_*` timers
  of persistentdatacommon.xml:

  | since the round began | after a win | after a defeat |
  | --- | --- | --- |
  | 1.0 s | the arrows of the round fall into place | the arrow of the player's match |
  | 1.9 s | the camera moves to the player's next match | the camera moves to the next round |
  | 2.5 s | the player's bar lights up, Continue shows | the bars turn over with names and results; the next round begins, or Continue shows |

- The bars and titles look brushed: fine streaks run across them, the same on every bar of a column. They are the
  first line of texels of `pattern_map_03.tga` (its opacity), 7.56 texels to a unit along the bar, and nothing across
  [M: correlation 0.91 to 0.96 on four bars of two columns in my recordings]. The materials say `PatternScale` 80,
  which is 3.2 texels to a unit both ways, and `feig3d_genericGMPD` in `shaderpack.pssg` has no such stretch [D]. The
  other pages show the map in two directions with the same program. I have not found the cause; the port takes the
  measured values for this page (`career_tree.rs`, `BRUSHED`). Where the line starts differs by column, which the
  port leaves out.
- The page stands in the race's scene before its final merge, like the pause menu's letters (PAUSE_MENU.md section 3):
  in the recordings bars and titles are brighter than their own colours and glow softly [M]. The port lays its picture
  there too (`track_grade::overlay`).
- Select does nothing before Continue shows. The third button, Find My Team Mate, shows then, but only with a team
  mate in the field. It moves the camera to their last match and back (Find Me).
- The next round of a Drift GP restarts on the same track without a loading screen; a touge goes through the loading
  world. flow.bin [D]: `knockout_tree_small` or `_full` → black → `discipline_decision_maker` → (Drift GP) autosave and
  best lap save → `next_race` (0x58ABC0, which also makes the race's flashbacks anew) → `restart_leg` (0x59B040) →
  `c_pre_prerace_enter_decision_maker`, where every race starts. `skip_race_intro` never skips there, so the new pair
  has its intro.
- Port of that: `next_match.rs`. The results of the other matches are drawn when the event starts, so the race of a
  match also loads the rivals of all matches after it (`[drive] drift_later_rivals`, up to three cars) and keeps them
  hidden. After a won match the career's files move on as before and the new match starts in the same race: car, clock,
  virtual rival, names, both scenes, voices and song. If anything of it is missing, the match loads like any race. A
  touge and the phone always do that.
- The loading screen shows the standings of drivers and teams only after the final (0x4EC4C0) [D, V].
- Behind the page stands the race's scene, seen by the state `ko_screen_camera_instant`: the camera of the results
  page with other offsets, from the staged pair (`use_drift_slots`).
- Port: `career/knockout/page.rs` (what shows and when) and `career_tree.rs` (the page). It opens when the race that
  leaves is black, so the closing scenes and results pages know nothing of it. A won match leads straight to the next
  race (`career_screen::next_match`), Retire Event past the page. AUTHORED: the mask of swapped pairs comes from the
  drawn results; the guide's line on this page does not count as heard in the career's save.

### 17.4 Two runs of the original [V]

Event 37 (Drift GP) was lost in the first round, event 45 (Pro Touge) won in the first round and given up in the
semifinal.

- **After a defeat** the tree page plays on: first round, semifinal, final, the empty bars filling with names and
  results, and Continue once the final stands. All other matches are calculated to the end. Then come the event
  standings of drivers and teams, the sponsors, the reputation with Race Licence and the bank.
- **After a win** the page moves on to the next round, where the next pair stands without results. A touge then
  loads the next race; its loading screen has no standings.
- **Places** are those of 17.1: the player, out in the first round, was 8th of 8, behind the other three losers from
  the last match to the first. The standings give each place the points of the ordinary table (20, 18, 16, ...).
- **Calculated results**: eight of them lie in the ranges of 17.2 (rookie, one star; n = 7).
- A bar shows the name, the team and the result (`41,670 PTS`, `01:58.47`, `DNF`); the winner's is yellow with a laurel.
- A touge match shows Time Difference and the results after each leg, a Drift GP its scoreboard; both have a scene with
  the two cars, the sums and the winner before the tree.
- Giving up the event in the pause menu leads straight to GRID World, without any page.

- Event 46 (Drift GP, 16 drivers), lost in the first round on 31 December: the page has four rounds, 1st Round, 2nd
  Round, Semifinal and Final, with the run and the times of the small one. Find My Team Mate moved to the team mate's
  lost match and then read Find Me.
- All rounds of an event are driven on the same road. A won final has no tree page: the loading screen with the
  standings follows.

### 17.5 Open

- Whether the second and later rounds have a race intro.
- 0x641810 swaps the winner of a Drift GP match when all its entries carry the flag +0x15; the flag is not traced.
