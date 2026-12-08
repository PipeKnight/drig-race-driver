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
| 0x5D0EF0 | `race_achievement_tick` | [D] Per race tick. Back To Front: the gear is reverse (gear index 9) when the player crosses the line in position 0, in event types other than 3 and 4. Hard Charger (index 0x24): a win whose grid slot is the last (`count − 1`) of more than 11 cars. Also indexes 0x2c, 0x32, 0x0c, 0x2e. |
| 0x5D5F00 | `race_finish_achievements` | [D] At the player's finish. Index 0x5b counts won races with no contact flag (`[race+0x154]`); a race with contact sets the event flag 0xd8 instead. Index 0x13 counts vehicles marked `count_towards_achievement`; 0x37 and 0x3f compare the venues and city tracks raced; also 0x18, 0x4a, 0x56, 0x57, 0x5c, 0x2a, 0x14. |
| 0x5C47B0 | `event_end_achievements` | [D] When an event ends. Gentleman Driver (index 0x23): the event was won and the event flag 0xd8 is clear; the flag is cleared for the next event. Also 0x45, 0x20, 0x48, 0x4b, 0x40, 0x49. |
| 0x5C3890 | `lap_record_check` | [D] A completed lap against its record; a world record unlocks 0x41 through 0x5B80E0. |
| 0x653B60 | `sell_car_achievement` | [D] A sale above the purchase price unlocks 0x35 (Power Seller, career). |
| 0x656100 | `add_money` | [D] The first purchase unlocks 0x19 through 0x5B7ED0 (First Wheels, career). |
| 0x709000 | `online_race_achievements` | [D] Online indexes 0x4f, 0x51, 0x4c, 0x4d. |
| 0x424650 | `total_damage_percent` | [D] The total damage percentage that `terminalDamageAchievement` is compared with (docs/MECHANICAL_DAMAGE.md). |

## Thresholds from the game configuration

[O] Read by 0x5B8230 from the shipped configuration (values only; the file stays local):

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

## DRIG mapping and interpretations

One mechanism per kind of condition, the same for every track, layout, car and discipline:
player telemetry each fixed tick, car-to-car contacts of the field, the standings at the
player's finish, and long-term progress saved in `achievements/progress.json` beside the
unlock files. Where the original's exact rule was not read, DRIG's rule is marked [I]:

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
