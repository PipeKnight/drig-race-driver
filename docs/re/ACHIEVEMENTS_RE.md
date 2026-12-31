# Achievements in the original executable

Where GRID (2008, PC) decides its achievements, the thresholds it reads, and how DRIG's
achievements (`crates/grid-app/src/achievements/race.rs` and `career.rs`) map to them. Written for
the race-side batch (December 2026); the catalogue and status table are in
[ACHIEVEMENTS.md](../ACHIEVEMENTS.md).

Labels: [D] decompiled and read, [V] verified in a run, [I] interpretation, [O] observed in data.
Pseudocode and the extracted `gameconfig` file stay under `local/` (not in the repository).

## Machinery

| Address | Name | What it does |
|---|---|---|
| 0x5B8230 | `achievement_config_load` | [D] Reads the achievement thresholds from the game configuration (the table below). |
| 0x5C42C0 | `achievement_manager_ctor` | [D] Builds the achievement object (0x108 bytes), kept at app+0x2280. |
| 0x4F11D0 | `race_context_ctor` | [D] The race context that the race-side checks read (grid, positions, event type). |
| 0x5B7DE0 | `achievement_unlock` | [D] The one generic unlock: `(index, 1)` on the platform's achievement interface. |
| 0x5B7ED0 | `achievement_unlock_0x19` | [D] Wrapper that unlocks index 0x19. |
| 0x5B80E0 | `achievement_unlock_0x41` | [D] Wrapper that unlocks index 0x41. |
| 0x5B8170 | `achievement_unlock_0x2b` | [D] Wrapper that unlocks index 0x2b. |
| 0x5B81F0 | `achievement_set_flag` | [D] Sets a per-achievement progress flag. |
| 0x5B80D0 | `achievement_clear_flag` | [D] Clears it. |
| 0x5B8440 | `achievement_counter_add` | [D] Adds to a saved progress counter. |
| 0x5B8470 | `achievement_counter_get` | [D] Reads one. |

Every condition ends in 0x5B7DE0 with a fixed index; there is no data-driven condition table.
DRIG mirrors that shape with one shared mechanism per kind of condition instead of per-index
code (below).

## Call sites

| Address | Name | Conditions it checks |
|---|---|---|
| 0x5D0EF0 | `race_achievement_tick` | [D] Not a per-tick check: the race listener's finish callback (below, "When the checks run"). Back To Front: the gear is reverse (gear index 9) when the player crosses the line in position 0, in event types other than 3 and 4. Hard Charger (index 0x24): a win whose grid slot is the last (`count − 1`) of more than 11 cars. Also Flashback & Win 0x2c, Spin & Win 0x0c, Sunday Drivers 0x2e and Le Mans Rookie 0x32 (rules below). |
| 0x5D4200 | `achievement_periodic_check` | [D] The manager's per-update check (vtable +0 slot 1): distance, airtime, Car Wreck, Speed Demon, the drift indexes, You Again?, Keep Rolling, the odometers, Road Block and others (rules below). |
| 0x5C4520 | `achievement_lap_completed` | [D] The race listener's lap callback: Record Breaker 0x3b ("Career rules"). |
| 0x5D5F00 | `race_finish_achievements` | [D] At the player's finish; its argument is the finishing position (−1: not classified). Index 0x18 for any classified offline finish (New Kid on the Block [I]) and 0x4a for position 0 (First Win [I]). Index 0x5b counts won races with no contact flag (`[app+0x2190]+0x154`, the contact byte of the car monitor, which a Flashback restores); a race with contact sets the event flag 0xd8 instead. Index 0x13 needs every vehicle marked `count_towards_achievement`; 0x37 and 0x3f compare the venues and city tracks raced ("Career rules"); also 0x18, 0x4a, 0x56, 0x57, 0x5c, 0x2a, 0x14. |
| 0x5C47B0 | `event_end_achievements` | [D] When an event ends. Gentleman Driver (index 0x23): the event was won and the event flag 0xd8 is clear; the flag is cleared for the next event. Also Touge King 0x45, Full Rep 0x20, Winning Streak 0x48, Team Win 0x4b, 1st and 2nd at Global 0x40 and Le Mans Legend 0x49 ("Career rules"). |
| 0x5C3890 | `lap_record_check` | [D] A completed lap against its record; a world record unlocks 0x41 through 0x5B80E0. |
| 0x653B60 | `sell_car_achievement` | [D] A sale above the purchase price unlocks 0x35 (Power Seller, career). |
| 0x5821F0 | `hire_team_mate_achievement` | [D] Hire & Fire 0x2b through 0x5B8170. |
| 0x656100 | `add_money` | [D] The first purchase unlocks 0x19 through 0x5B7ED0 (First Wheels, career). |
| 0x709000 | `online_race_achievements` | [D] Online indexes 0x4f, 0x51, 0x4c, 0x4d. |
| 0x424650 | `total_damage_percent` | [D] The total damage percentage that `terminalDamageAchievement` is compared with (docs/MECHANICAL_DAMAGE.md). |

## Thresholds from the game configuration

[O] Read by 0x5B8230 from the shipped configuration (values only; the file stays local).
[D] 0x5B8230 runs on the manager's +0xc subobject: a loader offset plus 0xc is the manager
offset that the checks read (`secondsInAir` +0xc0, `rollCount` +0xc4, `fastestSpeed` +0xc8,
`notPileUpSize` +0xd8, `terminalDamageAchievement` +0xdc, `lemansCircuitId` +0xe4). The
constructor 0x5C42C0 writes other defaults first (`secondsInAir` 4.0, `money` 1e6,
`notPileUpSize` 4, `lemansCircuitId` 0x1c) that the configuration replaces.

| Key | Value | DRIG constant (race.rs) |
|---|---:|---|
| `firstDistanceAchievement` | 500 (miles) | `SHORT_HAUL_MILES` |
| `secondDistanceAchievement` | 1000 (miles) | `LONG_HAUL_MILES` |
| `favouriteCarDistance` | 750 (miles) | `ONE_CAR_MILES` |
| `secondsInAir` | 1.0 | `AIRTIME` |
| `rollCount` | 20 | `ROLLS` |
| `fastestSpeed` | 200 (mph) | `SPEED_DEMON` |
| `driftKingCombo` | 50 | `DRIFT_COMBO` |
| `longestDrift` | 5 (s) | `DRIFT_SECONDS` |
| `notPileUpSize` | 3 | `PILEUP_OVER` |
| `terminalDamageAchievement` | 0.25 | `SEVERE_DAMAGE_PERCENT` (25 %) |
| `lemansCircuitId` | 33 | `RECORD_LAYOUT`: despite its name, the layout of Record Breaker (`track_model` 33, the Okutama Grand Circuit) |
| `recordBreaker` | 90 (s) | `RECORD_SECONDS` |
| `money` | 1400000 | `RICH` (career.rs) |

## When the checks run (F1437)

- [D] The manager's +8 subobject (vtable 0xce09a4) is the race listener that
  `tracker_set_race_listener` 0x908F90 stores at tracker +0xF1E4 (docs/LE_MANS.md §2.7).
- [D] `line_crossing` 0x912170 calls the listener's slot 1 (0x5C4520) on every lap the human
  (car +0x6C == 0) completes, and slot 2 (0x5D0EF0) only when the laps completed equal the event
  laps and the race type (tracker +0xF1B0) is not 3 (Le Mans). The time-limit expiry 0x90E1B0
  also calls slot 2. So every position-0 test in 0x5D0EF0 is a finishing win; Le Mans never
  reaches it through a crossing.
- [D] 0x5D4200 is slot 1 of the manager's main vtable (0xce09c8) and runs each update; its rules
  fire mid-race as soon as they hold. Each unlock goes through `(*(manager+0x30))->vtbl[+0xc](index, 1)`
  when the enabled byte +0xf0 is set and the game mode `[[app+0x234c]+0x80]` is not 3 (or a
  per-index allowed byte is set).
- [D] 0x5D0EF0 checks nothing during a touge (`[app+0x23ec]+8 != 2`).

## The car monitor

[D] The statistics behind most rules live in the Car Monitor (constructor 0x9E9E80, created at
0x67A1D0 and stored at app+0x2190; vtables 0xd17a08, 0xd14ed0 and 0xd14e80 at +0xc). Its update
0xA053F0 runs on the player car:

| Offset | Meaning |
|---|---|
| +0x60 | distance driven this race (Short Haul, Long Haul with a saved total) |
| +0x70 | top speed this race (Speed Demon) |
| +0xf8 / +0xfc | current airtime (reset at touchdown) / longest |
| +0x98 | count of changes into the terminal damage status (car +0xD234 != 7) |
| +0x108, +0x10c | roll thresholds 0.5 and −0.5 on the body's up component |
| +0x11c, +0x124 | half-rolls of the current episode; total rolls this race |
| +0x130..+0x148 | the spin detector 0x988B30 (below); +0x12c copies its count |
| +0x154 | contact byte (Gentleman Driver through 0x5D5F00) |

- [D] Airtime: a frame with none of the four wheels in contact (car +0x1a50, +0x1ba0, +0x1cf0,
  +0x1e40) adds to +0xf8; any contact resets it. The body is not consulted.
- [D] Rolls: the up component below 0.5 starts an episode; each crossing of 0.5 or −0.5 adds a
  half roll; the episode ends when its timer +0x118 reaches 1.5 s (+0x114; what resets the
  timer was not read), and then
  `round(half-rolls)` joins the race total +0x124.
- [D] Spin detector 0x988B30 (T = 3 s at +0x13c): it arms when the yaw rate reaches
  2π / (1.5 T) (80°/s), then adds the yaw while the car turns the same way. More than
  5.340708 rad (306°) within 1.5 T (4.5 s) counts a spin; a reversal or the time limit disarms
  it. A slip-time condition with fraction +0x144 = 0 always holds. There is no speed minimum.
- [D] Flashback: replay_setup 0x64ECD0 registers the monitor's +0xc as the recordable
  "car monitor" (0x64F3D5). Its write 0x99E460 and apply 0x99E990 save and restore the
  position, distance +0x60, top speed +0x70, airtime +0xf8, the roll episode and total, the
  spin detector with its count, the airborne flags and the contact byte +0x154. The terminal
  damage count +0x98 is not restored. A Flashback therefore rewinds this race's distance, top
  speed, airtime, rolls, spins and contact; unlocks already granted stay.
- [D] Flashback & Win: the flashback return handler 0x63E7C0 calls `achievement_set_flag`
  0x5B81F0 (manager +0xe1) and adds one to `[app+0x22f0]+0xa0`; `race_reset_handler` 0x65B2C0
  clears the flag through 0x5B80D0, and 0x5D0EF0 clears it after its check.

## Recovered rules

S is the car monitor, T `[app+0x22f0]` (saved progress), "cars" the car count 0x9AD030,
"game mode" `[app+0x23d0]+0x50`, "event type" the event's type field, "progress" laps completed
plus the lap fraction capped at the event laps (0x5CBD40), "event laps" 0x5E62B0.

| Achievement (index) | Site | Rule [D] |
|---|---|---|
| Spin & Win (0x0c) | 0x5D0EF0 | finishing win, S+0x12c > 0 (at least one spin this race), game mode != 4, event type 0, 1, 5 or 6 |
| Flashback & Win (0x2c) | 0x5D0EF0 | finishing win with the flag set, game mode != 4, event type 0, 1, 5 or 6 |
| Hard Charger (0x24) | 0x5D0EF0 | finishing win, human, grid slot == cars − 1, more than 11 cars, mode object vtable +0x7c false |
| Back To Front (0x46) | 0x5D0EF0 | finishing win in gear 9 (reverse), progress >= event laps, event type not 3 or 4 |
| Sunday Drivers (0x2e) | 0x5D0EF0 | at the human's finish, win or not: more than 11 cars, game mode 0 or 5, event laps > 1, and the smallest lead over every other car (none excluded) >= 1.0 lap |
| You Again? (0x2f) | 0x5D4200 | mid-race: more than 11 cars, game mode 0, the human not finished (car +0x2E64 == 0), event laps > 1, the largest lead over an unfinished car >= 1.0 lap |
| Airborne (0x0d) | 0x5D4200 | `secondsInAir` (1.0) <= S+0xf8 (wheels only) |
| Car Wreck (0x0f) | 0x5D4200 | S+0x98 != 0 (the car became terminally damaged this race), the lattice deformation 0x99EBB0 > 0.25 (strict), and the car is still terminal (0x99A720) |
| Road Block (0x0e) | 0x5D4200 | the player's physics body exists and `notPileUpSize` (3) < `[[app+0x218c]+0x5c]` + 1, a counter of the vehicle manager (its writer is not traced) |
| Speed Demon (0x44) | 0x5D4200 | 200 mph < S+0x70 (strict), every mode |
| Keep Rolling (0x2d) | 0x5D4200 | 20 < S+0x124 + T+0x7c + S+0x34 (strict; rolls rounded from half-rolls) |
| Short / Long Haul (0x26, 0x28) | 0x5D4200 | 500 / 1000 miles <= S+0x60 + T+0xe0 |
| High Mileage (0x25) | 0x5D4200 | 750 miles < the favourite car's record +0x10 |
| Combo King (0x11), Keep Drifting (0x33) | 0x5D4200 | drift combo >= 50; drift length >= 5 s |
| Gentleman Driver (0x23) | 0x5C47B0 | event won, event flag +0xe0 clear (no round finished with the contact byte), the mode record field `[+0x38]+0x10` == 0, not head-to-head (0x637930) and 0x468C60 false |

[I] The executable holds no name table, so the titles come from the rules. [O] The indices rise in the
catalogue's order for every achievement whose rule names it, which settles the others: 0x32 is Le Mans
Rookie (gated by the mode object's vtable +0x98, `0x99A720() == 0` and online checks), 0x48 is Winning
Streak and 0x4b is Team Win.

## Career rules

"Rank", "place" and "position" count from 0. DRIG's names are in `achievements/career.rs` unless noted.

| Achievement (index) | Site | Rule [D] |
|---|---|---|
| Gotta Drive 'Em All (0x13) | 0x5D5F00 | every `vehicle` with `count_towards_achievement` (45) has a driven distance above 0 |
| Driver for Hire (0x14) | 0x5D57D0 | the completed driver offers cover Europe, the United States and Japan |
| When Will I Be Famous? (0x15) | 0x5F9DA0 | the player's place in any event's Hall of Fame is below 5 |
| Global License (0x17) | 0x5D4200 | rank 3 in any of the four regions |
| First Wheels (0x19) | 0x656100 | a car was bought for a price other than 0 |
| Full Rep (0x20) | 0x5C47B0 | event won, difficulty > 3, Pro Mode, head camera, manual gears and realistic damage on, traction, brake and steering aids off, format 0, 1, 2, 3, 5 or 6 |
| Corporate Power (0x21) | 0x5D4200 | the major and all 7 minor sponsor places are filled |
| Head 2 Head (0x2a) | 0x5D5F00 | a head-to-head event was won |
| Hire & Fire (0x2b) | 0x5821F0 | 0x4DBFD0 compares `driver.rank_id`: the new team mate's is above the replaced one's; there must be one |
| Filthy Rich (0x34) | 0x5D4200 | money > 1,400,000 |
| Power Seller (0x35) | 0x653B60 | sold for more than the car's price paid (car +0x18), which is not 0 |
| Globe Hopper (0x37) | 0x5D5F00 | every `track` with `count_towards_stats` (15, 0x5CBC30) raced |
| Top of the Tree (0x39), Top of Team Leaderboard (0x3a) | 0x5D4200 | first in the driver or the team rankings, while the own team exists (0x628F20). The team's place is looked at only after a paid own event (0x67B910 sets the flag +0x3E50), so a new team, last in the list with place 0, does not count |
| Record Breaker (0x3b) | 0x5C4520 | a lap of `track_model` 33 in its own direction above 1 s and below 90 s, in any car |
| Seasoned Pro (0x3e) | 0x5D4200 | 51 events won; 0x65D440 counts them, and only the reward routine of the team's own events calls it, not those of head-to-heads and Le Mans |
| City Slicker (0x3f) | 0x5D5F00 | every `city_track` (7, 0x6091A0) raced |
| 1st and 2nd at Global (0x40) | 0x5C47B0 | 0x6707A0: the places of the player and the team mate add up to 1, in an event of the International region |
| Hot Lap (0x41) | 0x5C3890 | a completed lap below the `world_record` row of the layout and the car's grade |
| Touge King (0x45) | 0x5C47B0 | a touge event won on difficulty > 3, in any game mode |
| Le Mans Legend (0x49) | 0x5C47B0 | a Le Mans event won in Pro Mode |
| Team Win (0x4b) | 0x5C47B0 | its third argument, while the own team exists |

- [D] 0x5C47B0 reads the race options from the block that 0x4CF0E0 copies: +0x24 difficulty, +0x28
  realistic damage, +0x2C Pro Mode, +0x30 head camera, +0x34 traction aid, +0x38 transmission, +0x3C
  brake aid, +0x40 steering aid.
- [I] Difficulty 4 is Extreme and 5 Ninja, as in the options' own table (DRIG's star level).
- [I] The caller of 0x5C47B0 was not found. Its first argument is taken as "the player won the event"
  and its third as "the team has the most points" (DRIG: the team win bonus of the bank page).
- [I] The format numbers count `competition_format` from 0, one less than its ids: Full Rep leaves out
  the drift freestyle, the endurance race and the head-to-head.
- [O] The database has 45 ordinary events in the three regions and 6 in the International one, which
  makes the 51 of Seasoned Pro.
- [I] The original checks the career's state each update. DRIG checks it at each save, and
  credits an older career when it is opened.
- [D] The 8 Ball Pack rules need a car with `dlc` id 1: Drift Master a combo of manager +0xf4 (99),
  Gas Guzzler more than 250 miles, Clean Passing a win from the last slot without contact. Not ported
  (backlog row 220).

## DRIG mapping and interpretations

One mechanism per kind of condition, the same for every track, layout, car and discipline:
player telemetry each fixed tick, car-to-car contacts of the field, the standings at the
player's finish, and long-term progress saved in `achievements/progress.json` beside the
unlock files. Where the original's exact rule was not read, DRIG's rule is marked [I]:

The recovered rules above are ported (backlog row 368, closed by F1447):

- [D] Spin & Win: the spin detector of 0x988B30 on the body's heading about the vertical axis
  (arm at 80°/s, more than 306° within 4.5 s, a reversal disarms, no speed minimum), then a
  classified win.
- [D] Airborne: 1.0 s or more with no wheel in contact; contact of the body does not matter.
- [D] Car Wreck: the player car became terminal this race (vehicle +0xd234 left 7, the
  monitor's +0x98), is still terminal, and its lattice deformation 0x99EBB0
  (`grid_tools::speech::lattice_deformation`) is above 0.25. The check runs outside the racing
  state because the port retires a terminal car in the same tick.
- [D] Keep Rolling: the roll episodes of 0xA053F0 (up below 0.5 opens one, each crossing of
  −0.5 or back above 0.5 adds a half roll and restarts the timer, 1.5 s without a crossing ends
  it); the episode's half rolls, rounded half to even like the x87 default, join the saved
  total, which must exceed 20. [I] The port rounds per episode at its end like the original
  but saves the total only then; an episode open at the finish is lost (row 390).
- [D] Speed Demon: the race's top speed above 200 mph, in every player race (the catalogue's
  career wording is a proposal).
- [D] Hard Charger: the last grid slot of more than 11 cars, then a win.
- [D] You Again?: more than 11 cars, event laps > 1, the player still racing, a lead of a lap
  or more over another car. [I] Game mode 0 is taken as a career round (not Race Day), and an
  "unfinished car" is one still racing [V]: a retired rival leaves the set once it has stopped (AI_RULES_RE_2026_12.md §1.2).
- [D] Sunday Drivers: at the player's finish, win or not: more than 11 cars, event laps > 1 and
  every other car, finished or out, a lap or more behind. [I] Game modes 0 and 5 are taken as
  a career round and a Race Day race.
- [D] Flashback: each tick inside the replay's memory window keeps a snapshot of the race's
  measures (distance, top speed, airtime, the roll episode and count, the spin detector and
  count, the contact flag). The first tick after a rewind restores the snapshot taken before
  the rewind point and moves the saved odometers and roll total back by the difference.
  Unlocks already granted stay, and the terminal count is not restored, as in the original.
- [I] Not ported: the game-mode and event-type gates of Spin & Win, Flashback & Win and Back
  To Front (DRIG has no test drive mode; event types 3 and 4 are not identified) and Hard
  Charger's mode-object vtable +0x7c; game mode 5 is not identified (backlog row 388).

Interpretations that remain:

- [I] Road Block: the player belongs to a connected group of more than three cars in contact,
  counting contacts less than 2 s apart.
- [I] Odometers: the length of the 3D velocity each tick while the player races; the cool-down
  lap after the finish does not count. Per-car distance is keyed by the car's model stem.
- [I] You Again? and Sunday Drivers compare laps covered along the racing line.
- [I] Wins count in classified circuit races (the Race Day and career results flow), as First Win.
- [I] Gentleman Driver: a Race Day race is its own one-round event; a career event's rounds are
  recorded as they finish and decided when the event is paid. A Flashback undoes contact
  after the rewind point. Winning Streak needs at least two rounds and is decided at the same point.
- [I] Le Mans Rookie: the player is classified when the time-limited Le Mans race ends.
- [D]/[I] Back To Front: reverse gear at the finish (as 0x5D0EF0), or the car moving backwards
  across the line faster than 0.5 m/s.
