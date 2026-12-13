# Achievements in the original executable

Where GRID (2008, PC) decides its achievements, the thresholds it reads, and how DRIG's
race-side achievements (`crates/grid-app/src/achievements/race.rs`) map to them. Written for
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
| 0x5D0EF0 | `race_achievement_tick` | [D] Not a per-tick check: the race listener's finish callback (below, "When the checks run"). Back To Front: the gear is reverse (gear index 9) when the player crosses the line in position 0, in event types other than 3 and 4. Hard Charger (index 0x24): a win whose grid slot is the last (`count − 1`) of more than 11 cars. Also Flashback & Win 0x2c, Spin & Win 0x0c, Sunday Drivers 0x2e and 0x32 (rules below). |
| 0x5D4200 | `achievement_periodic_check` | [D] The manager's per-update check (vtable +0 slot 1): distance, airtime, Car Wreck, Speed Demon, the drift indexes, You Again?, Keep Rolling, the odometers, Road Block and others (rules below). |
| 0x5C4520 | `achievement_lap_completed` | [D] The race listener's lap callback (below). |
| 0x5D5F00 | `race_finish_achievements` | [D] At the player's finish; its argument is the finishing position (−1: not classified). Index 0x18 for any classified offline finish (New Kid on the Block [I]) and 0x4a for position 0 (First Win [I]). Index 0x5b counts won races with no contact flag (`[app+0x2190]+0x154`, the contact byte of the car monitor, which a Flashback restores); a race with contact sets the event flag 0xd8 instead. Index 0x13 counts vehicles marked `count_towards_achievement`; 0x37 and 0x3f compare the venues and city tracks raced; also 0x18, 0x4a, 0x56, 0x57, 0x5c, 0x2a, 0x14. |
| 0x5C47B0 | `event_end_achievements` | [D] When an event ends. Gentleman Driver (index 0x23): the event was won and the event flag 0xd8 is clear; the flag is cleared for the next event. Also 0x45, 0x20, 0x48, 0x4b, 0x40, 0x49. |
| 0x5C3890 | `lap_record_check` | [D] A completed lap against its record; a world record unlocks 0x41 through 0x5B80E0. |
| 0x653B60 | `sell_car_achievement` | [D] A sale above the purchase price unlocks 0x35 (Power Seller, career). |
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
| `lemansCircuitId` | 33 | not used: DRIG recognises the Le Mans race by its time limit |
| `recordBreaker` | 90 (s) | planned (Okatama lap) |
| `money` | 1400000 | planned (Filthy Rich, career) |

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

[I] The index-to-title mapping is semantic (the executable holds no name table); 0x32 (gated by
the mode object's vtable +0x98, `0x99A720() == 0` and online checks) is not identified. The
reader of `lemansCircuitId` (+0xe4) for Le Mans Rookie was not found in these three handlers.

## DRIG mapping and interpretations

One mechanism per kind of condition, the same for every track, layout, car and discipline:
player telemetry each fixed tick, car-to-car contacts of the field, the standings at the
player's finish, and long-term progress saved in `achievements/progress.json` beside the
unlock files. Where the original's exact rule was not read, DRIG's rule is marked [I]:

Differences from the recovered rules are listed in backlog row 368, with an unbuilt patch for
the spin detector, the more-than-11-cars gates and Sunday Drivers. Until it lands:

- [I] Spin & Win: the slip angle between the body's forward axis and its horizontal velocity,
  unwrapped while the car moves faster than 3 m/s, turns at least 340° (a full turn less a
  20° settling tolerance), then the player wins. A slide one way and back does not add up.
- [I] Airborne: more than 1.0 s with no wheel contact and no body contact (a car scraping a
  wall on its roof is not flying).
- [I] Road Block: the player belongs to a connected group of more than three cars in contact,
  counting contacts less than 2 s apart.
- [I] Car Wreck: total damage (0x424650) of at least 25 %, or terminal damage.
- [I] Keep Rolling: one roll is one episode upside down (body up axis below −0.5) after being
  upright (above 0.5); counted across races.
- [I] Odometers: the length of the 3D velocity each tick while the player races; the cool-down
  lap after the finish does not count. Per-car distance is keyed by the car's model stem.
- [I] Speed Demon: 200 mph in any player race (the catalogue's career wording is a
  proposal; the original reads `fastestSpeed` without a career check that was found).
- [I] You Again? and Sunday Drivers compare laps covered along the racing line (one lap or more).
- [I] Wins count in classified circuit races (the Race Day and career results flow), as First Win.
- [I] Gentleman Driver: a Race Day race is its own one-round event; a career event's rounds are
  recorded as they finish and decided when the event is paid. Contact is not undone by a
  Flashback. Winning Streak needs at least two rounds and is decided at the same point.
- [I] Le Mans Rookie: the player is classified when the time-limited Le Mans race ends.
- [D]/[I] Back To Front: reverse gear at the finish (as 0x5D0EF0), or the car moving backwards
  across the line faster than 0.5 m/s.
- [D] Hard Charger: the last slot of a grid of 12 or more cars, then a win (0x5D0EF0).
