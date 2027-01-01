# Race disciplines of the original

17 October 2026, Claude Code. Inventory of every event type of Race Driver: GRID, the port of the
first one the engine did not have (Drift Battle, with the drift scoring shared by all drift
formats), and the order for the rest. 18 October 2026: the result estimator (§4.2, F386), the road
contact question (§4.3, F387), Drift GP (§7, F388) and an AI drift quality measurement (§4.5, F389).

Labels:
- **[V]** verified in a decompilation or disassembly of the hash-pinned analysis image
  (`local/compatibility/grid-unpacked.exe`, the image pinned by `tools/run_ghidra_address_refs.ps1`);
- **[D]** read from shipped data;
- **[I]** interpretation;
- **AUTHORED** a choice of this port, not the original's.

## Sources and tools

- Shipped data, decoded privately with the independent decoders of docs/RACE_RULES_RESEARCH.md
  (`binxml.py`, `db.py`, `lng.py`; outputs in the main checkout's `local/race-rules/data/` and
  `local/race-rules/language/eng.tsv`):
  - `database/database.bin` + `schema.bin`: tables `competition_format`, `discipline`,
    `free_race_discipline`, `free_race_times`, `free_race_track_pool`, `event`,
    `event_track_pool`, `track`, `track_model`, `track_type`, `points`, `difficulty`;
  - `gameconfig/drift.xml`, `demolition_derby.xml`, `touge.xml`, `rules.xml`;
  - `system/flow.bin` and `system/states.bin` (decoded in `local/pause-menu/`): post-race flows and
    screens per discipline.
- New private inventory script `local/disciplines/inventory.py` → `local/disciplines/inventory.txt`
  (every format with its events, routes, laps, time limits, grid ranges and base results).
- grid.exe: Ghidra 12.1.4 headless, `-readOnly -noanalysis`, on a private copy of the race-rules
  project (`local/disciplines/ghidra-project`, wrapper `local/disciplines/ghidra/run.ps1`,
  pseudocode `local/disciplines/decomp/d1`…`d12`); Capstone 5.0.6 (`local/tools/python`) through
  `local/disciplines/scripts/dis.py`; `consts.py` reads float constants. Strings and references with
  the race-rules scripts `strings.py`, `xref.py`, `calls.py`. No tool was installed.
- Headless route checks: `grid-opponent-race` on the drift routes (`local/disciplines/runs/`).

## 1. Inventory

### 1.1 Competition formats

The rules of an event come from its **competition format**. `database.bin` `competition_format`
[D] and the format name table at 0xDB39CC [V] (index = the engine's format enum):

| Enum | DB id | Format | `time_based` | AI base difficulty |
|---|---|---|---|---|
| 0 | 1 | single_race | 1 | 0 |
| 1 | 2 | single_demolition_race | 1 | 0 |
| 2 | 3 | drift_battle | 0 | 0 |
| 3 | 4 | drift_grand_prix | 0 | 0 |
| 4 | 5 | drift_freestyle | 0 | 0 |
| 5 | 6 | pro_touge | 1 | 0.75 |
| 6 | 7 | midnight_touge | 1 | 0.75 |
| – | 8 | endurance | 1 | 0 |
| – | 9 | head_to_head | 0 | 0.75 |

The table continues with `test_offer_time_trial` and `test_offer_speed_test` (driver offers, below).
`time_based` = 1 for the formats classified by time, 0 for the score formats [I].

### 1.2 Disciplines are car series

`discipline` [D] (18 rows) names the series of an event and links it to a format: Touring_Car,
Pro_Tuned, open_wheel, GT1, GT2, Club_GT, Prestige, Pro_Muscle, Classic_Muscle, Prototype and
Endurance all use **single_race**; Stock_Car uses single_demolition_race; Drift_Battle, Drift_GP,
Downhill_Drift and Free_Drift the drift formats; Pro_Touge and Midnight_Touge the touge formats.

So **Touring, GT, Pro Tuned, Open Wheel, Muscle, Prototype and the Le Mans Series are circuit
races with different cars** — the engine's race already covers their rules.

**There is no Time Attack format** in GRID [D, V]: no table, string or format names one. The
closest are the driver-offer objectives `time_trial` and `top_speed` (`driver_offer_decision_maker`
in flow.bin, stats screens `post_race_stats_do_timetrial` / `_do_speedtest` [D]) and the test drive.

### 1.3 Track types

`track_type` [D]: circuit, point_to_point (Haruna touge roads), freestyle (four Yokohama drift
arenas, length 0), demolition (two Detroit stadium routes). `track_model.drift_off_track` marks the
Japanese and some Washington routes [D].

### 1.4 Per discipline

Our four circuits are Donington, Nürburgring, Istanbul Park and Long Beach (route_0 GP layouts so
far); our cars the Chevrolet Lacetti (FWD) and BMW 320si (RWD).

#### Circuit race (single_race): Touring, GT1/GT2, Club GT, Prestige, Pro Tuned, Open Wheel, Muscle, Prototype, Le Mans Series

- Rules [V/D, docs/RACE_RULES_RESEARCH.md]: laps (2–8 per `event_track_pool.num_laps`), standing
  start on the grid, start lights; player slot from `player_grid_position_base/range`; no false start,
  no blue flag, no track-limit penalty; flags green/yellow/chequered from rules.xml `single_race`.
- Scoring: finish order by time; career points tables `points` (eur_rookie 10-8-7-…, US_ARL_Pro
  160-140-…, Japan_GT_J1 50-45-…) [D].
- HUD: docs/RACE_HUD.md (dial, positions, lap group, minimap). Results `post_race_results_generic`.
- **Engine: supported** (F308, F336, F353; circuits F304/F350/F354; cars F338). Not yet: random
  grid fill, career points column, open-wheel/GT/prototype cars, other circuits.

#### Le Mans 24 Hours (endurance)

- Data [D]: career events gt2/gt1/lmp2/lmp1_leman24 are **single_race events with
  `time_limit_seconds = 720` and 8 laps** on le_mans/Route_0 (Circuit de la Sarthe, 13.7 km,
  `supports_time_of_day = 1`); free race `Le_Mans` offers 12/24/60 minutes and 2/4/6/12/24 hours
  (`free_race_times`); the `endurance` format exists but no event uses it; `lemans_restrictions`
  (453 rows) builds the multi-class field; `vehicle_class.lemans_progress_adjustment` and
  `lemans_sort_order`; results `post_race_results_lemans` with a Class column [D].
- Rules: race type 3 — the race is over when the time limit expires [V, RACE_RULES_RESEARCH.md §1];
  classification of time races by progress [V]; day/night cycle.
- **Engine: supported** (F428-F430, docs/LE_MANS.md): Circuit de la Sarthe route 0 is the
  seventh circuit; race type 3 (the race ends at the time limit, classification by progress,
  the Le Mans results order); the `lemans_24` field; the 24 h clock from 15:00 with the
  daynight.xml curves and the headlight fade (state and hand-off; nothing drawn yet). Not
  yet: the career trigger, the HUD countdown format, rendering the time of day, route 1.

#### Demolition Derby (single_demolition_race)

- Data [D]: event Western_states_D (Michigan Demolition Derby), Stock_Car, Detroit stadium long/short
  (demolition track type), 6 laps, base results 25/30; rules.xml `single_demolition_race`: only
  race_start (green) and end_race (chequered), no serious-incident yellow flags;
  demolition_derby.xml: `flippedCountdown 5.0`, `flippedVelocityThreshold 1.0`,
  `wrongWayThreshold 50.0`, `warningThreshold 0.5`; OSD `osd_demolition_dis` "You will be
  disqualified!"; results `post_race_results_dd`.
- Rules [I]: a lap race in an arena where contact is the point; a car flipped for 5 s or driving the
  wrong way is warned and disqualified. Parser 0x630BC0/0x668846 [V] (not traced further).
- **Engine: supported** (F421, docs/DEMOLITION_DERBY.md): both stadium routes, the stock car
  `stk`, the original's not-moving (AI) and flipped (player) disqualification [V]; not supported:
  the flipped/wrong-way countdown settings (no reader found), the DD results layout, AI crossing
  avoidance (fields pile up in the crossing).

#### Touge (pro_touge, midnight_touge)

- Data [D]: Haruna point-to-point routes (legal_touge/illegal_touge free race pools, 2 cars), base
  results 49–200 (seconds [I]); touge.xml `minorPenaltyTimePenalty 2.0`, `majorPenaltyTimePenalty
  10.0`, `ignoreCollisionTime 2.0`, `alongsideLengthOffset 0.05`, `alongsideThresholdTweakMax 0.2`;
  results Round 1, Round 2, Total Times; stats `touge_time_difference`, "Penalty Total", "Distance
  Diff"; `StateIngameTougeRoundDecisionMaker`; HUD penalty pills `osd_minor`/`osd_major`.
- Rules [I]: pro touge = two runs, total time with collision penalties; midnight touge = a single
  head-to-head run with traffic (`touge_traffic`).
- **Engine: Pro Touge supported** (F407/F412, docs/TOUGE.md: Haruna both directions, point-to-point
  timing, two-car grids; two runs with touge.xml penalties and Round 1 / Round 2 / Total Times
  results, the fault geometry AUTHORED).

#### Drift (drift_battle, drift_grand_prix, drift_freestyle)

- Data [D]: drift.xml (section 2); Drift Battle and Drift GP free-race pools on the drift layouts of
  circuits, among them **Long Beach route_1 (longbeach_cl), Nürburgring route_1 (nurburgring_spr)
  and Istanbul Park route_1 (istanbul_int)** and their reverse routes — up to 8 cars in a battle, 2
  in most Drift GP pools; freestyle on four Yokohama arenas, 90 s (career) or 1–10 minutes (free
  race); career Drift Battle "Ecko Unltd US Drift Battle" on longbeach_cl/_r, 2 laps.
- Rules and scoring: section 2 [V].
- Post-race [D, flow.bin `f_post`]: stats `post_race_stats_drift_scores` (stat `drift_total`) →
  `post_race_drift_scoreboard` → `post_race_results_drift` ("Drift Scores"); Retire goes to the
  scoreboard; Drift GP adds `state_drift_gp_pre_results` and named rival intros.
- **Engine: Drift Battle ported (F362; AI drift behaviour, flag touches and more routes F367;
  result estimator F386; road contacts F387); Drift GP F388 (§7)**;
  Drift GP and freestyle share the scorer (section 4).

#### Head-to-head and driver offers

- Head-to-head [D]: `head_to_head` format and one h2h event per career region (2-car grids,
  `head_to_head_results` sequence, `Reward_Head_To_Head_Won_Final`).
- Driver offers [D]: objectives position, beat team, finish without damage, `time_trial`,
  `top_speed` (speed test) with their own stats screens.
- Engine: a career head-to-head opens on the staged pair (§7, F1766) and ends with the
  engineer's head-to-head line, then its own results scene (below).

## 2. Drift scoring [V]

One drift manager (constructor 0x6683D0, `DriftSettings` parser 0x62FAE0, vtable 0xCEA030) owns an
entry per car (0x652E30): a detector, and at entry +0x60 a scorer (0x6300B0). Entries are created
only when the format enum is 2, 3 or 4 (0x5F4E60), with the scorer's battle flag = format 2: the
**position multiplier exists only in Drift Battle**. AI entries get their difficulty level, the
player −1 (bias 1). Per fixed step 0x65F250 updates every active entry; an entry whose car has
finished (race entry vf +0x50) is banked and deactivated.

### Settings

Constructor defaults [V] and `drift.xml` [D]:

| Field | Offset | Default | drift.xml |
|---|---|---|---|
| thresholdSlideAngle (°) | +0x2C | 5 | 15 |
| thresholdSlideTime (s) | +0x30 | 0.2 | 0.5 |
| comboTime (s) | +0x34 | 2 | 3.5 |
| thresholdSpeedEnter / Exit (mph) | +0x38/+0x3C | 40 / 20 | 50 / 30 |
| collisionPenalty | +0x40 | 500 | 500 |
| scoreUpdateInterval (s) | +0x44 | 0.1 | 0.1 |
| scoreDivisor | +0x48 | 100 | 100 |
| minimumComboDriftLength (s) | +0x4C | 0.5 | 1.0 |
| combo-fail cooldown (s), no attribute | +0x50 | 0.5 | – |
| smokeFactor / maxSmokeMultiplier | +0x54/+0x58 | 0.1 / 3 | 0.1 / 3 |
| maxCloseDriftBonus | +0x5C | 1000 | 20000 |
| closeDriftRadius / InnerRadius (m) | +0x60/+0x64 | 10 / 1 | 10 / 2 |
| wrongWayThreshold | +0x68 | 20 | 350 |
| driftScoreMainMultiplierIncrease | +0x6C | 0.1 | 0.1 |
| collisionThreshold | +0x70 | 150 | 400 |
| driftBattleFirst / LastMultiplier | +0x74/+0x78 | 3 / 1 | – |
| DriftType × 7 (name, time, bonus) | +0x7C, 0x2C each | Drift 0 s 0 … Drift Legend 7 s 10000 | osd_drift 0 s 0, great 1 s 500, fantastic 2 s 1000, incredible 3 s 1500, insane 4 s 2000, king 5 s 5000, legend 6 s 10000 |
| DifficultyBias level 0–5 | +0x1B0 | 1 | 0.1, 0.2, 0.5, 1.0, 1.8, 4.0 |

### Detector (0x65DD50, 0x62FF80, collision listener 0x64D840)

- Every tick: time since a collision and since a `close_drift_flag` touch (doubles, start 9999) grow
  by dt; speed = |v|; the slip angle is acos of the horizontal (X/Z lanes kept by the masks at
  0xCAF410/0xCAF430/0xCAF460) velocity direction · car forward, scaled by the speed below 1 m/s,
  negative on one side [I which side]; degrees = |angle| × 57.2957763671875 (0xCB8204); mph by
  0xA7DE00 (× 3600 × 0.001 × 0.62137121).
- Drifting (0x62FF80): while angle ≥ thresholdSlideAngle and mph ≥ the enter speed (the exit
  speed once drifting), a slide timer grows, else it is 0; drifting = timer > thresholdSlideTime.
- Collision listener (registered through 0x996150 in the car's 11 listener slots at +0x37098, called
  by the car body-contact handler 0x9EF360; 0x64D840 skips an object whose vf+4 type is 11, the
  packed track chunks (§4.3, F387), and a non-positive impact): an impact above collisionThreshold (0x62FFE0) zeroes the collision
  clock unless the other object's +8 → +0x230 byte is set or its callback (0xA6A270 → +0xC) is
  0xA01910, the car body-impact dispatcher [V]; **so contact with another car never fails a combo**
  [I: 0xA01910 serves car bodies]. The impact is the contact's impulse of one step in kg m/s, so
  400 is a 40 kg body met at 10 m/s. The byte (0xA6A230) comes from the shape descriptor (0x7B9390):
  set for a shape property `softMaxImpulse`, which no shape of the game's `physparams.xml` has, and
  for the shapes of a behaviour named `bPhantom` with the pieces it breaks into (0x7C1660) [D]. Tyre
  stacks use `bRubber`: **their loose tyres end a running drift in the original too** (F2177). Touching a `close_drift_flag` entity (0x64D7E0: the other object's
  entity in the manager's flag list) zeroes the flag clock (F367).
- Close drift: each of the 4 wheels against every `close_drift_flag` position (entities whose name
  contains `close_drift_flag`, collected by 0x668670), distance in X/Z, normalised (d − inner) /
  (radius − inner), clamped 0..1; "close" when the minimum is below 1.
- Race progress = laps + lap fraction; position multiplier = first − position/(cars − 1) × (first −
  last) with the race position (0x65A9C0 → race entry vf 2, 0 = leader).

### Scorer (0x643BC0, 0x630560, 0x63C370, 0x630490)

- A drift counts only while racing forwards: progress > 0 and ≥ the furthest progress (a jump of more
  than half a lap restarts the furthest).
- Every scoreUpdateInterval while drifting: points += trunc(angle° × mph / scoreDivisor × m × bias ×
  main multiplier), at least 1; then the main multiplier += 0.1. m = the position multiplier in a
  battle, else 1; bias = DifficultyBias of the AI level. **The main multiplier grows through a drift,
  so long drifts score quadratically.**
- Ratings: when the drift lasts longer than the next DriftType time, + trunc(bonus × m × bias).
- Combo: the first drift opens it (×1); a later drift raises it (up to 99) once it lasts longer than
  minimumComboDriftLength. A drift that ends adds its points to the combo; comboTime without a new
  drift banks the combo: total += combo points × combo multiplier.
- Close drift: entering a flag's radius while drifting arms it; leaving it while still drifting pays
  trunc(m × maxCloseDriftBonus × trunc((1 − closest) × 100) × 0.01 × bias). Touching the flag
  disarms it.
- A collision above collisionThreshold during a combo (and outside the 0.5 s cooldown) loses the
  current drift and the combo. The failed drift cannot raise a combo again; its later points join the
  next combo. collisionPenalty (500) is parsed but has no reader (§2, "Settings without a reader").
- Shown score = (combo points + current drift) × combo + total.
- Statistics for the scoreboard: `numSingleDrifts` (+0x104; the combo bank also counts one), longest
  drift, largest angle, fastest drift speed, best combo, running averages of speed, distance and
  angle, points and count per rating.
- The drift-count stat of `post_race_stats_drift_scores` is read through 0x4D1890 (0x51E2C0), not
  traced; the port shows the banked rating counts, the drifts that scored [I].

### Settings without a reader (F768)

9 November 2026, static only (capstone over the executable, `grid_re.py decompile`; no live run).
The parser 0x62FAE0 fills collisionPenalty (+0x40), smokeFactor (+0x54), maxSmokeMultiplier
(+0x58) and wrongWayThreshold (+0x68), but nothing found reads them:
- the drift manager: FUN_00668720 builds it (vtable 0xCEA03C: 0x697D80, the per-step update
  0x65F250, 0x5A42B0) with the Settings object at +8 (vtable 0xCEA030: 0x697D60, the parser 0x62FAE0,
  0x560E30) and the entry vector at +0x1D8/+0x1DC; 0x67A8DD stores it in the race object at
  **+0x23E4**, whose getter 0x468DA0 (`mov eax,[ecx+0x23E4]`) has one direct caller, 0x5F4F6F in
  0x5F4E60 [V];
- the scorer 0x643BC0 reads, through scorer+0x74, only +0x44 (interval), +0x48 (divisor), +0x5C
  (close bonus), +0x6C (main-multiplier step), +0x1B0 (bias) and the flags +0x1C8/+0x1C9; the
  detector 0x65DD50, through detector+0x28, only +0x38 (enter speed), +0x60/+0x64 (close radii) and
  +0x74/+0x78 (battle multipliers) [V];
- no instruction reads those four offsets from a register loaded from scorer+0x74, detector+0x28,
  the manager pointer race+0x23E4 or Settings at manager+8 [V for the drift functions and every
  caller of the getter; other paths not exhaustively searched].

So as in Demolition Derby (DEMOLITION_DERBY.md, "no reader found") the smoke multiplier, the drift
wrong-way message and the collision penalty are not part of the shipped scoring: the port leaves
them out on purpose. The race HUD's general wrong-way pill (`race_hud.rs`, osd_wrong_way) is
shared by every race, Drift Battle included.

Detector permission +0x41 [I, partly traced]: true unless detector+0x48 ≠ 0 and 0x401350() and
0x78EBB0(car) and the object at car +0x2C64 has a non-zero +0x2C; then it is that object's +0xC ≠ 0.
The port grants it always (§4).

### Race end (0x64D940)

Every active entry is banked. A car still racing that moves faster than 5 mph has its total scaled
by event laps / progress. If its shown score is still 0, the original replaces the banked total and
the shown score with its virtual race's estimate × the event laps (§4.2, ported in F386).

## 3. Choice: Drift Battle

Least new physics and assets on our tracks and cars:

| Discipline | New physics | New assets | Rules work |
|---|---|---|---|
| Pro Tuned / Touring / GT | none | cars only | none (already a race) |
| **Drift Battle** | none (the BMW slides; F338 handling) | none: the original runs it on route_1 of three of our circuits | scorer, HUD, results |
| Drift GP | none | none | as battle + rounds, rival intros |
| Freestyle drift | none | Yokohama arenas | time limit |
| Demolition Derby | heavier contact use | Detroit stadium, stock car | DQ rules |
| Touge | none | Haruna, its cars, traffic | runs, penalties |
| Le Mans | time of day | Le Sarthe, LMP/GT cars | time limit, classes |

Pro Tuned needs nothing because it is not a new discipline. Drift Battle is the first event type
with its own rules that runs on our data as the original runs it: longbeach_cl, nurburgring_spr and
istanbul_int are original Drift Battle layouts, and all three race headless with the AI field and
lap timing (`local/disciplines/runs/`: 4 cars, 9000 ticks, laps 85–97 s, no failure).

## 4. Port (Drift Battle)

- `grid_tools::drift`: `Settings` (constructor defaults, `drift.xml` through the binary-XML reader),
  `close_drift_flags` (route `objects.ens`), `Detector`, `Scorer`, `Entry`, `finish_race`,
  `classification`.
- grid-app `drift_event.rs`: `DriftEvent` with one entry per car, updated after every fixed tick
  from the shared world (pose, velocity, wheel anchors, `MultiRuntime::impacts` largest solved
  contact impact, `Standings` progress and position); banks a car when it finishes or drops out and
  the rest at the race end; HUD panel (top centre) and the scoreboard data.
- `post_race.rs`: drift flow stats (`drift_total`) → scoreboard → drift results, Retire → scoreboard;
  results in score order with a Score column.
- `[drive] discipline = drift_battle` / `--discipline drift_battle` (needs laps and opponents);
  `settings/drift-battle.ini`, launcher `launchers/Play GRID Drift Battle.cmd`: longbeach_cl, 2 laps [D: the
  career event], 7 AI cars [D: free-race battle maximum 8]; since F768 the field is drawn from the
  original's `drift_battle` pool of drift cars (`series = drift_battle`, docs/SERIES.md), the player
  drives the Silvia (s15, AUTHORED choice from the pool) from a random grid slot (the original's Race
  Options default), AI drift level from the AI difficulty (0.606 → level
  1, bias 0.2) [I].
- Interpretations and authored parts: impact = the largest solved contact impact (+0x3C), the scalar
  the body-impact listener receives [I]; the detector permission (+0x41) is always granted [I]; the
  results order by score with ties in race order [I]; a car that drops out is banked like a finisher
  [I]; the slip-angle sign side [I]; the HUD is text in the original's places only roughly.
- Left out because the original has no reader for them (§2, F768): smoke multiplier, drift
  wrong-way threshold, collisionPenalty. Not ported: the original OSD look and
  sounds; Drift GP rounds and intros; freestyle. AI drift behaviour and flag touches followed in
  F367 (§4.1, §4.3), the result estimator in F386 (§4.2), Drift GP in F388 (§7).

### 4.1 AI drift behaviour (F367) [V unless marked]

18 October 2026, Claude Code. Sources: decoded `ai/*.xml` (`local/drift-ai/data/`), the route
`ai_track.xml` files (`local/drift-ai/tracks/`), Ghidra 12.1.4 headless read-only pseudocode on a
private copy of the disciplines project (`local/drift-ai/ghidra-project`, wrapper
`local/drift-ai/ghidra/run.ps1`, outputs `local/drift-ai/decomp/a1..a5, e1..e3, f1, f2, l1, l2`),
Capstone 5.0.6 dumps and scans (`local/drift-ai/scan.py`, `decomp/78fe90.dis`), constants through
`local/disciplines/scripts/consts.py`. Nothing was installed.

**Data [D].** `ai_driver_config.xml` has a section per competition format; `drift_battle` overrides
laDistMin 15, laDistMax 45, thBrakeLineHoldTimeDrift 0.2, rsEndSpeed1/2 15, coSpinSpeed 3, switches
on `behaviour_drift` and `test_drift`, and off race_damaged, draft, block and controlled_stop.
`ai_driver_parameter_mappings.xml` `drift_battle` overrides follow, alongside-yield, separation,
braking-buffer, prediction-ratio and deviation-large mappings; `default` maps drift_skill (control,
always 1), drift_position (aggression, 0..0.5) and drift_position_attempts (0..5).
`ai_vehicle_config.xml` `default` holds the `drift*` parameters (touring has no overrides); the
`drift`, `drifts15`, `driftrx7`, `driftgto`, `driftimp`, `driftmop`, `driftsoa` and `driftcor`
classes override them (angle range 40–55°, front grip 1, rear 0.2–2, racingGripMultiplier 1.4).
Every drift layout of our circuits ships a `drift` racing line on every gate besides `optimal`
(longbeach_cl 169 gates, its reverse 172, nurburgring_spr 145 / reverse 141, istanbul_int 130 /
reverse 125, Jarama route_0 150, route_1 157); the class brake data carry `drift_speed`.
`ai_behaviour_fire.xml` gives drift the scores 2, 12, 13. `ai_choreographer.xml` has a
`drift_battle` set: manager on, no conveyor, events or race-start factors.

**Config overlay [I, strongly supported].** The format section overrides `default`: the names are
the competition format names, `single_race` is empty (the F290 live race showed `default` values),
and without the overlay `behaviour_drift` would be off and the drift code below unreachable.

**Behaviour flags.** Behaviour switches sit at driver cfg +0xCB4 + type (drift = type 15 →
+0xCC3), test switches at +0xCC4 + type (drift test = type 20).

**Line choice 0x794870** (from common setup 0x7978D0, every behaviour): racing-line kinds
(.rdata 0xCF7128, value → name: retirement 0, optimal 1, overtake 2, left 3, right 4, traffic 5,
drift 6, start 7; AI_DRIVER_RESEARCH's "retirement 1 … drift 7" was off by one): optimal; traffic
with trafficBehaviour (cfg+0xC98); **drift with behaviour_drift (cfg+0xCC3)**; start before the start
line (context progress < 0); a link without the wanted kind falls back to optimal (0x793720(…, 1)).
Decompiled order: traffic with trafficBehaviour; else, when the context flag param_4+0x1C is set
or progress ≥ 0, drift with behaviour_drift and otherwise optimal; else (progress < 0) start.
Shibuya routes 0–1 and Yokohama Docks routes 0, 1 and 9 ship a `start` line on every gate (all other
routes none); the port follows it before the start line since F649 (`AiData::start`, the context
flag [I] taken as clear). Traffic is not ported (Haruna ships it).

**Drift test 0x78FE90** (object 0x1C bytes from 0x7A7950: +8 fired, +0x10 place at the last fire,
+0x14 timer = −1, +0x18 before-start flag, +0x19 "always" flag, never set). f = place/(cars − 1)
(0 = leader); random draws 0xA683B0 U(a, b) on the RNG at context +0x38:
- progress ≤ 0: not fired, before-start set; a negative timer draws U(clamp(10 − 8f, 2, 10),
  clamp(20 − 12f, 8, 20)) s;
- racing, timer −= dt; not fired: fires when the timer is negative, or at once on an **even place**
  once the before-start flag is clear (the compiler's `place % 2 == 0`); on firing the timer draws
  U(48 − 32f, 24 − 16f) s and the place is kept; fired: when the timer is ≤ 0, the place has not
  improved and the car does not lead, it stops and the timer draws a pause U(15 + 15f, 5 + 10f) s;
- a fired test runs 0x78CB30: with a valid brake line in the request and speed above its drift speed
  (+0x1C), a braking distance 0x7A6650 above the request's line distance (+0x28) refuses the drift
  (not fired, timer 3 s). Validity is the virtual +0xC of the line record at request +0x10 (vtable
  0xCF7F04, set by the request constructor 0x78A240): 0x7798C0 needs key +0x34 ≠ −1, distance
  +0x28 > 0 and max +0x14, min +0x18 and modifier +0x20 all > 0. The common setup's reset
  0x783490 clears the key to −1 and the speeds and distance to 0 every tick, and 0x792C80 returns
  before writing within driftBrakeLineAdvance, so there the record is invalid and the test is not
  refused. Before F1351 the port stored a (0, 0) line there that
  refused every tick: the route_7 drift exits F1293 saw.

**Score 0x78B360**: drift test fired → 2; fired and the cornering test (0x77ED00: |κ| >
crMaxTrackCurvature) fired → 12; behaviour state (+0x30) ≠ 1 → 13 (so a started drift holds against
overtake 5 and alongside 8, not against avoid 15 or recovery 16+). The object (0x795AC0) starts in
state 0. No activate/deactivate; drive 0x78F490 = 0x78B3C0 then 0x783A10, returning 0, so the
shared race drive 0x797B50 runs after it.

**State update 0x78B3C0**: request +0xCC = driftLookAhead; 0 → 1; speed < driftSpeedMin → 1;
1 → 2 when cornering and speed < 50 m/s (0xCB1104); 2 → 3 when |slip| > driftStartAngle; 3 → 4 when
|slip| < driftEndAngle or the cornering test is not fired; 4 → 1.

**Drive 0x783A10** (grips in request order +0xB8/+0xBC rear, +0xC0/+0xC4 front): merge +0x9C = 0;
- 1 approach: drift mode +0xC8 = 1; desired offset ±drift_position, negative when the next corner's
  curvature (track view +0x84 from 0x792580: the angle between the gate directions of the brake
  line's link and the last of the whole links summing to ≥ 20 m, over their length, signed;
  AI_RULES_RE_2026_12.md §4.1) is negative; merge driftMergeFactor; all grips driftRacingGrip;
- 2 initiate: drift mode; unless context +0x3C +4 > 0 (the published control packet's brake, previous tick [O]), rear driftMinGrip,
  front driftInitiateGrip;
- 3 drifting: drift mode; angle = |slip| × 57.29578; top = driftAngleRangeMax, lowered to
  asin((room − w)/(length + w)) in degrees (0xBF8C93 = asin, VEHICLE_STEP.md; 90 when it fits) with
  room = the look-ahead's free room to the **outside** track limit (view +0x218 left for κ ≥ 0, else
  +0x21C), w = half width (+0x110), length (+0x114); bottom = drift_skill × driftAngleRangeMin; rear =
  driftMinGrip below the bottom (the decompiled lerp clamps to it), 1 inside, lerp 1 →
  driftMaxGrip from the top to driftAngleMax above; front driftGripFront;
- 4 end: no drift mode, grips racingGripMultiplier.

**Drift mode in the shared pipeline** (every reader of +0xC8 in 0x770000–0x7B0000 scanned):
steering 0x77AC50 damps the yaw rate with driftStAngVelFactor (vcfg+0x3B0) instead of stAngVelFactor;
corner speed 0x792C80 counts the next brake line driftBrakeLineAdvance (vcfg+0x4F0, built-in 8 m)
earlier, returns early (no brake line this tick) within it, and targets the line's drift_speed
(max_speed when it is 0); governor 0x77A4C0 holds a passed line for thBrakeLineHoldTimeDrift
(cfg+0x2E8) instead of its hold time; look-ahead 0x79C360 would use +0xCC only with +0xC9, which no
drift code sets. On a non-optimal line 0x792C80 uses tgNonOptimalSpeedFactor (0.8) instead of the
off-line factor.

Constants: 0xCB3D64 90, 0xCB8200 π/180, 0xCB8204 180/π, 0xCB1104 50, 0xCB4804 −8, 0xCAFA58 10,
0xCB8DA4 2, 0xCB47E4 −12, 0xCAFBD8 20, 0xCB0C44 8, 0xCB2B74 48, 0xCB0F3C 16, 0xCB0C48 24, 0xCB3BA8
15, 0xCAFDB8 30, 0xCB093C 5, 0xCB1790 3, 0xCB0948 −1. Vehicle built-ins without XML values:
driftInitiateGrip 1.2, driftRacingGrip 1.1, driftBrakeLineAdvance 8, driftLookAhead 15
(`local/ai-research/vehicle-config-layout.tsv`).

**Port** (`grid_tools::ai_driver`, `grid_formats::ai::track_on`):
- `AiData::load_for(…, Some("drift_battle"))` overlays the format section and mappings, reads the
  switches and builds a second `AiData` on the `drift` line; `Parameters::drift` (`Drift`) when
  behaviour_drift and test_drift are on; race_damaged and controlled_stop follow their switches;
- `Behaviour::Drift`, `DriftState::test` (0x78FE90), `Drift::next_state` (0x78B3C0),
  `Drift::drifting_grip` (state 3), `AiDriver::drive_drift` (0x783A10) and the drift-mode branches of
  the shared pipeline; `AiDriver::race` (`RaceView`: 0-based place, field size, progress) set by the
  race before each update; the line switches to the drift line past the start line, shifting the
  planned offset by the lines' distance at the car [I];
- `ai_pacing::Data::load_for(…, "drift_battle")` (the choreographer set);
- grid-app: the Drift Battle loads the drift_battle AI data, choreographer set and race place;
  `grid-opponent-race --discipline drift_battle` (headless; applies the request grips itself without
  a race manager; `GRID_AI_CLASS` for class research, `GRID_TRACE_DRIFT_CONTACTS`; drift trace rows
  `#drift`); the normal race is unchanged (identity checks, §6).
- Ported in row 356: the draws use the per-driver MT19937 (driver+8) with an authored seed; the
  next-corner curvature sums whole links from the brake line's link (0x792580); a line change
  re-projects only the planned offset at the look-ahead (0x7878F0). AUTHORED: the old line's
  fading point after a change is not ported (row 264). The test's request read
  and the state-2 brake gate match the original [O] (AI_RULES_RE_2026_12.md §4). drift_position_attempts has no reader in these paths (not searched
  elsewhere).

**AI vehicle class.** Each car keeps its own class from its database row (no authored choice).
Until F768 the field was the BMW 320si, a touring car ([D] `ai_vehicle_type_track` = touring) with the
`default` drift values; since F768 it is the original's drift cars with their `drift*` classes (§4.4). Solo two-lap runs of every class on longbeach_cl (`GRID_AI_CLASS`,
`local/drift-ai/runs/class-*.txt`) [V]: touring completes 2 laps (106 s) but scores 1 point (front
grip ×10 snaps the car around); drift, drifts15, driftcor, driftgto, driftmop, driftimp hit
barriers and stop before one lap; driftrx7 (252 points), driftsoa (674) and streetgt finish one lap.
The BMW field results below follow from the touring class; §4.4 has the drift-car field.

**Results before F768 [V]** (headless, BMW field, 7 + 1 AI cars, 16000 ticks, `local/drift-ai/runs/field-*`):
- longbeach_cl: scores 1–625, 3 cars banked; 5 classified, 3 DNF; 18223 contact records;
- nurburgring_spr: 1019–17703 points; 3 classified, 1 wrecked, 4 DNF;
- istanbul_int: 29–1555 points; 5 classified, 3 DNF.
Before F367 the AI raced the line and scored little (F362). AI cars now follow the drift line,
initiate and hold slides of 25–50°, and score; they also spin (largest angles near 180°), touch
barriers and each other, and some stall in recovery, so the fields are much less tidy than a race.
Whether the original's AI shows the same with a touring car cannot be checked (the original never
runs one in a drift event; no live drift trace was taken).

### 4.2 Result estimator: the virtual race (F386)

18 October 2026, Claude Code. Sources: F367's decompilation (`local/drift-ai/decomp/e1..e3`) and new
Ghidra 12.1.4 headless read-only pseudocode on a private copy of the drift-ai project
(`local/drift-est/ghidra-project`, deleted after use; wrapper `local/drift-est/ghidra/run.ps1`,
outputs `local/drift-est/decomp/g1..g10`), Capstone 5.0.6 dumps through `local/disciplines/scripts/dis.py`
(`local/drift-est/dis/`), constants through `consts.py`, strings through
`local/drift-est/scripts/str.py`. Nothing was installed.

**Observations [V].**
- The object at race world +0x21A0 → +0xF2D8 (vtable 0xCE87FC, constructor 0x67D590) is the
  original's *virtual race*: its error strings are "Virtual race not initialised", "Competitor not
  in virtual race", "Not enough competitor slots" and `virtualRace::updateVirtualLapBaseResult::
  eventTrackPoolId %d not found` (0xCE8F6C..0xCE9020).
- Set-up for a career event (0x646320, reads `event_track_pool` [V]) and a free race (0x646A90 [I];
  the two labels were swapped here before 9 November 2026): +0x10, +0x14, +0x18 are copied
  from a difficulty object's +0x14, +0x18, +0x1C, +0xABC points at that object, +0xABA = 1, and
  0x680CE0 loads the base results; when it succeeds, +0xAB9 = 1.
- The difficulty object (vtable 0xCC0A64, constructor 0x5F1B10) is filled by the `difficulty` row
  reader 0x60A7B0: +4 `star_level`, +0xC `ai_ratio` (clamped 0..1), +0x10 `rep_bonus_factor`,
  +0x14 `base_time_factor`, +0x18 `top_time_factor`, +0x1C `performance_variance`, +0x20
  `available_flashbacks`, +0x24 `flashback_bonus`. So the virtual race holds +0x10
  base_time_factor, +0x14 top_time_factor, +0x18 performance_variance.
- 0x680CE0 reads `event_track_pool` (career) or `free_race_track_pool` (free race)
  `base_result_list`: each value is a float in seconds (0x826740), converted to 64-bit
  microseconds (0x908450: × 1e6 in 0xD0E390, truncated by 0xBF7786) into +0x28 + 8·i, summed into
  +0x20, count +0x48; `competition_format.time_based` goes to +0xAB8.
- 0x64D940 at the race end, for a car whose shown score (+0x130) is still 0: add the car with
  0x62B170's skill (0x67FF20 clamps it to 0..1), call +0x10 = 0x6850F0 into a local result, remove
  the car (0x67D660), and store result × 1e−6 (0x908820, an unsigned 64-bit conversion) × the event
  laps (fimul) into both the banked total (+0xC) and the shown score (+0x130).
- 0x62B170: a driver entity with a driver row returns `ai_driver.Virtual_Performance` (through
  `driver.ai_driver_id`); without one (or for entity type 2) it returns 1.0.
- 0x6850F0: result 0 unless the car is in the race and +0xAB9 is set; else s = 0x67D6C0(car) and
  0x680B20(+0x20 base, s).
- 0x67D6C0: s = U(clamp(1 − (skill + var/2), 0, 1), clamp(1 − (skill − var/2), 0, 1)) with the
  object's own generator at +0xEC (`add ecx, 0xec` at 0x67D759, draw 0xA683B0: a + u·(b − a),
  u = 32 bits × 2^−32). The constructor seeds it with the clock × 1000 through the Knuth seeder
  0xA68440 (0x67D614..0x67D621). The race set-up builds one such object per race (0x679997 → race
  +0x23F4); the two other constructor calls (0x66B421, 0x66B741) are stack temporaries with their
  own generators, so no other system shares the stream (row 454).
- 0x680B20 with +0xAB8 = 0 (score formats; `time_based` is 0 for all drift formats [D]): result =
  (1 − s) · clamp(base/top_time_factor − base/base_time_factor, 0, DBL_MAX) + base/base_time_factor,
  in seconds, back to microseconds. The time branch (+0xAB8 = 1: base × a factor between 1 +
  0.05·(8 − n) and 1.15 + 0.0625·(8 − n) clamped to 1..1.4 and 1.15..1.65, n from two counts of the
  difficulty object) is overwritten by this branch in score formats and is not ported.
- vtable 0xCE87FC = {+0 0x6808C0, +4 0x67FF20 add, +8 0x67D650 clear, +0xC 0x67D660 remove, +0x10
  0x6850F0 result of one car, +0x14 0x685190, +0x18 0x67FFB0 (the lap estimate of a
  race's finalisation 0x90FCD0, also used by 0x63C830; ported, docs/RACE_RULES_RESEARCH.md "Lap
  estimator"), +0x1C 0x67D3A0 reset}.

**Data [D]** (`database.bin`, `local/race-rules/data/database.json`): career Drift Battle events
carry `100000,0,0,0`, career Drift GPs 650,000–2,000,000; the free-race pools carry per route
values, e.g. Drift Battle longbeach_cl 5,300,000, nurburgring_spr 4,900,000, istanbul_int
3,210,000, jarama 3,420,000; Drift GP longbeach_cl 1,890,000, nurburgring_spr 1,250,000,
istanbul_int 1,750,000, jarama 1,900,000 (53 drift rows in all, `virtual_race::DRIFT_POOLS`,
cross-checked against the decoded table by a script). `difficulty` rank 2 star 1 (ai_ratio 0.606,
the port's Normal): base_time_factor 43, top_time_factor 14, performance_variance 0.13.

**Interpretation [I].** A zero-score car gets a score between laps × base/43 (skill 0) and laps ×
base/14 (skill 1): on longbeach_cl, 2 laps, 246,500 to 757,100 points. The free-race base results
are the score scale the original expects of a drift event.

**Port** (`grid_tools::virtual_race`, F386): `DIFFICULTY` (24 rows), `DRIFT_POOLS`, `VirtualRace`
(`result`, `drift_score`), `micros`/`seconds`; `drift::Entry::finish_race(settings, (finished,
speed, laps), race, performance)` replaces a zero score and sets `estimated`. The results no longer
mark a `*`. grid-app and `grid-opponent-race` build the virtual race from the route's free-race pool
row of the event's format and the career rank 2 row of the AI difficulty's star level.
AUTHORED / [I]: the free-race pool (not the career event's 100,000) because the port's launch
options are free-race style; career rank 2 (the rank `flashback::AI_RATIOS` uses); the seed
0x5EED in place of the clock for the race's own MT19937 (`series::Mt`); the skill is the driver's own
`Virtual_Performance` from the installed database (`grid_tools::ai_skills`), a car without a driver
takes the local characteristics file's row or 1.0 (0x62B170 without a driver row), and the player
1.0. Routes without a pool row (Donington GP) estimate 0, as the original
without base results.

### 4.3 Flag touches and the collision filter (F367)

- `MultiRuntime::contact_impacts` returns each solved body record with what it touched
  (`Contacted::Prop(box)`, `Car(i)`, `Static`); the body-to-prop slots are recorded every tick.
- `drift::split_contacts`: a `close_drift_flag` box (the intact flag or a broken flag's static
  base) is a flag touch only (`Detector::touch_flag`: disarms the close-drift bonus) [I]; a car is
  no collision ([V] 0xA01910 guard); the rest gives the collision impact. A broken flag's pole is a
  phantom post (F509): a car that pushes it gets the original's 1e-6 contact as a flag touch
  (`MultiRuntime::touched_post`). grid-app and the headless tool use both.
- Road contact (F387) [V unless marked]: the listener 0x64D840 returns before the collision clock
  when 0x958310(other) is true, i.e. the other object's virtual +4 returns 11. The class whose +4
  returns 11 (0xAD9950) has vtable 0xD3A778, built by 0xAD9720 from the body factory 0xA73FD0
  (via 0xA75E40). The static loader 0x5BB180 calls that factory once per packed `qt_*.vcqtc`
  collision chunk (docs/GRID_POPULATION.md: the 245 Donington chunks). Two other listeners treat
  type 11 the same way: 0x5B5E90 skips it, 0x4022F0 skips its contacts with a normal Y ≥ 0.1. So a
  car body touching a packed track chunk (road, kerbs, verges) never fails a combo. The boundary
  sheet `boundarylines.cqtc` is shape kind 10 (docs/CQTC_BOUNDARY_CONTACTS.md) and keeps counting
  [I: its wrapper's type was not traced]; props and barrier boxes count.
- Port: `Contacted::Track` for records whose other token is a packed chunk (`Track::is_chunk_token`,
  chunk i = shape i + 1); `split_contacts` ignores it like a car; the solo world uses
  `Runtime::impacts_off_track`. Car physics is unchanged (the headless field state hashes are equal
  before and after); only the drift scores change. Headless 8-car BMW battles, 16,000 ticks
  (`local/drift-est/runs/base-*` against `road-*`): summed scores Istanbul 5,911 → 44,980,
  Nürburgring 47,297 → 64,381, Long Beach 1,875 → 2,566.

### 4.3.1 Close-drift flags outside the drift formats (F681)

[V static] Race setup 0x669700 reads the competition format enum (mode vf 0x80 result, +0x4C;
the name table 0xDB39CC, §1.1) and at 0x669C53 compares it with 2, 4, 3, 10 and 9. For those it
calls the collector 0x668670 (§2, the drift manager's flag list). For every other format it calls
0x62FEB0. That walks the level's entity instance list (world +0xBBFC, next +0xC4) and, for each
instance whose name (+0x20) contains `close_drift_flag` (strstr 0xA66880), calls 0x7D4B00. 0x7D4B00
frees the entity's physical parts (list +0x9C, 0x7C5190: the shape leaves the world through its
vtable, 0xA72A70, and the part's joint is released), its entity links (+0xA0, the bodies through
0xAD12B0) and its constraints (+0x94, 0x7D3130). `remove_joint` (0xAD9260) is the pool release
under all three. So in a race, a time trial, Touge, Demolition Derby and the test offers the flags
take no contact. Enum values 9 and 10 have no name in the table (two null slots after
`test_offer_speed_test`) [O]; no event reaches them [I].

Not established: whether the flags are still drawn in those events. 0x7D4B00 does not touch the
entity's render instance [O], so the port keeps drawing them, as static meshes [I].

Port: `Route::with_drift_flags` marks a drift-format event (grid-app `--discipline drift_*`,
`grid-opponent-race --discipline`). On any other route `entity_geometry::entity_in_event` leaves
the flag instances out of `Props::read_route` (no intact or damaged-base boxes) and out of the
breakable catalog `dynamic_props::Catalog::read`. Test
`close_drift_flags_take_no_contact_outside_drift_events` (Jarama 0, Yokohama Docks 0 and 1).
Before this change every race on the 32 routes with flags (Istanbul 1/3, Jarama 0/1, Nürburgring
0/1/3, Haruna 0, Okutama 1/2/4/5, Shibuya 0–3, Yokohama Docks 0–9, Long Beach 1/4, Washington 2/3/7/8) had
them as obstacles. The Yokohama Docks route 1 and 9 bases (bHeavy 2000) stopped race fields dead
(FIRST_CORNER_LIVE §13).

### 4.4 Routes (F367)

Launch options (`settings/drift-battle-*.ini`, `launchers/Play GRID Drift Battle *.cmd`, 2 laps, 7 AI cars as
`drift-battle.ini`): nurburgring_spr (route_1), istanbul_int (route_1), jarama_r (route_1),
jarama_gp (route_0). Headless 4-car drift battles on all of them and on the reverse layouts
longbeach_cl_r (Long Beach route_4), nurburgring_spr_r (Nürburgring route_3) and istanbul_int_r
(Istanbul route_3) load, lap and score (`local/drift-ai/runs/route-*.txt`, 16000 ticks): Istanbul
route_3 every car 1–2 valid laps (104–141 s), Nürburgring route_3 two cars 2 laps (113–122 s), one
stopped with wheel terminal damage; Long Beach route_4 three cars 1 lap (118–245 s); Jarama route_0
three cars 2 laps (96–106 s), route_1 three cars 2 laps, one with terminal damage at 0.13 laps.
Close-drift flags: 17, 11, 10, 16, 16. F436: the three reverse layouts are launch options too
(`settings/drift-battle-{long-beach,nurburgring,istanbul}-reverse.ini`, `launchers/Play GRID Drift Battle *
Reverse.cmd`, same field and laps). The event menu already listed them, because the Drift Battle
pool holds them and their tracks are surveyed.

### 4.5 AI drift quality (F389)

18 October 2026, Claude Code. Measure (AUTHORED, `grid-opponent-race` `drift_quality` lines): per
car, *spins* (body slip above 90° until it falls below 45°), *barrier hits* (a boundary or prop
contact above collisionThreshold with a mostly horizontal normal, a new hit after 1 s without one;
packed road chunks excluded) and *stalled seconds* (below 1 m/s while racing), counted from the
start line on. Headless 8-car BMW Drift Battles, 16,000 ticks, `local/drift-est/runs/road-*`
(totals over the field):

| Route | laps | spins/lap | hits/lap | stalled s | score sum | best |
|---|---|---|---|---|---|---|
| longbeach_cl | 10.5 | 25.1 | 5.6 | 544 | 2,566 | 1,156 |
| nurburgring_spr | 13.8 | 11.1 | 1.6 | 343 | 64,381 | 17,887 |
| istanbul_int | 14.6 | 12.0 | 2.0 | 316 | 44,980 | 28,835 |

Against the virtual race's scale (one Normal AI car on longbeach_cl ≈ 250,000–750,000 points for 2
laps, §4.2) the port's AI drift scores are one to two orders of magnitude low.

Checks against the original, none of which showed a port difference that a 1:1 change could fix:
- drive 0x783A10 and states 0x78B3C0 re-read: state grips, the state-3 angle window, the room
  limit and the state transitions match `drive_drift`/`next_state`.
- The state-2 gate "context +0x3C → +4 > 0": +0x3C is the published control packet (from
  [updater+8], slewed and clamped by 0x794310), so +4 is the previous tick's published brake [O];
  the port's `self.brake` matches (AI_RULES_RE_2026_12.md §4.3).
- Steering 0x77AC50 [V]: steer = |slip|·stSlideFactor + factor·(−ω·up) + G·heading error, the yaw
  term negated through the sign mask 0xCAF470; the port uses +ω·up (AUTHORED, docs/AI_DRIVER_PORT.md:
  "the yaw term sign (damping)").
  A private experiment with the sign flipped in drift and race alike made the fields far worse
  (spins/lap 12 → 52 at Istanbul, 25 → 67 at Long Beach, `local/drift-est/runs/yawflip-*`), so the
  port's angular velocity sign convention is probably opposite to the original's car-state copy and
  the effective law matches; the convention itself is not established. No change.
  **Settled in F391 [V]** (docs/AI_DRIVER_PORT.md, "Steering sign convention"): ω and up are the
  same body values in both; the original's heading error has the opposite sign and its publisher
  0x996240 writes +E30 = −steer. So the port's +ω·up equals the original, and the flip was
  anti-damping. The chaotic fields have another cause.
- Stalled cars: a spun car on the track scores recovery 11 against drift 12/13, so Drift wins; when
  `on_track` flickers at the limit Recovery re-activates (and resets, [V] 0x776990) every few ticks
  (car5 at Long Beach: 1,047 Recovery activations, 0.05 m/s for 170 s). Scores and activation
  semantics are the original's; the flicker came from the shared on_track test. F783 [V,
  disassembly; gate order from the data]: the original tests each wheel against two straight
  chords of the current link, the right track limit from its end gate back to its start gate and
  the left one forward (0x79B250, side test 0x7771E0; AI_AVOID_RECOVERY_RESEARCH §3.4); the port
  projected each wheel onto the line and compared it with interpolated limits. The port now uses
  the original's chords on the view's link, which the gate progress 0x793F60 keeps from the
  car's front point and the gate lines.
- Until F768 the touring BMW field used the `default` drift values (driftGripFront 10); the drift
  cars with the `drift*` classes race since F768 (§4.4).
F406 (docs/SERIES.md, collision floor lift): the port's car body floor sat 7 cm too low, so bodies
scraped the road. With the original's lift the Long Beach field spins far less (25.1 → 9.4 spins/lap),
Nürburgring and Istanbul about as before; scores differ (see SERIES.md).
The fields stay chaotic. Next candidates: a live drift trace of the original (not allowed in this
session: no input to the original), the car-state angular velocity sign, the drift classes.

**Drift-car field (F768) [V, headless].** `py -I tools/drift_soak.py OUT --field
cor,imp,mop,gto,soa,s15,rx7` on every Drift Battle layout of the original's pool that DRIG loads
(the 24 routes of §4.4), against the same run with the BMW field (`local/drift-soak/before`,
`after`, `after-w`; per-route rows in each `summary.tsv`):

| Field (24 layouts, 8 cars, 16,000 ticks) | laps | spins/lap | hits/lap | stalled s | cars with 2 laps | score median | p90 | best | sum |
|---|---|---|---|---|---|---|---|---|---|
| BMW stand-ins, `default` drift values (before F768) | 229.9 | 14.5 | 7.5 | 6,665 | 42 / 192 | 138 | 9,138 | 36,341 | 459,824 |
| the pool's drift cars, `drift*` classes (F768) | 352.3 | 1.6 | 1.3 | 1,433 | 159 / 192 | 55,343 | 147,492 | 360,256 | 13,641,692 |
| F768 code, props on (`local/drift-soak/before-props`, F783) | 361.9 | 0.6 | 0.7 | 556 | 168 / 192 | 52,102 | 145,270 | 292,702 | 13,414,878 |
| scaled joined props (`after-props`, F783) | 380.1 | 0.3 | 0.4 | 204 | 184 / 192 | 50,924 | 138,766 | 499,884 | 13,615,882 |
| and on_track on the gate link's chords (`after-gatelink`, F783) | 382.2 | 0.2 | 0.4 | 130 | 186 / 192 | 53,600 | 148,312 | 584,576 | 13,940,726 |

Every scored car is scored by the drift scorer (no estimates). With the drift cars the scores
reach the virtual race's scale (§4.2: 250,000–750,000 for one Normal car on longbeach_cl over two
laps; field best per route 34,704–360,256). F768's table ran without dynamic props, which
the soak now loads by default (`GRID_DYNAMIC_PROPS=1`, as grid-app). F783: Yokohama Docks
route_1's spins (8.9 per lap with props, 2 of 8 cars finish two laps) came from its 16 scaled
`close_drift_flag`s, which the port built at unit size (DYNAMIC_PROPS_RESEARCH, scaled entities);
with the original's scale it runs 0.1 spins/lap, 8 of 8 cars finish two laps. Washington
route_8's 2.7 spins/lap was a props-off artifact (0.0 with props). After F783 the worst route is
Shibuya route_2 (1.5 spins/lap, 51 s stalled, was 0.2 and 3 s with the old projected limits):
its drift line runs 0.7–1.4 m from the inner limit, so a drifting car's inner wheels lie on the
chord and on_track flips (AI_AVOID_RECOVERY_RESEARCH §3.4). F476's stall (recovery fires only against a frontal obstruction, score 0x78AB20) is
the original's rule and stays as is.

## 5. Order for the remaining disciplines

1. **Drift Battle completion**: AI drift behaviour, flag touches and the routes done in F367
   (§4.1, §4.3, §4.4); the result estimator (F386, §4.2) and road contacts (F387, §4.3). Left: the
   reverse layouts as launch options; a drift-class car or a live original trace to judge the AI
   (§4.5).
2. **Drift GP**: done as a free-race event in F388 (§7). Left: career rounds
   (`drift_gp_info.round`), the pre-results scene and rival intros.
3. **Circuit-race series on our tracks** — Pro Tuned and Touring done in F401 (docs/SERIES.md: all
   20 layouts, the original's free-race field, launchers); GT1/GT2/Le Mans cars load but are not
   raceable yet. Original note: (Pro Tuned, Touring, GT, Le Mans Series): only cars and the
   other route layouts (route_1–3 of our circuits, reverse routes). Needs: car generalization for
   more models (F338), random grid fill.
4. **Freestyle drift**: time-limited solo scoring with `ignore_progress` (+0x1C8 [I]); needs the
   Yokohama track (four arenas) — first Japanese track. Not cheap: every `Free_Drift` pool row is a
   Yokohama freestyle arena (route_3..6, 90 s career, 1,148,000 base result [D]); none of our tracks
   has one. Since F399 Yokohama loads (route_0 is the sixth circuit, docs/YOKOHAMA.md; a headless
   8-car Drift Battle runs there). F407: `discipline = drift_freestyle` in the app — the player alone
   in an arena for `time_limit` (90 s), race progress ignored ([V] the format sets drift settings
   +0x1C8 through the drift manager at 0x5F8705), no lap timing; all four arenas load and run to the
   limit and the drift results (docs/TOUGE.md §3). The [HUD](RACE_HUD.md) shows
   the time remaining on the same clock that ends the run.
5. **Touge**: Haruna point-to-point routes, two-run timing, touge.xml penalties and the alongside
   rules, midnight traffic; needs Haruna and Japanese cars, point-to-point lap timing. F407: Haruna
   drives start to finish in both directions (subroutes, open AI line, run timing; docs/TOUGE.md),
   solo, two-car and in the app (`launchers/Play GRID Touge Haruna.cmd`). [V] pro_touge sets the touge state
   0 and midnight_touge state 1 (random direction). F412: Pro Touge's two runs (run 2 reverse, slots
   swapped), the penalty windows and counts [V] and the results; who takes a penalty is AUTHORED
   (the alongside gate 0x6441B0 is not ported); traffic not ported.
6. **Demolition Derby**: Detroit stadium routes, stock car, flipped/wrong-way disqualification
   (demolition_derby.xml, 0x630BC0), DD results screen; needs Detroit and a stock car, robust heavy
   contact (soak). F399: every Detroit route loads; the stadium routes 8-9 lap solo (one valid lap of
   two, docs/TRACK_READERS.md §4). F421: the derby runs (stock car, not-moving and flipped
   disqualification [V], results, soak seeds 33..36; docs/DEMOLITION_DERBY.md); the AI's
   figure-of-eight/oncoming avoidance is the open gap.
7. **Le Mans**: Circuit de la Sarthe, LMP/GT field (`lemans_restrictions`), time-limited race type 3,
   class results, time of day and headlights; the largest asset and rendering step. F428-F430
   (docs/LE_MANS.md): the track races (route 0), race type 3 and the class results order,
   the 24 h field, the clock, daynight curves and headlight state; left: rendering the time of
   day (graphics), route 1, the career trigger.
8. Head-to-head and driver offers come with a career/front-end layer. F416: the career rules and data
   model are researched and ported as `grid_tools::career` (docs/CAREER_RESEARCH.md); no app front end yet.

## 6. Verification

- Unit tests (`grid_tools::drift`, 11 plus 2 asset tests): detector thresholds, close distance,
  single drift steps/ratings/bank, combos and short drifts, collision fail and cooldown (with the
  original's failed-drift carry-over), progress rules, close drift bonus and flag touch, battle
  multiplier and AI bias, race end banking/scaling/estimate flag, constructor defaults; asset tests:
  the shipped drift.xml equals the decoded values, the three drift routes have close-drift flags and
  Donington GP has none.
- grid-app: `drift_event` unit tests (HUD text, levels, grouping), post_race drift flow, and two
  release asset tests in `pause_menu::race_tests`: a one-lap autopiloted Drift Battle on longbeach_cl
  (BMW field) banks the player at the finish, goes stats → scoreboard → results, and classifies
  every car by score; a scripted handbrake turn in the BMW drifts (27°, 104 mph peak) and scores.
- Offscreen app runs with `settings/drift-battle.ini` (`local/disciplines/drift-battle-app.log`,
  `drift-battle-hud.png`): 17 close-drift flags, 8 cars, HUD panel in place.
- Pre-push checks (F362): 565 release workspace tests passed, 0 failed, 0 ignored; Clippy clean;
  solo identity aad9a07a…e41b; the 12-car headless race byte-identical to origin/main before the
  change; grid-soak quick 20/20.

## 7. Drift GP (F388)

18 October 2026, Claude Code.

**Observations.**
- [V] The drift entries exist for format enum 2, 3, 4 (0x5F4E60); the scorer's battle flag is
  format 2 only, so a Drift GP scores without the position multiplier.
- [D] `ai_driver_config.xml` `drift_grand_prix` (and `drift_freestyle`): `<behaviour
  default="false">` with only `behaviour_controlled_stop` on, every other behaviour off.
  `ai_choreographer.xml` puts drift_grand_prix in a set with drift_freestyle and pro_touge (manager
  on, no conveyor or race-start factors).
- [D] Free-race Drift GP pools hold 2 cars on every route except Okutama (8), with their own base
  results (§4.2). Career Drift GPs (world_drift, Lng_Beach_battle, yokohama_drift, drift_gp_inter,
  downhill_drift) run on Yokohama, Washington, Okutama, Shibuya and Haruna only.
- [D flow.bin] Pre-race `c_pre_drift_gp_place_vehicles` (`state_drift_gp_pre_results`), the
  results through `end_race_prepare_retire_event` → `state_drift_gp_pre_results` →
  `drift_results_sequence` (a StateRaceIntroDrift scene with two drivers' wheel locks) and a
  `c_full_drift_gp_next_round` → `next_race` path for the rounds. `drift_gp_info.round/track_type/track_name` (0x5A0CC0) and the rival
  intros `DriftGPIntro_Kazuhiro/Nobushige/Madoka/Youichi` are front-end/audio.
- [V] 0x64D940 gives every car still unfinished with a zero shown score the virtual race's
  estimate.

**Hosted Race Day ([F1610](../log/F1610.md)).**
The personal scoreboard and field table have different actions. In Race Day,
`0x54D660` routes Drift GP Continue back to the garage after either finish or
retirement. GP also offers Restart Race. Freestyle and Battle Continue opens
the field table, where Restart Race is available. Both screens offer Replay
only when a recording exists. The field table has no Exit action.

For solo events, choose the named opponents once from the selected pool.
The GP presentation uses the last of those opponents. The results roster
uses the same drivers and liveries. The player's score is banked on retirement;
the virtual rivals receive estimates using their own performance values.
Freestyle's configured minutes scale those estimates (`0x647250`, `0x640D90`,
`0x683980`) separately from the player's timed run. They are neither a lap
target nor a multiplier on the player's score.

**Interpretation [I, supported by the AI config and the race end].** In a Drift GP the player
drifts alone; the rivals do not drive (every behaviour off) and their results are the virtual
race's estimates at the race end. Where the original keeps the rivals' cars (parked for the
pre-results scene, or on the grid) was not traced.

**Rows 54 and 68 (F1338).**
- [D flow.bin] A Drift GP start runs the flow's `startseq` state like every race start, so it
  has the start lights; the port now gives the drift events the shared start-light sequence time
  (`StartSequence::seconds`) instead of the 3 s countdown.
- [D flow.bin] Rounds: `c_full_drift_gp_next_round` → `next_race` loads the next event of the
  career GP. **Settled [D database.bin]:** all five career Drift GPs (events 12, 21, 37, 46, 59;
  format 4, points table 6) have `num_competitions` 1, so shipped data never takes the round
  path; the port's generic round chain (`next_round`) would serve a multi-round GP anyway. Event
  59 draws its one race from a pool of four Shibuya routes (route_0 and route_1 2 laps, route_2
  and route_3 3 laps, each with its own base result).
- [D database.bin] The career does not offer Drift GPs at all: `career_screen::offers` keeps
  competition format 1 only, which also leaves out demolition (2), drift battle (3), drift
  freestyle (5) and the touge formats (6, 7). Career events by format: 58 single race, 5 Drift
  GP, 3 drift battle, 2 pro touge, 1 midnight touge, 1 demolition, 1 drift freestyle. Backlog
  row 182 carries that gap.
- **Row 182 ported (F1370).** The career now offers these formats
  through the free-race disciplines (CAREER_SCREEN "Career profiles by format"). A career Drift
  GP or freestyle takes the event's drivers as its virtual rivals: up to 20 cars, named on the
  results screen. Their base result is the sum of the race's `base_results`, in place of the
  route's free-race pool. Settings: `[drive] drift_rivals` and `drift_base_result` (SETTINGS).
  62 of the 65 career events are offered; Lng_Beach_battle, pro_am_drift_bat and
  prototype_series lack runnable layouts (Washington route_3/8, Detroit route_0; rows 41, 82).
- [D flow.bin] Pre-race, in career and free race: `c_pre_drift_gp_place_vehicles`
  (`state_drift_gp_pre_results`, StateDriftGPPreResults) places the cars, then
  `c_pre_drift_intro_audio_start`. Post-race: `c_post_drift_gp_set_audio_intro` (Intro audio
  mode) holds `c_post_drift_gp_pre_results_sequence` (StateDriftGPPreResults) →
  `drift_intro_copy_game_pps` → `drift_intro_enable_blur` → `c_post_drift_gp_results_sequence`
  (`drift_results_sequence`); `complete` goes on to `c_post_post_drift_audio_endofrace`, `loop`
  back to the pre-results state.
- [D states.bin] `drift_results_sequence` is one of six StateRaceIntroDrift scenes
  (`race_intro_drift`, `race_intro_dd`, `race_intro_driver_offer`, `drift_results_sequence`,
  `head_to_head_results_sequence`, `touge_round_2_results_sequence`). Its parameters:
  `results_sequence` true, crowd back offset 2000, scene offsets back 530 / side 115 / up -20,
  zoom 0 (speed 0.04, random rate 10), target vertical offset 60, target magnet speed 5, max
  fraction 0.6, revert time 5 s, points count-up 5 s, pre-fade timeout 2 s, result text delay
  1.2 s, score count delay 1 s, locked timestep 0.0333 s, driver 1/2 wheel locks -0.9/0.8,
  momentum transfer ×7, smoke emitter rate 2. The scene's methods are traced below (results
  scene, [F1398](../log/F1398.md)).
- [D 0x5A1BD0] Rival intros: StateRaceIntroDrift (vtable 0xCDB7D0, stored by 0x5855F0 and
  0x58D3D0) has at slot 3 (0x5A1BD0) a choice of front-end cue by the shown driver's id (record
  +0x18): 24 `DriftGPIntro_Youichi`, 26 `DriftGPIntro_Nobushige`, 27 `DriftGPIntro_Kazuhiro`,
  455 `DriftGPIntro_Madoka`; with no named cue (and 0x5A13A0 false) the generic `DriftGPIntro`.
  Another branch plays `TougeIntro` (0x4F1390) or, for discipline 2, `DemoDerbyHighlight`
  (0x5A2636). Before all of these, and in the grid
  intro too (0x59E021), an own event with the head-to-head flag (0x637930) takes `Ravenwest_H2H`
  (0x5A24AE; heard in the port since F1766). Each goes to 0x47B0A0 on the
  object at game +0x50 [I: the cue player]. [D database.bin] The four drivers (Imamura,
  Kumakubo, Tanaka, Hara) start in career Drift GPs 12, 37, 46 and 59 only, so the named intros
  belong to the career GP of row 182. [V] The cues are speech events in
  `audio/audioEventSpeech.bin`, category `01_grd_highlights`: four recordings for `DriftGPIntro`, one
  for each named cue, five for `TougeIntro`, four for `DemoDerbyHighlight`. 0x47B0A0 asks the speech
  system for them (0x445220). Port: `speech_sound::IntroVoice` plays the Drift GP and Touge ones
  since a137ee25d, and the demolition line with the derby scene below. Where the parked
  rival cars stand was not traced.
- **Demolition Derby intro (row 568, F1742) [D static, D states.bin].** Career only. The scene is
  `race_intro_dd`, the same class: camera 9 m back, 2 m to the side and 0.6 m up from the pair,
  aim lowered by 0.4 m, no zoom, pre-fade 1.1 s. 0x5A1BD0 opens it with `dd_intro_reveal` for
  discipline 2 (0x5A28CA); `reveal_end` starts the ordinary `drift_intro` (0x59D5DD), with its two
  name magnets. It stages no cars (0x5C54D0 is not reached), so the field stands on its grid.
  For discipline 2 the camera placement 0x5986F0 takes grid cars 0 and 1 (`race_car_by_grid_index`
  0x4E1030, at 0x5987B2), the front row, wherever the player starts. Port: `Intro::Derby` with
  `drift_stage::front_row`.
- **Derby intro in the original [V, 23 December 2026, one run of the research copy].** Race Day
  links past the intro, so two links of `system/flow.bin` were changed in the research copy
  (`demolition_derby` -> `f_pre_dd_intro_audio_start`, `regular_race` ->
  `f_pre_race_intro_audio_start`); the career event itself was not reached. On both stadium
  routes, screen shots every 0.2 s show:
  - the front row filmed from the opening (about 2 s) to the fade about 6 s later, with the player
    tenth and fourth on the grid;
  - **no driver panels**: 0x59D050 leaves them out for discipline 2 [D], and the clip lights only
    `drift_gp_info`. The port shows none either;
  - the title `SINGLE RACE` / `DETROIT` / `DEMOLITION DERBY` (`drift_gp_info.round`, `track_name`,
    `track_type`) rising from the lower edge during the opening and gone when the approach starts.
    The port draws it too (row 613; FRONT_END_FLOW.md, "The title and the introduced car's panel");
  - a somewhat brighter opening: mean picture level about 138 of 255 against 108-122 later on
    Stadium Long, 122 against 107-124 on Stadium Short.
- **Car placement traced (F1370) [D static].** StateDriftGPPreResults
  (name 0xCDE28C, type 0xE5CCC8 registered at 0xC752F0, vtable 0xCD9A10, factory 0x5AA560) has
  one own method, slot 3 = 0x58B460 (enter, after the base transition enter 0x479F60):
  - it takes the current event (mode object 0x640020, vfunc +0x80) and walks a nested list of it
    (outer count/get vfuncs +0x24/+0x28, inner +0x5C/+0x60), keeping the last entry whose +0x1C
    is not 2 [I: the event's drivers, 2 = the player];
  - it then calls 0x5C54D0(entry, 0) on the race-intro object.
- 0x5C54D0 [D]:
  - with argument 0 it acts only when the current event's +0x38 +0x10 is 3 (vfunc +0x84 then +0x7C);
  - it finds the car whose driver (+0x68) is that entry (0x9AD030 count, 0x9EE370 car by index);
  - it calls `select_race_grid_group` 0x914560(5, 0, 0, 1);
  - it places the player's car (0x9EE380(0)) in slot 0 (0x915AB0) and the found car in slot 1.
- Grid group type 5 is `drift_intro` in the start-type table 0xD0E3E0 (1 `start_standing`,
  2 `start_rolling`, 3 `start_test_drive`, 4 `start_midnight_touge`, 5 `drift_intro`).
- [D data] 84 of the 97 shipped `grids.pssg` hold a `grid_drift_intro_*` group, on every drift
  location (Haruna, Okutama, Shibuya, Yokohama, Washington, Long Beach, Detroit and others). So
  the rival's "waiting spot" is slot 1 of that group, beside the player in slot 0. The same state
  runs before the race (`c_pre_drift_gp_place_vehicles`) and after it, so the intro and the
  results scene stage the player and one rival on these two slots.
- Of the StatePostRaceMoveCamera states, only `ko_screen_camera_instant` sets
  `use_drift_slots`, so the generic Results camera does not use this group.
- **Results scene traced ([F1398](../log/F1398.md)) [D static].** StateRaceIntroDrift (vtable 0xCDB7D0):
  0x57DCF0 loads the parameters (flags `results_sequence` +0x178, `head_to_head` +0x179,
  `driver_offer` +0x17A, `touge_round_2` +0x17B; the scene offsets +0x168..+0x170, the count-up
  and delay times +0x194..+0x1B8, the wheel locks +0x1C4/+0x1C8); 0x5A1BD0 enters; 0x59D220
  updates; 0x59D4F0 handles the scene's cues; 0x598180 tears down.
  - Opening clip [D 0x5A1BD0]. Pre-race: `shibuya_drift_intro_reveal` on the track `shibuya`,
    `haruna_drift_intro_reveal` on `haruna` only with Midnight's touge state (0x4C8AC0 record
    +0xC == 10, or touge state 2 or 3), otherwise `drift_intro_reveal`. Results:
    `drift_results_intro_shibuya` for "Shibuya" with a capital S, which the case-sensitive
    comparison 0x48E4C0 → 0xA66720 never matches on the lowercase track names [I: unreachable],
    `drift_results_intro_haruna` under the same Haruna condition, otherwise
    `drift_results_intro`. All clips are in `fePersistentDatabase.pssg`. The clip's `material` cue names
    the light of the drivers' panels: `race_intro_haruna_dark_drift` in the Haruna clips, else
    `race_intro_shibuya_drift` [D: data]. Port: `reveal::results_clip`.
  - Cues [D 0x59D4F0]. `reveal_end` starts `drift_intro` (or `driver_offer_intro`) before the
    race and `drift_results_loop_1` after it; `1st_driver` / `2nd_driver` send the look-magnet
    message, not the panels, as was noted here first: before the race to the rival's and the player's car (0x599650,
    with no strength in the shipped states),
    after it to the middle between the two cars at half the panels' height (0x599820); `end` arms the pre-fade hold before the race
    and starts `drift_results_loop_0` after it; `loop_end` flips +0x180 and starts the other
    loop, so the two results loops alternate until the scene leaves.
  - The look at the pair [D 0x599820, 0x471A00, 0x47DCC0; V recorded 27 December 2026]. The point is the
    middle between the two bodies, half of `info_glyph_height` above it, moved onto the sphere through the
    clip's target around the eye. The target goes `target_magnet_max_fraction` (0.6) of the magnet's cubic
    towards it, which is 56 percent of the way, and is there after 3 s of `target_magnet_speed` (5 s). Every cue starts the look
    anew at rest, and what the last one had moved goes back in a straight line over
    `target_magnet_revert_time` (5 s). The shipped clips fire at 0, 4 and 12 s, then every 8 s. Port:
    `Reveal::look_at_pair`, for all three results states.
  - Head-to-head [D 0x599A30, V recorded 27 December 2026]: `head_to_head_results_sequence` with the
    same clips on the pair's grid, the two cars that raced and their names and teams. Nothing counts
    up: after 1 s both race times stand there, `--:--.--` for a driver without one; 3 s later
    `drift_results_winner` and `drift_results_loser`, or `net_lobby_status_retired` for a loser who is out,
    and 4 s after that the scene leaves. A drift one shows points
    instead [I: the function's discipline 3 branch]. Every staged scene comes after the statistics
    and leads to the replay; a head-to-head's replay ends the race without a results board
    (`c_post_post_replay_current_event_type_decision`), a Drift GP's opens the scoreboard. A driver who
    retires from the pause menu gets the ordinary results. Port: `Kind::HeadToHead` in
    `post_race/drift_scene.rs`, for the career's head-to-heads. A Midnight Touge links to the same
    scene and also ends after its replay (`c_post_post_touge_stats_decision`,
    `f_post_post_touge_stats_decision` and the round decision's `midnight` link [D]). Recorded in the
    career on 30 December 2026 [V]: one run, the statistics with the time difference (`+02.09`), the
    scene with both times (01:27.38 and 01:29.47) and then WINNER and LOSER in their place, the
    replay, the knockout tree and the event's standings; no results table.
    The port does the same in the career and in Race Day (the career runs format 7 as a Midnight
    Touge since [F2123](../log/F2123.md)). Its statistics are
    `post_race_stats_touge`: the place and the time difference. The `midnight` link also stands
    behind a retirement and a race without a replay, so a Midnight has no results table at all [D].
  - Results timing [D 0x59D220, 0x599A30]. After `pre_score_count_delay` (1 s) the player's
    drift score and the rival's count up on the panels `C.pre_race_info_1.left` /
    `C.pre_race_info_2.right` over `points_countup_time` (5 s, at the larger score's rate); 1.2 s
    (`pre_result_text_delay`) after both are done the panels `win_lose` / `win_lose_1` show
    `drift_results_winner` / `drift_results_loser` with the cue `drift_results_winner`; after
    `pre_fade_timeout` (2 s) with the cue player idle the scene exits through 0x476890(2, 0),
    about 9.2 s in all. Continue (action 0x25) first finishes the counts, then exits.
  - Parked rivals [D 0x603420, 0x5BF620]. The race's other drivers are added with status 4 and
    hidden through 0x9DE090(0) while the pair is staged; teardown 0x5BF7E0 restores the
    standing grid.
- **Port.** One shared path for every Race Day Drift GP, built on the pair staging of
  [F1385](../log/F1385.md) (`race_start::drift_stage`: the type-5 pair or its standing fallback,
  the player's display pose on slot 0 and the event's last rival as a display-only car on slot 1,
  outside the live solo field):
  - Before the race, `race_intro_drift` opens with the clip choice above
    (`reveal::drift_reveal`: `shibuya_drift_intro_reveal` on `shibuya`, else
    `drift_intro_reveal`) ([F1398](../log/F1398.md)). The rival's intro cue is chosen by `rival_intro_cue` from the
    rival's driver id and logged on the stage's ready line (`race_start_drift_stage event=ready …
    cue=…`). With audio enabled, `speech_sound::install_intro` selects one of the
    cue's variations in `audioEventSpeech.bin`. The voice reports `speech_intro`
    play and completion; the intro waits for the voice for at most ten seconds.
  - In Race Day an accepted finish shows Stats before `Stage::DriftScene`;
    retirement enters the staged scene directly. The scene
    (`post_race/drift_scene.rs`, [F1398](../log/F1398.md)) brings back the same pair (the player's pose on
    slot 0 through `ShownPoses.stage`, the rival's car shown on slot 1), and the camera plays
    `drift_results_intro` and then the loops as their cues start them (`reveal::turn`). The
    shipped `drift_results_intro` drains at once (`durationOverride` -1): it jumps to frame
    43.67 and fires `1st_driver` and `reveal_end` together, so `drift_results_loop_1` opens the
    scene [D: data]. The timing and Continue follow 0x599A30 / 0x59D220, and the scene logs its
    beats (`drift_scene=start|Counting|Counted|Result|Done`, with the counts and the winner).
  - Counters and sounds ported ([F1423](../log/F1423.md)): `drift_scene::Counter`
    counts both scores in float at the larger score's rate, starts each side's tick loop when
    it first moves, and stops it with the finish tick; Continue finishes both. The result
    plays the stingers from both panels' `show_winner_loser` `sfx` keys (`hud_sound::Message::Sample`,
    `hud_audio::Player::play_named`). Career Drift GPs stage their last field driver
    (`[drive] drift_rival_car` / `drift_rival_livery`, written by `with_competition_format`); a knockout also
    loads the rivals of its later matches (`drift_later_rivals`, CAREER_RESEARCH.md 17.3).
  - Both the intro and the scored scene use world-space driver panels
    (`post_race/drift_scene/panels.rs`); the latter animates the result text.
    The Midnight reveal selection is described in [the start flow](FRONT_END_FLOW.md#race-day-first).
    Android runs neither scene (the
    `drift_gp_start` gate keeps its cfg until a phone check).
  - The pair's signed `driver1_wheel_lock_value` and `driver2_wheel_lock_value`
    travel with the displayed body poses. The scene can therefore turn both
    front wheels without affecting steering input, the physics state or replay
    samples. The display-only rival uses its own wheel anchors and maximum
    steering angle. A missing lock leaves the car's steering alone. [I] The
    renderer treats each value as a fraction of that car's full lock and uses
    its track width and wheelbase to give both wheels a common turning centre.
    The precise conversion in the original is unverified.
- **Results scene: panels, counters and sounds (traced statically after F1398; counters,
  sounds and career staging ported since F1423; the panels since F1610).**
  - Panels [D 0x5A1BD0, 0x58C150, fePersistentDatabase.pssg]. The scene reuses the pre-race info
    panels: `prerace_info_left_root` (#AnimSet!156, magnet `pre_race_info_1.left`, the player) and
    `prerace_info_right_root` (#AnimSet!155, magnet `pre_race_info_2.right`, the rival). Each has
    the texts `name`, `team`, `car`, `grid`, `win_lose` (the winner text) and `win_lose_1` (the
    loser text) and a particle effect. 0x5991C0 places each panel beside its car
    (`info_glyph_height` +0x160 above the ground, `info_glyph_sideways_offset` +0x164). So the panels are world-space and follow the staged cars,
    not fixed screen positions.
  - Counters [D 0x5A1BD0, 0x49E220, 0x49E2F0, 0x49E510, 0x4A0F50]. Enter creates two 0x18C-byte
    counters (ctor 0x49E220) bound to the texts `C.pre_race_info_1.left.name` (+0x50, the player)
    and `C.pre_race_info_2.right.name` (+0x54, the rival), so the counting score replaces the
    driver's name on each panel; the number format is 3 when +0x17B is set, else 1. 0x599A30
    queues one rate command on each (0x474C00: target = the score, rate = the larger score /
    `points_countup_time`), so both count at the same rate and the smaller score stops first.
    Tick 0x49E2F0 adds `(int)(rate × dt)` per frame and clamps at the target; reaching it calls
    finish 0x49E510. The truncation to int each frame makes the count frame-rate dependent; a
    port counts in float (intended behaviour, not the CPU-dependent quirk). Continue calls
    0x4A0F50 on both counters: it sets each to its target and runs finish, so a press ends both
    counts at once.
  - The rival's score [D 0x4D9AB0]. It walks the event's driver records and returns the score of
    the last one that is not human (record type != 2), the same rule as the staged rival
    (0x58B460). In the port that is the last virtual rival of `DriftEvent` (`entries.last()`),
    which `drift_stage` already stages.
  - Sounds [D 0x5A1BD0, 0x49E2F0, 0x49E510, 0x429570, 0x4282B0; FEMappings, CMSamples]. Each
    counter has a loop and a finish sound: the player's `raceout_drift_tick_loop_r`, the rival's
    `raceout_drift_tick_loop_l`, both finishing on `raceout_drift_tick_finish` (the rival's
    finish is empty when +0x17B is set). The loop starts once, when its counter first moves; the
    finish stops the loop (0x429570 → 0x4282B0: the first polyphonic HUD slot playing that
    effect, no fade) and plays the finish tick once. In a race the names resolve to the `low_`
    effects (docs/AUDIO_RESEARCH.md §51). The winner/loser stingers (`out_winlose_pre`,
    `out_winlose_wha`) are `sample` keys of the `show_winner_loser` animation, not code calls.
    `driftResultsAmbience` (0x47B0A0) is a speech request with no event in the shipped data, so
    it plays nothing.
  - Port design. (1) `hud_audio`: the five raceout cues, `Player::stop(cue)` with the 0x4282B0
    rule and a named play for animation samples; `hud_sound` sends play/stop orders on its
    channel. (2) `drift_scene`: a float `Counter` per side (start, target, rate, loop-started,
    finished) that yields loop-start and finish events, with `press` as skip-to-end. (3) The
    panels: two world-space text panels anchored over the staged cars' poses, drawn with the
    shared OSD glyph path (`results_art` / `osd_glyph`), with the winner/loser strings
    `drift_results_winner` / `drift_results_loser` and `show_winner_loser` driving their reveal
    and the stinger samples. (3) also closes a general gap: front-end animation `sample` keys
    are never played anywhere in the port (`osd::Cue` ignores the attribute).
  - Career and Android staging [V: code]. Desktop Career can pass the last
    field driver's car and livery to `drift_stage::prepare` through the
    profile. Android: no reason for the original exclusion is
    recorded in F1385 or its commit. The staging loads one more full car (the rival's NED and
    runtime) and plays the cinematic cameras; enabling it needs a phone check of memory and
    frame rate (row 85, the 40 FPS goal), not a code change beyond the gate.
- [V] `drift_message` is the 5 s handbrake hint of drift formats 2–4 (docs/RACE_HUD.md; ported, F1678); the
  battle position multiplier of format 2 has no writer found outside the scorer.

**Port.**
- `[drive] discipline = drift_grand_prix` / `--discipline drift_grand_prix` (laps, no opponents):
  the solo run with the time-trial event (the start-light sequence since F1338; before it a 3 s countdown) and a
  `DriftEvent` of one car on the track plus the pool's other cars as virtual rivals (Long Beach:
  1); the player's race progress comes from a one-car `Standings` on the reset line; impacts from
  `Runtime::impacts_off_track` (no flag touches in the solo world, AUTHORED); at the finish the
  player is banked and every rival estimated (with its driver's own skill, 1.0 without a driver).
- Race Day: the scored scene leads to automatic Full Replay when a
  recording exists, then the personal scoreboard. Continue returns to
  the garage without a field table. Use `tools/race_day_window_check.py`
  with `--drift-gp finish` or `--drift-gp retire` and `--check-audio`.
- `settings/drift-gp.ini` and `launchers/Play GRID Drift GP.cmd`: longbeach_cl, 2 laps (career Drift GPs
  run 1–3 laps [D]).
- `grid-opponent-race --discipline drift_grand_prix` runs one car (an AI drift driver with the
  drift_battle config stands in for the player, AUTHORED) and estimates the rivals.
- Race Day's intro stages a car from the virtual field and draws the
  player alongside it; both poses are released before the normal solo
  start. See [the start flow](FRONT_END_FLOW.md#race-day-first).

**Cars and setups (F783) [D, static].** The free-race `drift_gp` pool holds the same seven
drift cars as `drift_battle` (cor, imp, mop, gto, s15, rx7, soa), and `Free_Drift` the same seven;
all are raceable (asset test `drift_pools_hold_the_drift_cars`). The event menu now offers each
pool's raceable cars for Drift GP and Freestyle through the same `Series::raceable_cars` path as
the Drift Battle (F768), and both launchers drive the Silvia (s15, AUTHORED choice from the pool).
No separate drift setup was found. Race setup `0x5F8940` calls `0xA100A0` with either
a supplied player block or a null block. Both branches call `0xA0E880`. With no source,
`0xA0E880` fills the sliders with 0.5 and applies the car's default setup
`0x9C3C30 → 0x9E5680 → 0x9C32F0` (see [SERIES.md](SERIES.md)). The supplied-block
branch passes its `+0xB0/+0xCC30` sub-blocks; the repair and re-attach paths
also use them (see [MECHANICAL_DAMAGE.md](MECHANICAL_DAMAGE.md)).
Both constructor branches clear the [tyre warm-up grip enable byte](WHEEL_HISTORY.md#ordinary-races-versus-drift).
No drift-mode override was found. The port applies the downforce part of the shared setup
(`standard_car::apply_default_downforce_setup`, F420) and the wheel records
(`apply_default_wheel_setup`, F447), for all cars alike.

**Checks.** Unit test `a_drift_gp_estimates_its_virtual_rivals_and_ranks_them`; headless runs
`local/drift-est/runs/gp-*` (longbeach_cl stand-in 1 point against the rival's 262,259; istanbul_int
11,760 against 242,832; nurburgring_spr 8,588 against 173,452; jarama_gp 43 against 263,647); an
offscreen app run of `settings/drift-gp.ini` (`local/drift-est/gp-app.log`, `gp-1500.png`: heading
"drift gp", HUD "Total 0", `drive_drift_event version=2 discipline=drift_grand_prix ... rivals=1
... base_result=Some(1890000.0)`). A full app Drift GP to the results screen was not run (the solo
run has no autopilot). Since F1398 a solo scripted run has
one (`drive_tick::SoloPilot`), and `tools/results_window_check.py --drift-scene` drives a Drift GP
from the menu through the results scene to the stats and the drift scoreboard (yokohama_docks
route_0: scene start → Counting 1.0 s → Counted 6.0 s → Result 7.2 s → Done 9.2 s).
