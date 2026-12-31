# Point-to-point routes: Haruna touge and the Yokohama freestyle arenas (F407)

Status: 2026-10-18, Claude Code. Follow-up of F399 ([TRACK_READERS.md](TRACK_READERS.md)
§5). Haruna's touge roads now load and drive from start to finish, solo and
two-car, headless and in the app. The four Yokohama freestyle arenas load and
run a time-limited Freestyle drift in the app. Every circuit is unchanged: 78 of
the 92 survey routes give byte-identical output; the other 14 failed to load
before.

Evidence (ignored, this worktree's `local/p2p/`):
- `progress/`: decoded progress files;
- `decomp/d1..d10`: Ghidra 12.1.4 headless, read-only, on the drift-ai project copy of `local/compatibility/grid-unpacked.exe`;
- `scan-23ec.txt`: Capstone 5.0.6 scan;
- `runs/`, `survey-after/`, `soak-haruna/`, `app/`.

Nothing was installed, and the original game was not started.

Tags: [V] observed (files, static analysis, runs); [I] interpretation;
AUTHORED: a port choice with no original counterpart found.

## 1. Data [V]

### Progress files

`progress_track.xml` has `track type="point_to_point"` on all ten Haruna routes and on Yokohama routes 4–6.

**Haruna.** Each route covers the whole mountain road (8.8–9.3 km) with two progress routes:
- `forwards`: `start`, two `time` splits, then one `finish` (two on route 0);
- `reverse`: the same gates with start and finish swapped.

Example, route 1: forwards start at gate 83, splits at 139 and 202, finish at 231; reverse start at 231, finish at 83. The last progress point lies exactly at `total_distance` (the end of the road).

**Yokohama arenas.** Routes 3–6 have placeholder progress with 3 gates. Route 3 is a `circuit` with a `start` split; on routes 4 and 6 the finish is gate 0 and the start is gate 2. Milan route 3 has a `speed` split.

### AI files

On Haruna, `ai_track.xml` and `ai_vehicle_track.xml` each hold two tracks, `default` and `reverse`:
- `default`: 450 gates, 449 links;
- `reverse`: 445 gates, 444 links.

Both are open chains, not loops. The vehicle tracks list only the classes `streetgt`, `promuscle`, `muscle` and `clubgt`. The track's own brake data includes lines with min, max and drift speed all 0.

The arenas' AI files have no racing line ("AI waypoint absent").

### Grids

`grids.pssg` names a group `grid_start_standing_subroute_<N>_<id>` per direction, with the slots `slot_00_<id>` and `slot_01_<id>` (two cars). The drift intro group `grid_drift_intro_*` holds `slot_00_dft` and `slot_01_dft`. Exceptions:
- route 0 has only subroute 0;
- route 9's subroute-0 slots are RENDERNODE elements, not NODE; the reader accepts them since F520 ([CAREER_LOCATIONS.md](CAREER_LOCATIONS.md) §3.3), so both directions drive.

Forward grids stand 3.6 m past their start gate; reverse grids stand 9.3 m behind it. The arenas use plain `slot_00`..`slot_11`.

## 2. The original's selection [V unless marked]

- **Subroute.** At a race (re)start, 0x65B2C0:
  - selects `subroute_0` (string 0xCEA054) through 0x936B50;
  - then, unless `[race+0x23EC]+8 == 2`, selects `subroute_%d` (0xCEA048), with 1 when `[race+0x23EC]+4` is 1 or 2, else 0.
- **Grid groups.** 0x916BF0 parses a grid group's name: a start-type table, then `atoi` of the text after `subroute_` (0xD0E998) into +0x34.
- **Progress direction.** 0x915DE0 reads a progress route's `direction`: +0x19 is set unless it is `reverse` (0xCB00F8).
- **Touge state.** `[race+0x23EC]` is a 0xF0-byte object (vtable 0xCEA328, constructor 0x668930: `+4 = 0`, `+8 = 2`, two 0x50-byte records).
  - Its setter 0x631080 `set_state(s)` writes `+8 = s`. For `s == 1` it seeds the generator and sets `+4 = 3 - (rand(0..10) > 5)`, so 2 or 3; otherwise `+4 = 0`.
  - The race setup jump table at 0x5F86FE, indexed by format − 2, calls:
    - `set_state(0)` for format 5 (`pro_touge`);
    - `set_state(1)` for format 6 (`midnight_touge`);
    - `set_state(2)` (off) from 0x5ECE20.
- **Meaning of `+4`.** `+4` in {2, 3} selects the Haruna drift intro and results scenes (`haruna_drift_intro_reveal`, `drift_results_intro_haruna`, 0x5A2840/0x5A2978). With the subroute rule above:
  - a midnight touge runs in a random direction (2 → reverse, 3 → forwards) [I];
  - a pro touge starts forwards.
- **Freestyle.** For format 4 (`drift_freestyle`), case 0x5F8705 sets byte `[race+0x23E4]+0x1D0 = 1`; 0x5F84E0 clears it for every event.
  - The 0x23E4 object is the drift manager: 0x668720 constructs its settings at +8 with 0x6683D0, the drift-settings constructor with the rating table 500…10000.
  - So the byte is settings +0x1C8, `ignore_progress`. DISCIPLINES.md had this as [I]; it is now [V].
- **Brake data.** 0x792C80 takes the class brake data, or the brake line's own data at +0x10 when the class is absent. It does not treat zero speeds specially.
- **Pro round writer [D].** `StateEndRace::enter` reaches the Touge state through
  `game+0x4C` → `+0x10`, then calls `0x63C6D0` at `0x58EA00` for state kind 0.
  That advances round index `+4` from 0 to 1, or from a nonzero index to 4
  (after the second round), clearing the open penalty windows. When
  `StatePostRaceExit` sees index 1 and the state is eligible, it emits
  `next_leg`. `StateRestartLeg` (`0x59B040`) posts the reset message with byte
  1, so `0x65B2C0` preserves the round and penalties and selects subroute 1.
  `StateRestartRace` (`0x59B1B0`) posts byte 0; `0x65B2C0` runs `0x63C710`
  before grid selection, clearing both runs' penalty counters and resetting
  the Pro round index to 0.

## 3. Port

### Reader and lap timing

- `grid_formats::progress`:
  - `TrackKind::{Circuit, PointToPoint}`;
  - `Route::reverse`;
  - split kinds `Start` and `Speed`;
  - an open road's points may reach `total_distance`.
- `grid_world::lap_timing::Course::open`: gate 0 is the start and the last gate the finish; nothing wraps, and the finish faces away from the gate before it.
  - `State::advance` uses a separate path for open courses, so circuit timing is untouched.
  - AUTHORED: without a race start (free practice) a car that starts past gate 0 (Haruna's forward grids) starts its lap record on its first forward movement. In a race the lap record counts from GO, as the race times do (`State::release`; [RACE_RULES_RESEARCH.md](RACE_RULES_RESEARCH.md) "The first lap's clock").
- `grid_tools::route::Route::with_subroute(0|1)` and `ai_track()` (`default`/`reverse` [I]); `HARUNA` = route 1 (`haruna_ill_mid_bot`, 5.86 km).
- `lap_progress::load_route` builds the subroute's run (`run`):
  - the start becomes gate 0 and the first finish in the run's direction the last gate. Where a run has several (route 0) this is the original's rule [D]: 0x9148F0 raises one event for each crossed split and 0x913BE0 handles it by kind. The first start crossed starts the timer (0x90D6A0, only once) and any finish crossed after that counts the lap (0x912170). The original measures the run's length over the last start and the last finish of the file (0x912E70), so on route 0 its progress fraction runs over gates 4 to 238 while the run ends at 90; the port measures it over the run. AUTHORED: of route 0's two `reverse` starts (gates 238 and 90) the run begins at 90, so both directions are the same road; the original has no grid for that one (EVENT_MENU.md "Custom Race");
  - gates and points are put in travel order and measured from the start;
  - time splits become sectors.
  - Route 1: 149 gates, 5859.21 m, sectors at 56/119 (forwards) and 29/92 (reverse).

### AI and grid

- `ai_driver::Line`:
  - open chains (n − 1 links, a single head);
  - the track view never leaves the links, and a look-ahead past the last gate finds none: the target point, limits and curvature stay, the heading error is 0 and the stop test fires (0x788410, 0x798E90, F1716);
  - projection never uses a closing segment.
- `AiData::load_route` / `load_named`, `Line::load_route`; `ai::track_named`, `class_brake_lines_on`, `class_names_on`.
- AUTHORED brake fallback: when the car's class is absent and the route's own brake data has a zero-speed line, the route's first class is used (Haruna: `streetgt`). Without it the uphill touring car braked to a stop at such a line. With `GRID_AI_CLASS=streetgt` the same run took 143.641 s, the same as the fallback. The survey outputs are unchanged. 44 of the 92 routes have lines with zero speeds, so other cars meet the condition too: the stock car, which no route lists, and the civilian cars of a downhill Midnight Touge, whose AI track is the uphill one (row 1024).
- AUTHORED: a car on the nearest class's brake lines (`load_route_nearest`, Custom Race only) also lifts the throttle for the bend at full lock (`ai_driver::corner_lifts`). The original lifts it only above the line's target, and `streetgt`'s targets are too fast for a race 911: uphill it accelerated at full lock and ran up to 8.9 m wide.
- `grid::read_slot(tree, slot, subroute)`: the slot itself when it exists (every circuit), else `slot_NN_<id>` of subroute N's standing group.

### Race, inspector bounds and app

- `race::Standings::new_run`: one run, with the target being the line distance from the start to the finish gate.
- Inspector bounds: `MAX_STATIC_SHAPES` 4096. The packed world, vehicle world and wheel contacts allowed 512 static shapes; Haruna has 532 road chunks. RUNTIME_LIMITS_AUDIT records the original's pools as 11,500 geoms and 10,000 fixed objects.
- Breakables whose pieces the port cannot break are kept static (unported) instead of failing the route. These are pieces with several shapes, static, sphericalised or fixed-mass pieces, and spheres; Haruna has them.
- grid-opponent-race: `--subroute`, the subroute's AI track (`GRID_AI_CLASS` too), run standings with one run, `GRID_TRACE_LAPS=1`.
- grid-app:
  - `[game] subroute` / `--subroute`;
  - a point-to-point race is one run;
  - run standings, AI data and reset line from the subroute;
  - Race Day passes `midnight_touge` separately from `pro_touge`. Both use
    the selected pool for the unfinished rival's estimate and the matching
    AI configuration. Only Pro prepares a second run and assigns penalties.
    Midnight uses player slot 0, the single-run HUD and a two-driver field
    table. The hosted intro selects the track's Midnight opening where
    available, then hands off to the same start lights.
  - The Random menu choice uses the state threshold in §2 with the menu
    seed and an upper-exclusive draw [I]. It writes the actual subroute
    into the race profile only. The saved menu preference stays Random;
    explicit Downhill/Uphill still select 0/1 and show their own records.
  - entity draws without a diffuse binding (Haruna `flag_a_01`, 4 draws) are omitted on non-default routes; Donington stays strict.

### Freestyle (arenas)

- `discipline = drift_freestyle` (no opponents) and `[drive] time_limit` (default 90 s [D career]).
- `Route::ignoring_progress`: no lap timing (`drive_lap_timing enabled=false reason=progress-ignored`) and no reset line where the route has no AI line.
- `drift::Settings::ignore_progress` set [V].
- `time_trial::State::with_time_limit`: the event finishes at the limit, then banks and shows the drift post-race screens like a Drift GP.

## 4. Results [V]

Measured before rebasing onto F406 (99a63a2, the collision floor lift), except where marked "after F406" (`runs-f407/`).

### Solo AI

`grid-opponent-race --route tracks/japan/haruna/route_N [--subroute S] ROOT CD01 BP01 1 40000 ai`; `runs/haruna*-s*.txt`. Each run: 1 valid run of 1 (seconds). After F406, route 1: 151.751 / 143.641 s.

| Route | Forwards (subroute 0) | Reverse (subroute 1) |
|---|---|---|
| 0 | 98.42 | no reverse grid |
| 1 | 151.80 | 143.64 |
| 2 | 151.36 | 143.30 |
| 3 | 189.57 | 186.00 |
| 4 | 189.65 | 183.22 |
| 5 | 91.75 | 87.93 |
| 6 | 91.94 | 89.43 |
| 7 | 60.66 | 57.20 |
| 8 | 60.72 | 57.63 |
| 9 | no forward slots | 233.47 |

### Two cars (DF01 and the characteristics)

After F406 all four races classify both cars:

| Route | Forwards | Reverse |
|---|---|---|
| 1 | 2:32.272, +1.696 | 2:28.320, +10.080 |
| 4 | 3:05.232, +2.112 | 2:59.856, +8.864 |

The career's touge and drift layouts (F1370; Skyline and Viper, CD01/BP01/DF01 and the characteristics, `local/r182-haruna/`). Both cars classify in every run; car contacts 0 except route 0 (44) and route 7 forwards (133):

| Route | Forwards | Reverse |
|---|---|---|
| 0 | 1:25.472, +1.952 | no reverse grid |
| 5 | 1:20.864, +2.512 | 1:22.560, +4.784 |
| 6 | 1:21.696, +1.808 | 1:22.272, +4.496 |
| 7 | 0:58.672, +2.032 | 0:55.488, +2.608 |

Routes 5, 6 and 7 join `route::HARUNA_RACED` (the touge layouts; since F2122 also Race Day's 2, 3 and 8, for the career events with extra content), and all four join `series::SURVEYED_ROUTES` (the drift layouts; route 0 runs forwards only).

Before F406, route 1 forwards ended with car 1 stopped after its first sector at (875.9, −803.4) and classified DNF at the tick limit. Both cars' runs had started (`Started` 0.16 s).

Cars that finish drive on past the end of the road; terminal damage there happens after their finish.

### App

- Windowed race (`GRID_AUTOPILOT=1 --route tracks/japan/haruna/route_1 --drive --time-trial-laps 1 --opponents 1 --drive-ticks 12000`; CD01/BP01/DF01 and the characteristics; `app/haruna1-race.log`):
  - lap timing 149 gates, 4 required;
  - 5 s countdown; start 5.168 s; sectors 54.523 / 67.790 / 31.428;
  - run valid 2:33.741;
  - classified: AI 1 2:32.544, player +1.357.
- Static start render (`app/haruna1-start.png`): the mountain road with concrete barriers and armco. The preview car sits low in the road, because the preview uses the marker height ("horizontal preview only").
- Freestyle, Yokohama route 3 (`app/freestyle3*.log`, 20 s limit, BMW): lap timing off, 2.0 s countdown, finish at the limit (tick 1438), banked, post-race stats. Routes 4, 5 and 6 load and run the same flow (5 s limit).
- **Not verified:** a non-zero freestyle score in the app. The scripted constant inputs ran into the arena barriers below drift speed. The scorer's ignore-progress path is unit-tested (`drift::tests::a_drift_without_race_progress_scores_only_when_progress_is_ignored`).

### Soak and survey

- `grid-soak quick --seeds 29..32` (Haruna, 1/2/1/2 cars): 3/4 pass.
  - Seed 29, solo chaos driver: the car left the road over an edge with no boundary wall and fell (no contacts), ending 50 m below the road at tick 1423.
  - The original ships `route_N/resetlines.cqtc` (Haruna routes 0–9 only). Every triangle is a final boundary (FBND): a car whose body origin crosses one is disqualified, in either direction (F806, RESET_AND_RESPAWN_RESEARCH §10). The port reads it since F806.
  - Seeds 29..32 stay outside the default set.
- Survey (`survey-after/`): 78 of 92 routes byte-identical to F399's. The 14 that differ are Haruna 0–9, Yokohama 3–6 and Milan 3 (which now laps, 101.93 / 99.60 s); all failed before.

## 5. Launchers and tests

### Launchers

- `launchers/Play GRID Touge Haruna.cmd` (`settings/touge-haruna.ini`): route 1 downhill, one AI opponent, one run.
- `launchers/Play GRID Drift Freestyle.cmd` (`settings/drift-freestyle.ini`): arena route 3, 90 s, BMW.

### Tests

- `lap_timing`:
  - `an_open_run_starts_at_gate_zero_and_ends_at_the_last_gate`;
  - `a_car_starting_past_the_start_gate_starts_on_its_first_move`;
  - `an_open_run_missing_its_sector_gate_is_not_finished`.
- `time_trial::time_limit_tests`.
- `drift::tests::a_drift_without_race_progress_scores_only_when_progress_is_ignored`.
- `route::tests::haruna_runs_both_ways_from_their_own_grids`: progress, open AI lines, two-car grids, and that the reverse run starts where the forward run ends.
- The soak seed test.

## 6. Open

- Midnight Touge: verify the direction draw against live starts.
- `resetlines.cqtc` is read since F806: crossing a final boundary disqualifies the car. The original has no other below-world reset; a car that falls where no boundary exists keeps falling.
- The app race and freestyle runs were measured before F406 and not rerun.
- Freestyle HUD and timer display, and a scored arena run in the app; the arenas have no player auto-reset (no AI line).

## 7. Pro Touge (F412)

Two runs against one AI car with collision penalties and a result by total time.

### Original [V unless marked]

Static analysis, read-only (Ghidra 12.1.4 headless, Capstone 5.0.6); evidence in this worktree's `local/touge/decomp/`.

- **Settings.** `gameconfig/touge.xml` (`TougeSettings`) is read by 0x630FD0 into the touge state at +0xB0:
  - `minorPenaltyTimePenalty` +0xB8 (2.0);
  - `majorPenaltyTimePenalty` +0xBC (10.0);
  - `ignoreCollisionTime` +0xC0 (2.0);
  - `alongsideLengthOffset` +0xC4 (0.05);
  - `alongsideThresholdTweakMax` +0xC8 (0.2).
- **Car records.** The touge state holds two 0x50-byte car records:
  - +0: the car;
  - +0x31: the car's applied-damage byte;
  - +0x38: a double, the penalty window;
  - +0x40: penalty pending;
  - +0x41: major;
  - +0x44: the other car's record;
  - +0x48: the touge state;
  - minor/major counters at +0x1C/+0x20 + 12 × run.
- **Contacts.** A per-car listener 0x644520 copies the car's +0xBA5 into record +0x31. +0xBA5 is the byte the impact handler 0x9EF360 stores from the damage dispatcher 0x9E6660 (BODY_IMPACT_HANDLER.md). The listener then runs 0x6441B0 when the contact is with the other touge car.
  - Past the alongside geometry gate (0x63C940 on both cars, using `alongsideLengthOffset` and `alongsideThresholdTweakMax`), the contact is major (0x631240) when either record's +0x31 is set, else minor (0x631210).
- **Alongside gate (F1338, 2026-12-10).** 0x63C940(car) returns the car's position, its forward axis flattened to the ground plane and normalised, and a cosine `t`. The extents come from 0x9B8750: front (+0xED6C), rear (+0xED88) and half width `c` (+0xED70).
  - `L = front − rear` (the body length);
  - `m = min(alongsideLengthOffset, alongsideThresholdTweakMax × L)`;
  - `h = (L − m) / 2`;
  - `t = c / sqrt(h² + c²)`: the cosine of the angle from the car's axis to its corner, shortened by `m`.

  0x6441B0 (this = the record of car A, the car whose listener fired):
  - `thr = 1 − (t_A + t_B) / 2`;
  - `d = normalize(pos_B − pos_A)`, `d_A = d·fwd_A`, `d_B = d·fwd_B`;
  - when `(|d_A| + |d_B|) / 2 > thr` the contact is nose-to-tail and penalised: car A when `d_A > 0` (B is ahead of A, so A drove into it), else car B;
  - otherwise (side by side) no penalty.

  Both cars' listeners run on a mutual contact, so a head-on contact (each ahead of the other along its own axis) can penalise both. Example: L 4.4 m, c 0.9 m gives `m` 0.05, `h` 2.175, `t` 0.382 and `thr` 0.618.
- **Rounds.** The pre-race decision 0x57AC40 (StateIngameTougeRoundDecisionMaker, vtable 0xCD881C slot 7) checks Midnight's state kind first (0x4CACE0), then the Touge discipline and round index 0 (0x4D9A50). The latter accepts discipline 0xF (Pro) or 0xA (Midnight), separate from competition formats 5/6 (0x4C8A20, 0x4C8750). Career and Race Day both route round 1 through `race_intro_drift`, and round 2 straight to the camera decision after the no-intro overlay and frame delay.
- **Offline Pro results [D].** Each run has a leg board. Round 1 Continue reaches race finish preparation, which can select the reverse leg. Round 2 Continue checks retirement (`0x57EA40`). Eligible results go through `touge_round_2_results_sequence` to finish preparation. Retirement goes directly there. The declared overall table has no incoming link from the normal offline flow.
  - `0x4CAAB0` reads the adjusted leg time via `0x6311D0`. `0x541990` truncates each time to hundredths before subtracting the winner's time. The separate penalty column (`0x51CE80`, `0x4CAA30`) shows `--:--:--` when the penalty is zero, including on a DNF row.
  - The two counters start at the adjusted first-leg times. After 1.6 s they count for 5 s to the totals. `0x4CAB40` adds the independently truncated leg times. The lower total wins. Continue ends the count, then a second press exits with a 0.5 s fade instead of the natural 1 s fade.
- **Midnight's start place [D, V].** The Race Options show Grid Position for a Midnight Touge too, but the choice does nothing: 0x5D7630 sends format 6 to 0x5B6050 before it reads the option, and that puts the human in slot 0. Three recorded starts with Back on Takumi, Akina and City Run (`route_3`, `route_6`, `route_1`, down the hill) stand in the lane of slot 0 (right, left, left); slot 1 is 5 m beside it. The port does not show the row and starts in slot 0 ([F2138](../log/F2138.md)).
- **Unfinished opponent [D].** `0x644180` visits both drivers. For an incomplete lap `0x63C830` calls the estimator with the rival's elapsed time and fraction, no previous lap and no clamp flag. `0x90E870` updates the lap record while the entry is Racing; an earlier DNF can therefore have less elapsed time than the player's finish. The separate tracker (`0x90D850`) measures signed distance from the active subroute's start split, including points before the grid. Clamp only the resulting fraction to [0,1]. The trimmed reset line starts beyond the split and can give a stationary rival a false positive distance.
  - Above fraction 0.0001 the projection uses elapsed time divided by the fraction. At the grid the free-race estimator (`0x646A90`, `0x680CE0`) uses the pool's `base_result_list` and difficulty variance. The four installed legal layouts 2, 4, 5 and 7 supply bases of 125, 146, 76 and 49 seconds. The cinematic duration is independent of the DNF shown on the board. A matched reference time for a wrecked rival is still open.
- **Grid.** 0x6333C0 sets `reverse = 1` when state+8 ≠ 2 (Touge enabled) and the round index is 1 or 2, sets car+0x2E54, calls 0x407680 and `select_race_grid_group` 0x914560(type, reverse), then places the cars with 0x5D7630. Pro uses standing groups 0 and 1 in the two runs:
  - 0x5D7630 switches on the mode (settings+0x50) before considering the event format. In the format-indexed branch Pro (format 5) calls 0x5B60B0, which sets car+0x2E4C (the grid slot) to the car's index in both runs (F1349). The career (mode 0) takes this branch, and its field has the player at index 0: every career field builder (0x673F20, 0x674020, 0x66D1C0) ends with 0x649E90, which swaps the player's entry with entry 0, and 0x603420 makes car i from entry i. The player therefore has slot 0 in both runs of a career Pro Touge. Race Day (mode 5) calls 0x5B60F0 for Pro, using setup+0x58. The visible Grid Position control in `f_m_event_options` defaults to index 3 (Random); its `grid_position_index` setter 0x507F10 maps the option and calls 0x4CF000 to write that same field. On the in-place restart-leg path, `0x6333C0` passes the existing race seed at `+0x241C` to `0x5D7630`, which reseeds the grid's local generator before `0x5B60F0` draws the slot. With option and field size unchanged this predicts the same slot number for Random in both rounds; the effective option and slot still need a native window check. Midnight (format 6) calls 0x5B6050: the human in slot 0, cars with +0x6C == 4 in no slot, the others from slot 1. In the format-indexed branch the drift formats 3 and 4 put human cars in slot 0 and the others in none.
  - car+0x2E54 (`reverse`, so the subroute index 0 or 1) is read by 0x915100 (`tracker_update`), which passes it to 0x912670 (`vehicle_tracker_route`) to pick the tracker's route, not by the grid placement.
  - The start order changes through the grid data instead. Every Haruna route with a reverse run has one standing-start group per subroute (`grid_start_standing_subroute_<N>_<id>`, two slots each). Measured from `grids.pssg` along each slot's own axis: on routes 2, 4, 5 and 7, slot_00 starts about 14 m from slot_01 on one side in subroute 0 and about 13 m on the other side in subroute 1, so the leader of run 1 starts behind in run 2; on routes 1, 3, 6, 8 and 9 the two slots stand side by side (5 m apart, under 0.11 m along) in both subroutes, each slot on the same side of its local frame.
   - The round index writer is `0x63C6D0` (§2).
  - 0x631210: when no window is open, the window becomes `ignoreCollisionTime` and a minor penalty is pending.
  - 0x631240: the same with major, and it also upgrades a pending minor penalty in an open window.
- **Counting.** Each tick in a pro touge (state +8 == 0), 0x64E1E0 counts the window down. When it falls below zero, a pending penalty is counted once in the current run's minor or major counter, provided the car has not finished (+0x2E64 [I]). The minor/major HUD calls 0x6B3500/0x6B3630 show the seconds (`osd_minor`/`osd_major`).
- **Penalty time.** A run's penalty time is `minor × 2.0 + major × 10.0` (0x63C830, called for both cars by 0x644180).
- **Strings [D].** `touge_round_one_results_table_title` "Round 1", `touge_round_two_results_table_title` "Round 2", `touge_race_results_table_title` "Total Times", `post_race_stats_touge_round_1_info`/`_2_info` "Run 1/2"/"Run 2/2", `post_race_stats_touge_penalty_time` "Penalty Total: [AMOUNT]", `post_race_stats_touge_time_difference_title`.

### Recording of the original [O]

23 December 2026, research copy, Race Day, Pro Touge, Mount Haruna Foothills (`route_7`), Toyota Supra, one full event and most of a second one. A read-only sampler logged the Touge state and both race entries; the pictures were taken at 6 per second ([F1728](../log/F1728.md); private evidence `local/driving/touge-20261223/`).

- **Clock.** Both entry clocks start at the same instant, with the cars at rest; the cars have moved 0.15 m about 0.17 to 0.20 s later. The run time is the clock at the line, so it counts from GO. It is written to record +8 + 8 × run (state +0x18 / +0x20 for the first car). Race Day then shows the player's run 2 time as the layout's best time ("PB").
- **After a run:** "Finished 2nd" for about 2 s, "Time Difference +16.60" with "Penalty Total: --:--:--" for about 2 s, then the replay by itself; leaving it opens the board. The difference is `+` for the winner too.
- **Boards.** "Round 1": places `01` and `02`, name with flag, team, vehicle, time, penalty; Continue and View Replay. "Round 2" adds Restart Race. The board waits: nothing moved in 50 s.
- **Round index.** 0 becomes 1 when Continue leaves the first board, and 4 when the combined scene ends. The pause menu of run 2 has Restart Race and no Restart Leg; it goes back to run 1.
- **Grid.** The Race Options offer Grid Position. In the event started with Random the player had the rear slot in run 1 and the front slot in run 2; with Front it was the other way round. The four slot positions agree with the port's to 0.04 m.
- **Penalty.** One contact opened the window; 2.01 s later the car had one minor penalty, and 2.00 s were added to its run time at the line.
- **HUD.** "RUN 1/2" in place of the lap, TIME, no lap time. Both names stay up. A penalty shows beside the car's name as `+00:02` from the moment it is counted to the end of the run. No split times appear.
- **Run 2.** From the round's change to GO 6.8 and 6.2 s; after Restart Race 6.8 and 6.7 s. In the 6.2 s start the screen is black for 1.1 s, the camera pan ends at 2.8 s, and GO comes 3.4 s after that: the 1 s wait and 2 s of lights ([RACE_MODE.md](RACE_MODE.md) "Start lights").
- **Combined scene.** The rival on the left, the player on the right; both totals count up together, then "Winner" and "Loser" replace them; then loading, and the Race Day menu.

### Port

- **Rules** (`grid_tools::touge`): `Settings::load`, `Penalties::{contact, tick, seconds}` as above, `classify` by total time.
- **AUTHORED:**
  - ~~Who takes a penalty.~~ Ported in F1338: `touge::fault` evaluates the alongside gate from each car's view (0x63C940/0x6441B0 above) and ORs the two answers.
  - ~~Run 2 swaps the grid slots.~~ Fixed in F1349: each car keeps its slot number and takes it from the subroute-1 grid (0x5B60B0 [D]).
  - Cars without both runs rank last.
- **Headless:** `touge::run_pro_touge` and the probe `grid-pro-touge ROOT CD01 BP01 [ROUTE] [CARS] [TICKS]`.
- **App:** `discipline = pro_touge` with one opponent (`settings/pro-touge.ini`, `launchers/Play GRID Pro Touge.cmd`).
  - The race block builds run 2 at start-up: the reverse subroute, the player in the same slot number of that subroute's grid.
  - Hosted Race Day draws one opponent in the selected class and stores the car, livery and driver in the launch profile. Both leg boards retain that identity even when the finishing order changes. Round 1 offers Continue and, when available, Replay. Only Continue after a completed first leg starts the reverse countdown. Round 2 adds Restart Race. Pause, Results and the in-race shortcut restart the whole event from the forward grid, clearing both legs' times and penalties.
  - Before GO the names stand in list order, the player first, whatever the slot and in both runs [O]; a circuit's grid shows the places on the road (12/12 from the last slot [O]).
  - The HUD counts runs (`race_osd::main_counter`), keeps both names up and shows a car's penalty beside its name (`race_hud::penalty_tag`; for the player's own car [I]). The second stats page is the time difference (`StatKind::TougeDifference`), blank while the other car still drives [I: in the recording both cars had finished]; place and difference are the leg's (`touge_event::leg_rows`). Race Day offers Grid Position. All from the recording above ([F1728](../log/F1728.md)).
  - Record the accepted lap and best for the current subroute before leaving its board. Replaying a leg cannot commit it again. A cinematic estimate never becomes a recorded lap. See [F1610](../log/F1610.md).
  - A career event of the player's own team shows the same two leg boards and the combined scene ([F1728](../log/F1728.md)): the original's career flow has the same screens (`c_post_post_race_results_touge_round_1`, `_2`) [D]. Round 1 offers Continue, Replay and Save and Exit, which keeps the event unfinished: as after any race left this way, the resumed event starts that race again, here from run 1 [D: the screen's `save_and_exit` takes the generic screen's path to `c_post_end_race_exit_event`; I: the first run is not kept]. An event with a further race goes on to it after the combined scene.
  - A race from a settings file such as `settings/pro-touge.ini` has the same boards. A scripted run (`--drive-ticks`) has nobody to press Continue: there the direct handoff still waits up to 30 s for the other car (AUTHORED) and the existing total table remains available after run 2.

### Results [V]

**Headless,** `grid-pro-touge` with DF01 and the characteristics (`local/touge/runs/`):

| Route | Winner | Round 1 | Round 2 | Total | Other car |
|---|---|---|---|---|---|
| 1 | car 0 | 2:32.272 | 2:26.864 | 4:59.136 | car 1, 5:02.208 |
| 4 | car 1 | 3:07.344 | 2:59.888 | 6:07.232 | car 0, 6:30.288 (round 2 3:25.056) |

There was no car contact in either event, so no penalties.

**App,** windowed autopilot on route 1 with 1 AI (`local/touge/app/pro-touge.log`):
- Run 1: player 2:35.593, AI 2:33.440.
- `drive_touge event=run_end`, then `run_start run=2 subroute=1 slots=kept` and a new countdown.
- Run 2: AI 2:25.664, player +1.495.
- The post-race stats opened only in segment 1 (after run 2).

**Not verified:** the penalty path in a real contact (unit-tested only), and the results table on screen (unit-tested view).

**F421:** the AI now loads the `pro_touge` section of `ai_driver_config.xml` [D] (`raGenerateRandomOffsets`, `avBufferZone` 5). Headless route 1 with it: car 0 5:12.064 (2:38.672 + 2:33.392), car 1 5:13.952; no contact.

## 8. Civilian traffic of a Midnight Touge (row 602)

Four civilian cars (`tra`) drive toward the racers. They have no standing, no lap
and no place on the minimap.

The career has them like Race Day: the original asks for the touge state alone, which the race setup sets by
the format. A player's [career guide](https://www.gamepressure.com/racedrivergrid/j-speed-rookie-i/z8130d) (read 30 December 2026) reports a few civilian
cars in some of these races and none in others. The one recording, a career race of 90 s with a picture every
1.3 s (30 December 2026, private), shows none; by the rules below that is rare (1 to 2 %, at most 12 %), but it
happens: the recording of the car list confirms the rules (below).

### Original [D: read from the code; the marked parts also V]

**Recorded** (31 December 2026, [F2139](../log/F2139.md), private) [V]: Race Day, Midnight Touge, Haruna,
Takumi Run, every car read from memory through seven starts, one of them for 105 s with the player's car standing on the grid.
- Six cars: the player, the rival and four with status 4.
- On the road at the start: 3, 1, 2, 2, 1, 2 and 2 cars (the table's chances give 1.9 on average).
- They stand until GO, 6.6 s after the field, and drive off at once: 13 m/s after 2 s, 19 after 3 s. Top speeds 20.6 to
  25.6 m/s. The second car of a pair, 5 m behind, waits until the first has gone.
- New cars came in at the finish 22 s and 49 s after GO, once two of them 5.0 m apart, the second 0.9 m/s faster. The
  first car of that pair drove off only 4.4 s after it appeared; why is not known.
- They appear in the middle of the road, 1.7 to 3.1 m beside the lane that they then take.
- One came to the player's standing car, stopped 15 m before it and waited there to the end, 57 s.
- Pale paint without a livery; the headlights light the road and the player's car.

- **Cars.** 0x668A70 adds four drivers on the liveries of the table
  `civilian_traffic`, in table order (0x663650, [VEHICLE_TUNING](VEHICLE_TUNING.md)).
  The grid builder gives them controller status 4, which the minimap hides (0x6BA460).
- **Paint.** The table's five liveries (313 to 317) all name the file `tra_user`, with
  no pattern and white tints [V: database]. The race paints a team design only on the
  cars of controller status 1 and 2 (0x649C60), so these four stay plain. The body
  texture of `livery_user` shows the same white car as `livery_00`, which the port loads.
- **Direction.** 0x407680 gives every AI vehicle type the race's AI track, but the
  type `traffic` the opposite one. All ten Haruna routes ship a `traffic` line on
  both tracks, about 2.9 m from the left limit: the cars keep to the left lane and
  come toward the racers.
- **What could keep the road empty** (read again for row 683, [F2140](../log/F2140.md)). None of these does:
  - *The switch.* 0x663650 adds the cars only when the career's field builder is on (career +0x15E0). The one
    place that writes it, 0x66AF30, turns it on when the career mode begins. The set-up reads the career in every
    mode without asking whether it is there, so it is on in Race Day too [I].
  - *The order of the reset.* 0x65B2C0 places the field, finds each car's place on the route (0x915B60) and only
    then puts the first civilian cars out (0x408960). The player's place is known by then.
  - *The staged intro.* Its pair hides all cars of status 4 (0x5BF620). Its end (0x598180) hides them once more and
    then calls 0x408960, which draws new first cars.
- **Three Race Day starts** of the original on 29 December 2026 (Takumi, Akina and City Run, pictures of the first few
  hundred metres; private) show no civilian car either. The first one stands at least 300 m ahead, so this says little.
- **Rules:** `touge_traffic` of the `midnight_touge` set in `ai/ai_choreographer.xml`.
  - At the start (0x406430) all cars leave the road, then a drawn number stands
    between 300 m ahead of the player and the finish. That stretch has 20 places,
    each used once, and the cars come in groups of a drawn size.
  - During the race (0x408160) a timer of 20 to 90 s brings the next group in at the
    finish, 5 m apart, once enough cars are free. It stops when the player has
    finished or is within 300 m of the finish.
  - A car's speed is drawn from 13 to 26 m/s; each further car of a group is 1 m/s faster.
  - A car that has passed the start goes when the player does not see it and is more
    than 300 m away. While it is still seen it brakes.
  - 7 of 10 cars have a horn (0x4066B0), pressed for 0.5 to 5 s while the car avoids another. It is
    silent: the order goes to byte +0x22 of the AI input packet, and the car's reader of that packet
    (0x828670) uses +0x1C to +0x21 and +0x24 only. The game ships no sound of a car's own horn; its
    horn samples belong to the city ambience of Milan and the USA.
- **Sounds.** `audio/carsetup.bin` has no row `tra`. The lookup (0x41EE00) then returns the first
  row, the Nissan 350Z: its engine, gears and mechanical sounds, at the civilian car's own engine
  speeds. A race also keeps the banks of at most four car models (0x458DB0); further models use a
  loaded one, so which engine a civilian car has in the original can depend on the field.
- **Off the road** (0x9DE090): at (100000, -100000, 0), at rest and without contacts.
  0x401E40 puts a car back on the ground at a place on the route.
- **Driving.** The driver reads the manager's orders each tick (0x77B8F0): a speed cap,
  a stop, and a follow rule of its own (the nearest car ahead within 8 m to the side:
  follow at 32 m, brake under 24 m).
- **The racers** meet oncoming traffic with an overtake of its own (0x77DED6,
  [AI_OVERTAKING_RESEARCH](AI_OVERTAKING_RESEARCH.md) §7.1). It needs the civilian car in the
  driver's list of observed cars (§5.2 there), also after that car came back to the road.
- A single pending car (0x405770) exists in the code, but its number is only ever cleared.

### Port

- `grid_tools::touge_traffic`: `Traffic` holds the rules, `Fleet` the drivers and lines.
- `MultiRuntime::load_with_traffic` takes the civilian cars as the last cars of the
  shared world. `leave` and `enter` take them off the road and back. A car off the
  road has no step, contact, slipstream or reset line. It waits at (50000 + 10 i, -50000, 0),
  half the original's distance, because the port's contact solver takes places up to 100 km.
  It has no lap timing. The racers' grid draws do not
  change, and a race without traffic runs as before.
- In the app `Opponents::race_cars` separates the racers from the traffic for
  standings, laps, map, name tags, speech and achievements. Restart Race draws new
  traffic, and a Flashback rewinds it.
- A civilian car has the sounds of the first `carsetup.bin` row, like the original. Every car keeps
  its own bank here: the limit of four models is not ported. The horn order stays without a sound.
- AUTHORED: "the player sees it" is a rule on the two poses (ahead within 60 degrees
  and 300 m), so that a Flashback replays the same race; a car enters in its lane, not
  in the middle of the road; a car that lost a wheel does not
  come back; hitting a civilian car gives no penalty.
