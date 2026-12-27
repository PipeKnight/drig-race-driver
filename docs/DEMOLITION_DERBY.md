# Demolition Derby (F421)

Status: 2026-10-18, Claude Code. The career event `Western_states_D` (Michigan Demolition Derby, discipline `Stock_Car`) runs on the two Detroit stadium routes, 6 laps [D].

The port now runs a derby on both routes, headless, in the app and in the soak. It has the stock car and the original's two disqualification rules.

Cars of the two branches hit each other in the air over the crossing ramps, and the rules then disqualify the ones that land on their roofs (F1717, section 5).

Evidence (ignored, this worktree's `local/dd/` and `local/touge/decomp/` (`d1`–`d5`); Ghidra 12.1.4 headless, read-only, and Capstone 5.0.6 on `local/compatibility/grid-unpacked.exe`). Nothing installed; the original game was not started.

Tags: [V] observed, [D] data, [I] interpretation, AUTHORED port choice.

## 1. Data [D]

- **Routes:**
  - `tracks/usa/detroit/route_8`, `detroit_stad_L`, type demolition, 2.6 km;
  - `route_9`, `detroit_stad_s`, 2.4 km;
  - both are figure-of-eight laps through a stadium crossing.
- **Event `Western_states_D`:** route 9 (6 laps, grid 8+19, base result 25) and route 8 (6 laps, grid 7+19, base result 30).
- **Car:** `stk` (discipline `Stock_Car`).
- **`gameconfig/demolition_derby.xml`:** `flippedCountdown 5.0`, `flippedVelocityThreshold 1.0`, `wrongWayThreshold 50.0`, `warningThreshold 0.5`.
- **`ai/ai_driver_config.xml` section `single_demolition_race`:**
  - `laDistMin`/`laDistMax` 15;
  - `thBrakeLineHoldTime` 1.5;
  - `raGenerateRandomOffsets` true;
  - `rtRetirementSpeed` −1;
  - `rtRemoveFromTrack` false;
  - `avOncomingTraffic` true;
  - `avFigureOfEightTrack` true;
  - `avAvoidAlongside` false;
  - `maxObservableVehicles` 8, `maxObservableVehiclesRear` 0, `maxObservableViewDistance` 3000;
  - tests brake_for_vehicle, retire and visibility_loss off: a rival neither brakes for the car
    ahead nor retires by itself (row 584, AI_OVERTAKING_RESEARCH.md §3);
  - `waEndSpeed1/2` and `waOffsetMergeFactor1/2` have no reader: the exe does not hold these names.
- **Strings:** `osd_demolition_dis` "You will be disqualified!", `net_race_results_disqualified` "Disqualified".

## 2. The original [V unless marked]

- **Derby manager.** 0x668820 (vtable 0xCE9D74) at race +0x23E8 holds its settings at +0x20.
  - Constructor 0x630BC0; reader 0x630C30.
  - Keys and defaults: `flippedCountdown` 5.0, `flippedThreshold` 1.0, `wrongWayThreshold` 1.0, `warningThreshold` 0.5, `notMovingTreshold` 10.0, `notMovingCountdown` 10.0 (constants 0xCB093C, 0xCAF888, 0xCAF88C, 0xCAFA58).
  - The shipped file's `flippedVelocityThreshold` is not a key the reader reads, so `flippedThreshold` stays at its default (also 1.0).
- **Per-car update.** The manager update 0x64DFF0 calls 0x630CF0 for each car record.
  - At or above `notMovingTreshold` mph (0xA7DDB0), the car's countdown (+0x24) restarts at `notMovingCountdown`.
  - Below it, the countdown runs down. When it falls below zero and the car is AI (+0x6C ≠ 0), the car is disqualified with 0x9E64E0(6, 0).
  - The record reset 0x64E030 sets the countdown to 9999, so a car still waiting on the grid is never disqualified.
- **0x9E64E0(status, arg).** Sets the handling status +0x444 (from 7) to one of 3–7 and stores the argument at +0x448, behind the gate +0x214, +0x442 and 0xA14E40. Status ≠ 7 disables the controls at the next synchronisation (WHEEL_DETACHMENT.md).
- **Flipped player.** The local player's auto-reset trigger 0x60D590 (still and tilted for 2 s, RESET_AND_RESPAWN_RESEARCH.md §3.1) calls 0x9E64E0(6, 0) instead of a reset when vehicle +0x2E5C is 2 [I: the derby mode].
- **Not found.** No reader of the derby settings' flipped, wrong-way and warning fields (+0x28…+0x34) was found, and no code reference to `osd_demolition_dis`. F1338 rechecked the manager's other users: race +0x23E8 is read by 0x4F1520, 0x5ED7F0 (per car 0x653070), 0x604320, 0x669700 (the record reset 0x64E030), 0x4EFE40, 0x65B2C0 and 0x654190, and written by 0x644740 and 0x6791F0; none of them reads +0x28…+0x34.
- **0x64E130 is not a race end** (F1338). Its only caller is the achievement routine 0x5D4200 (at 0x5D4810). It returns false when fewer than 8 cars are in the race, and for each car: `out` = 0x99A720(vehicle+0xCDF0) (handling status +0x444 ≠ 7); a human (+0x6C = 0) who is out → false; an AI (+0x6C = 1) still running → false; an AI with +0x2E64 = 1 [I: finished] → false. So it is "the player is the last car running in a field of 8 or more". 0x5D4200 then awards id 0x30 [I: Last Man Standing] when the race flag +0xF0 is set and (race+0x234C→+0x80 ≠ 3 or +0x7D is set). Port: the achievement check in `achievements/race.rs` (ACHIEVEMENTS.md).
- **Results route [D flow].** `c_post_results_screen_discipline_decision` sends `demolition_derby` to `c_post_post_race_results_generic`. The node `c_post_post_race_results_destruction_derby` (state `post_race_results_dd`) exists, but no link reaches it [I: unused]. So the generic results layout the port shows is the original's.

## 3. Port

### Rules (`grid_tools`)

- `demolition::Settings::load`, with the reader's keys and defaults.
- `demolition::NotMoving`: the countdown as in 0x630CF0, f32.
- `Runtime::disqualify` / `disqualified`: handling status 6, argument byte 0. The gate's conditions are not modelled [I].
- The handling validator now accepts status 6 alongside 3 and 4. No existing race reaches it.
- `race::Out::Disqualified`.
- `PlayerReset::demolition`: the trigger disqualifies instead of placing.
- `route::{DETROIT_STADIUM, DETROIT_STADIUM_SHORT}`.

### Headless and soak

- `grid-opponent-race --demolition`: every car is AI, so the not-moving rule applies to all. AI data comes from the `single_demolition_race` section. Each disqualification logs position and AI behaviour.
- `grid-soak quick --seeds 33..36`: 12, 12, 6 and 12 stock cars on routes 8/9/8/9, outside the default set.

### App

- `discipline = demolition_derby` (laps and opponents), via `settings/demolition-derby.ini` and `launchers/Play GRID Demolition Derby.cmd`.
- The AI uses the `single_demolition_race` section.
- `demolition_event` applies the not-moving rule to the AI cars. A disqualified car stays on track with its controls off (`rtRemoveFromTrack` false [D]).
- The flipped player is disqualified and goes to the results; disqualified cars read "Disqualified".
- The app applies AI disqualifications due on that same fixed tick before it
  closes the remaining field. Results and replay then see one classification.
  Restart clears the disqualifications and the stopped-car timers.
- Early exit: neither stadium has a `world_record`. The app and headless
  runner use the selected `Demolition_D` timing pool (`base_result_list`:
  30 seconds on route 8, 25 on route 9). These are estimates for unfinished
  opponents, not player lap records. If no positive timing base exists,
  standings use the existing speed estimate instead of treating the missing
  record sentinel as unsigned microseconds.

### Also in this change

Pro Touge now uses the `pro_touge` AI section [D] (headless `grid-opponent-race` and `grid-pro-touge`, app). Route 1 with that section: car 0 5:12.064 (2:38.672 + 2:33.392), car 1 5:13.952; no contact.

## 4. Results [V]

- **Solo stock car**, route 8 (`--cars stk`, no DF01): 2 laps, 1:33.104. One timed lap (45.809 s), as for the Lacetti: the stadium grid stands past the line.
- **12 stock cars, 6 laps**, DF01 and the characteristics (`local/dd/runs/`):

| Route | AI section | Disqualified | Last disqualification | Car-contact records | Finishers |
|---|---|---|---|---|---|
| 8 | default | 12 | tick 9008 | 49,099 | none |
| 8 | `single_demolition_race` | 12 | tick 7594 | 76,939 | none |
| 9 | default | 11 | — | 138,790 | car 10, 4:02.368 |
| 9 | `single_demolition_race` | 12 | — | 162,083 | none |

  With the derby section on route 8, 11 of the 12 stopped cars stood within 17 m of (790, 174, 570), the stadium crossing; the twelfth stopped at (810, 174, 613). They were mostly in `RecoverTbone`, `Avoid` or `Recovery` behaviour, upright (up y 1.00).
- **Derby soak** seeds 33..36: 4/4 pass (5,000 ticks; up to 16 prop breaks and 232 world bodies).
- **Asset test** `player_reset::tests::a_flipped_derby_car_is_disqualified_not_reset`: the stock car flipped on the route-8 grid is disqualified (not placed), stays on its roof, and its controls are disabled on the next tick.
- **Race Day window, route 8** (F1615): 12 stock cars,
  six laps, back slot, AI-driven player. After a rollover the reset trigger,
  disqualification, complete classification and Results all occurred at
  tick 1657. The player was 12th, `Disqualified (0)`. Results Restart was
  still at tick 1657. The next start released the field; retiring immediately
  gave `Retired (0)` and Continue returned to Main. The same AI seed
  (`0x5eed`) with a different grid hold (GO 544 rather than 539) produced
  a six-lap finish instead. This is a captured case, not a guaranteed flip.
- **App,** windowed, route 8, autopilot player and 11 AI stock cars (`local/dd/app/dd-r8.log`):
  - the derby settings load (`wrongWayThreshold` 50 from the file);
  - the AI cars are disqualified as they stop (all 11 by tick 8772);
  - the player drives on.

## 5. Open

- ~~**AI at the crossing.**~~ Ported in F476: the avoid behaviour locates the obstacle's predicted position on the track view's 32-link window (0x798C00), and with `avFigureOfEightTrack` on the first window link whose gate lines bracket it (0x78DCD0), instead of the nearest point of the whole racing line, which at the stadium crossing picked the other branch. `avOncomingTraffic` has no reader in the AI (F421 research). Route 8, 12 stock cars, 6 laps, DF01 and characteristics, window lookup alone: 6 finishers (winner car 2, 3:38.832; 5 disqualified, 1 wrecked) instead of 12 disqualified; route 9: 6 finishers plus car 11 at the tick limit, 4 disqualified, 1 wrecked (was 12 disqualified). With the F476 brake-line ratio as well (the pushed state): route 8 2 finishers (car 6, 3:58.512), 6 disqualified, 4 wrecked; route 9 5 finishers (car 7, 2:55.216), 5 disqualified, 2 wrecked. The outcome is chaotic in the contacts; the counts are evidence of the crossing fix, not a stable figure. Evidence: main checkout `local/driving/derby-avoid-20261019/`. Later AI fixes raised the finishers to 69–74 of 96 cars over 8 races; 9 of 589 ramp jumps end on the roof, each after a mid-air hit (F1717).
- **Settings without a reader.** The flipped countdown, wrong way and warning fields and the "You will be disqualified!" warning; their readers are not found.
- ~~**Results.**~~ Closed in F1338: the original routes the derby to the generic results (§2), and 0x64E130 is the Last Man Standing check, now ported with its 8-car minimum.
- **Stadium laps.** The earlier solo distance measurement above is not a
  Race Day lap count. Two-car Race Day, player in the back slot: on route 8
  GO / first start / first finish were ticks 538 / 672 / 2775, on route 9
  538 / 668 / 2360. The grid run-up took 2.116 and 2.063 s respectively.
  Each first timed lap ended the event and added one saved lap. Neither run
  supports changing closed-course timing. Other starts and crossing pileups
  are separate questions.
