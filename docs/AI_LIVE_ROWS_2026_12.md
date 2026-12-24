# AI live rows: overtake, recovery, race manager and standstill look-ahead (December 2026)

One live capture of the original game answers CAPTURE_BACKLOG rows 2, 10, 12 and 15 and is
compared with the port (2026-12-12, Claude Code). Observations are marked [O] (read from the
capture), interpretations [I].

## 1. Capture

- Original: the research working copy `grid-compat\grid.exe` (SHA-256 b1da1b2d9469fb0c…), never the Steam
  reference. Race Day, Milan route 0, 12 cars, 3 laps, the mixed BMW/Lacetti field of
  FIRST_CORNER_LIVE §8. The player car (driver 0, back grid slot) stays parked on the grid and
  retires at 36.6 s. Menu input through the timed AHK macros (`tools/run_grid_macro.ps1`); the
  GRID user folder was snapshotted and restored hash-identical afterwards.
- Sampler: `tools/capture_grid_ai_rows.py` (new). It reads, once per physics step, each
  driver's request, view, behaviour vector, current behaviour object, the 21 driver tests, own
  car state, published vehicle inputs, catch-up torque factor, gear, wheel grip factors and
  pose, plus the race manager (+0 .. +0xC00) and its running event. The process is opened with
  read rights only. The manager is the one start controller whose +0xBF8 holds 1.05/1.25.
- Run: 43,675 records over 520 s (about 84 per second). The go is at 16.59 s after the first
  record; the first car finishes at about 364 s, after which the AI cars cruise.
- Evidence (private, ignored): `local/driving/ai-rows-20261212/` — `race1.bin.z`, `race1.json`,
  the decoded `race1.dec.tsv` / `race1.mgr.tsv`, `race1.beh.txt` (behaviour changes),
  `pacing_changes.txt`, the port runs `port*.{field,pacing}.tsv`, `port*.beh.txt` and the
  comparisons `port*.compare.txt`.
- Test slots: the 21 test pointers at driver+0x3EA0 are indexed by test type
  (AI_OVERTAKING_RESEARCH §4 table) [O: slot k holds the test whose +4 type is k; slots 9, 13
  and 20 (draft, block, drift) are empty on this circuit]. "Fired" below is test +8.

## 2. Row 15: standstill look-ahead (Milan grid)

[O] From 10.7 s to the go every AI car stands still with steering 0. The look-ahead settles at
5.003 m (8.645 m right after the restart), and the planned offset equals the car's own offset.
The heading error to the look-ahead target, by grid slot (d1 front … d11):

| Slot | d1 | d2 | d3 | d4 | d5 | d6 | d7 | d8 | d9 | d10 | d11 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Original (°) | −1.56 | −2.17 | −3.63 | −5.73 | −0.32 | 2.95 | 4.14 | 5.46 | 7.04 | 6.70 | 4.22 |

Port (`grid-opponent-race` with the same field and grid, `local/driving/ai-rows-20261212/run_port.ps1`;
heading error from the `h` field of the behaviour column):

| Slot | d1 | d2 | d3 | d4 | d5 | d6 | d7 | d8 | d9 | d10 | d11 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Port (°) | 1.89 | 2.92 | 4.07 | 5.90 | 0.74 | −2.23 | −4.01 | −5.44 | −7.16 | −6.76 | −4.47 |

- [O] The port's look-ahead at a standstill is 5.00 m too, and its steering before the go is 0.
- [O] The magnitudes agree within 0.75° slot by slot; the signs are opposite.
- [O] The sign is a convention, not a mirrored target. Over the race the original's view+0x64 has the
  opposite sign to its published steering in 71% of samples with |error| > 0.02 rad. The port's
  heading error (`atan2(right, forward)`, target to the right positive) has the same sign as its
  steering in 91%. So the original stores the error target-left-positive.
- **Verdict: row 15 matches.** The earlier gap (≥ 12° in the port against about 4°,
  FIRST_CORNER_LIVE §8 finding 5) no longer exists on current main.

## 3. Row 12: race manager in a paced race

[O] Race start: at the go every AI car gets B = 1 (race-start corner floor) and torque factor
1.05; B returns to 0 between 1.3 and 5.9 s after the go.

[O] Conveyor (A = drv+0x3154, backwards flag drv+0x316C), two slots active at a time:
- d3 (front third) drops back at 3.2 s after the go (A 0.7, backwards), reaches its target at
  28.3 s, is pushed forward with A 1.1 from 39.2 to 340.6 s, then A 1.0, and drops back again
  (0.7) from 357.1 s to the end.
- d9 (back third) is pushed forward (A 1.1, torque 1.1) from 11.0 s, A 1.0 at 152.3 s, drops
  back (0.7) from 169.7 to 202.0 s and is pushed forward again 0.1 s later.
- [I] A new threshold is drawn at each 2/4 → 3/1 transition (0x403E20 calls 0x4027B0, own race
  distance + random(cfg+0xC, cfg+0x10)); the 0.1 s gap is a small draw.
- Later torque factors of 0.45–0.53 are the catch-up factor against the parked player far
  behind, times A (0.7 × 0.45 ≈ 0.317 observed).
- Grip factors 1.0–1.5 (1.25 while race-start distance 2, then 1 + off-line assist).
- After the finish d4–d11 briefly set the backwards flag with A 1.0 [I: lapping yield].

[O] The manager's trigger and event block stays 0 for the whole race: no choreographed mistake
was armed. [I] The choreographer arms its windows on the **player's** race distance
(AI_MISTAKES_PACING_RESEARCH §2.6: window start ≥ min_distance 400 m) and selects cars ahead of
the player; with the player parked on the grid no window opens. The mistake half of row 12
needs a capture with a driving player.

Port (`grid-opponent-race`, same route and field, car 11 parked as the reference):

- [O] Race start (baseline run port1): B = 1 and torque factor 1.05 on
  every AI car, as in the original, but from tick 0, before the go. The original keeps B = 0 and
  torque 1.0 until the go. This was only the diagnostic
  runner under `GRID_GRID_HOLD`: the game skips the manager while the grid is held (F336), and
  the runner does so since F1694.
- [O] **Confirmed difference.** The port's manager ran only while `cars[reference].racing`.
  The parked reference car 11 retired at tick 1251 (5.9 s after the go), and from then on the
  conveyor, the race-start factors and the lapping yield froze: car 10 kept A 1.1 for the whole
  race, no other slot ever woke. [V] The original's tick 0x4093B0 tests only the enable byte
  +0xBDD and the race clock (timer object +0xBD8), never the reference car's status, and in the
  capture its conveyor and lapping yield ran for 450 s after the parked player retired.
- Ported (F1381): `ai_pacing::tick` runs while any car races
  (`manager_ticks`). Rerun port2 (`gor-fix.exe`):
  - [O] car 10 forward with A 1.1 from 5.3 s (target place 2), car 3 back with A 0.7 and the
    backwards flag from 7.2 s (target place 10, tick 1323, after the reference retired);
  - [O] cars 8 and 9, the two first-corner wrecks, get the backwards flag at 80.5–102.6 s while
    the leaders lap them (lapping yield), as the original's flags after its finish.
  - [O] Car 3 never reaches place 10 and stays at A 0.7 to the end: places 9–11 are held by the
    wrecks 8 and 9 and the parked car 11. [V] 0x403E20 draws the backward target as
    `count − rand[0, 1] − 1` with `count` the participant list size (+0x10 → +4), [I] which
    includes retired participants; the original's d3 likewise dropped back from 357 s with a
    target held by the retired parked player and never reached it. So this is the ported rule
    applied to a field with more stationary cars, not a new difference.
  - [O] With car 3 slowed for the whole race the field stacks behind it: port2 has more
    avoid/alongside switching and shorter overtakes than port1 (race>overtake 1.39 against
    2.06 per car-minute). The row 2 rate comparison is therefore confounded twice: by the wrecks
    and by the conveyor they keep in drop-back.
- Open: the mistake half of row 12 (needs a driving player); the pre-go B/torque; whether the
  participant place (vfunc +0x10) ranks retired cars by distance or last [I].

## 4. Row 2: overtake

[O] Behaviour transitions of the AI drivers from the go to the end (the post-finish behaviour is
cruise):

| Transition | Count |
|---|---|
| race>overtake | 173 |
| overtake>alongside | 137 |
| overtake>race | 132 |
| alongside>overtake | 82 |
| overtake>avoid | 72 |
| cruise>overtake | 68 |
| avoid>overtake | 67 |
| alongside>race | 66 |
| overtake>cruise | 51 |
| avoid>alongside | 50 |
| alongside>avoid | 46 |
| alongside>cruise | 27 |
| race>alongside | 22 |
| recovery>cruise, cruise>recovery | 15 each |
| recovery>race | 14 |
| race>recovery | 13 |

No block, draft or recover_tbone behaviour ran (their tests are absent or never fired).

[O] One clean overtake (d1 at 40.6 s, race → overtake → race): state 1 (move to negative
offset) for 0.8 s, the planned offset ramps −2.27 → −4.20 m in 0.5 s (≈ 3.9 m/s, the
ovOffsetMergeFactor 4 of AI_OVERTAKING_RESEARCH §7.4) and then eases as the racing limit
narrows; state 3 (clear, hold) for 1.3 s; state 1 again for one decision; then state 5 (no
target, target id 0) for the rest of the 3 s minimum-fire time before race resumes. The
cornering test (slot 15) fires during the second half.

Port, same field, the same 64 car-minutes from the go (transitions per car-minute; time share):

| | Original | Port |
|---|---|---|
| race>overtake | 2.67 | 2.06 |
| overtake>race | 2.07 | 1.59 |
| overtake>alongside | 1.54 | 1.17 |
| alongside>overtake | 1.04 | 0.84 |
| race>avoid | 0.14 | 0.31 |
| alongside>recovery | 0.02 | 0.13 |
| overtake share of time | 0.375 | 0.302 |
| alongside share of time | 0.139 | 0.211 |
| median overtake episode | 3.02 s | 3.01 s |

- [O] The overtake structure matches. Episodes last the 3 s minimum fire time. They go
  race → overtake → race or alongside, with the same pairs of transitions.
- [O] The port overtakes about 23% less often and runs alongside more.
- [I] This port run had a first-corner wreck: car 9 (d10) went three wide into the first corner at
  46 m/s, hit the wall and a car, and retired from terminal damage 9 s after the go. It then stood
  at (207, 363) for the rest of the race. Every lap the field slowed through that corner in
  alongside (median 22.8 m/s on lap 2 against the original's 39.6 m/s).
  - That inflates alongside and cuts overtakes. The rate gap is therefore not a confirmed AI
    difference.
  - Recheck it on a run without the wreck.
- [O] Avoid and recovery episodes are short in both. Median avoid: 0.07 s in the original, 0.24 s
  in the port. The original ends 58 of 128 avoid episodes within 0.05 s (one or two samples),
  the port 17 of 96. The 90th percentiles are close (1.48 s and 0.85 s).
  - [I] The difference sits in single-sample flicker of the avoid test, not in the episode
    logic; it is left open.

## 5. Row 10: recovery

[O] 38 recovery activations, all recovery mode 2 (steer back, octant ≤ 3), at 26–64 m/s. None
used the reverse modes 3/5, and recover_tbone never ran.

| Tests at activation | Count |
|---|---|
| on_track not fired, nothing else | 35 |
| on_track not fired, contacted_vehicle fired | 2 |
| collided_obstruction fired (on track) | 1 |

- [O] So 37 of 38 recoveries are off-track recoveries: recovery's score 0x78AB20 counts
  `!on_track` once (score 11, above overtake 5 and alongside 8, below avoid 15). They repeat
  at the same corners every lap: 11 at (−160, −480), 6 at (680, 440), 4 at (240, 280).
- [O] **The parked player car.** Four recoveries fire 8–10 m from the stopped player car on
  the start straight (d4 at 247 s, d2 at 362 s, d1 at 363 s, d5 at 367 s), at 42–52 m/s. The
  car avoids it (avoid offset −1.5 → −3.5 m), drops its on_track test for one or two samples
  while passing at the edge, takes recovery mode 2 for 0.05–0.1 s and goes on in alongside.
  contacted_vehicle fires in two of them; the collided_obstruction test does not, and the
  obstruction magnitude own+0x120 stays 0 for the whole race.
- [O] **Wall.** The one obstruction recovery: d3 at 387 s, after the finish (cruise, on track,
  cornering), at 37 m/s. It requests reverse (request +0xAF) at speed; d2 does the same at
  426 s.

Port, same field (recovery entries from the behaviour log):

| Tests at activation | Count |
|---|---|
| off track only | 17 |
| off track, contact | 4 |
| obstruction, contact (on track) | 1 |
| off track, obstruction, contact | 1 |
| off track, obstruction | 1 |
| spun, off track | 1 |

- [O] 25 activations: 24 in mode 2 (steer back), one spun car in mode 1. No reverse mode ran.
  The structure matches the original (off-track recoveries in mode 2).
- [O] Where they happen differs:

  | Corner (80 m cell) | Original | Port |
  |---|---|---|
  | (−160, −480) | 11 | 2 |
  | (720, 480) | 6 | 0 |
  | (400, 480) | 2 | 9 |
  | (240, 400) | 2 | 8 |

  - The cars pass (−160, −480) and (720, 480) at the same speed on both sides (39.4 against
    40.1 m/s, 43.6 against 44.0).
  - [I] The port's extra recoveries at (240, 400) and (400, 480) are cars passing the d10 wreck
    of §4 at the edge of the track.
  - Why the original's cars leave the track at (−160, −480) and the port's mostly do not stays
    open. It may be the on_track test's edge polygon, or how close each side runs to the
    kerb (row 10 left open).
- [O] **Parked car.** Every pass of the parked reference car is in alongside on both sides
  (4–8 m from it). The original's four one-sample recoveries next to it (on_track dropping at
  the edge) do not occur in the port.
- [O] **Wall.** The port's one wall-and-car recovery is d10's first-corner hit (obstruction and
  contact, reverse requested after 0.02 s, then terminal damage). The original's one obstruction
  recovery (d3 at 387 s, after the finish) also requested reverse at speed. The behaviour
  matches; whether such a hit should retire the car is damage-model territory.

## 6. Ported and open

| Row | Result | Status |
|---|---|---|
| 15 standstill look-ahead | Matches: 5.00 m, per-slot heading error within 0.75°, sign by convention | closed |
| 12 race manager | Manager stopped with the retired reference: **ported** (runs while any car races). Conveyor and lapping yield now run as in the original | closed; mistakes with a driving player: §7 |
| 2 overtake | Episode structure and 3 s minimum match; rates confounded by the port's first-corner wreck | captured, rates open |
| 10 recovery | Mode-2 off-track recoveries and the wall reverse request match in kind; off-track hotspots differ; no reverse mode 3/5 or recover_tbone in the original | partly captured |

Follow-ups:
- The port's Milan first corner: car 9 (d10) goes three wide at about 46 m/s into the wall on
  both runs and retires on terminal damage (port2 also car 8). It confounds rows 2 and 10 and
  is a first-corner topic (FIRST_CORNER_LIVE), not an AI-row finding.
  FIRST_CORNER_LIVE §23 (F1386): no AI rule differs; car 9 is lost only with AI seed 0, and other seeds lose other cars (0–3 per seed).
- Row 12 mistakes: captured with a driving player, §7.
- Row 10: a capture that forces a wall stop at low speed (reverse modes 3/5) and a T-bone.

## 7. Ten Milan races with a following player (2026-12-23)

Ten races in a row, each after a plain Restart Race: Race Day, Milan route 0, 12 touring cars,
Normal, 3 laps. A script drives the player from the last grid slot about 100 m behind the last
rival (median 97–122 m per race). The first 225 s after the go are compared with 48 port races of
the same field with varied draws, whose reference car is kept about 130 m back (median 94 m;
`grid-opponent-race`, `GRID_REFERENCE_GAP=130`). Log entry F1721.

| per race, mean (range) | original, 10 races | port, 48 races |
|---|---|---|
| rivals that stop at least once, of 11 | 1.9 (0-7) | 1.4 (0-9) |
| stops longer than 10 s | 0.1 | 0.15 |
| rivals that do not drive on | 0 | 0.06 |
| pile-ups of 3 or more cars | 0.3 | 0.12 |
| recoveries with more than 40 steps below 3 m/s | 1.6 | 1.5 |
| of these, ending in retirement | 0 of 16 | 3 of 70 |
| mistakes armed | 44.2 | 44.5 |
| mistakes aborted before they start | 79 % | 80 % |
| mistakes carried out | 11.4 (9-13) | 8.9 (3-15) |
| rivals' median lap minus the player's | -0.5 s | -0.8 s |
| jolts of a rival's speed above 2 m/s with another car within 6 m | 13.7 (8-25) | 10.0 (2-25) |
| moving with another rival within 8 m, 30-120 s | 56 % (41-71) | 68 % (46-85) |
| side by side (4 m by 4 m), 30-120 s | 11 % (7-15) | 17 % (11-25) |

- [O] The held-back rival and the rivals that make mistakes differ from race to race after a
  Restart Race: the race manager's draw is not repeated.
- [O] Torque factor by distance to the player, original / port: 0.87 / 0.87 at 50–100 m,
  0.71 / 0.71 at 100–150 m, 0.58 / 0.57 at 150–200 m, 0.51 / 0.51 at 200–300 m.
- [O] The rivals settle at the player's pace in both games, so an AI lap time says little without
  the player's.
- [O] The port's rivals ran closer together. The cause was the missing contact reaction 0x789950
  (AI_OVERTAKING_RESEARCH.md §8.5, F1756). With it, 48 port races have another rival within 8 m
  57 % of the time and side by side 13 % (30-120 s), Alongside takes 46 % of the time (original 45 %).
- [O] Stops start with a scripted brake mistake (kind 4) in both games: 8 of 10 groups of stopping cars in
  the original, 47 of 56 in the port with the reaction.
- [O] Mistakes, kind 6 (brake lock), per race: original 8.5 (7-10), port 6.2 (2-10, 48 races).
  Two causes (F1758). The port's trigger order let spin mistakes push brake locks out (ported now:
  brake locks armed 65 s per race instead of 60, original 68; dropped before they start 25.2 times
  instead of 20.9, original 25.0). And the port's stand-in for the player lets the field get away at
  the start: at 400 m the nearest rival is 242 m ahead, in the recordings 108 m, so the first windows
  find nobody within 200 m. Past 1200 m the counts are 6.9 ± 0.2 and 5.8 ± 0.3; the original's rules,
  replayed on the positions of both sets, expect 7 % fewer for the port's.
- [O] Length of one Alongside spell: 5.4 s in the original, 8.3 s in the port. Most of it is flicker: the
  original's cars switch to Avoid for a moment 2.2 times per car-minute, the port's 0.27 times, by the
  CPU-dependent rounding of F306, which is not ported (F320). Rebuilding that rounding as an experiment
  gives 2.0 per car-minute. Joined over Avoid below 0.5 s the spells last 7.2 +- 0.3 s and 8.7 +- 0.3 s.
- [O] The spells end in the same place in both games: along 5.9 m ahead or 6.5 m behind (median), aside
  2.5 and 2.3 m, then Overtake 54 and 56 %, Race 41 and 40 %. The rule is the same.
- [O] What is left sits around mistakes, stops and recoveries. Away from them (10 s, 25 m) a spell lasts
  6.0 +- 0.4 s and 6.5 +- 0.3 s; near them 7.8 +- 0.5 s and 10.9 +- 0.7 s. A brake lock costs the same speed
  in both games, and so does a brake spin (section 8).
- **`GRID_REFERENCE_GAP` looks ahead since F1762.** It eased the throttle by the gap alone, so the
  stand-in lifted at the start and fell 242 m back at 400 m (recorded player 108 m). It now uses the gap
  four seconds ahead. With 160 m asked for it stays 57-167 m back and the port carries out 10.2 mistakes per race
  (8.9 before, original 11.4). Loss tables with and without this change do not compare.
- **A reference car that races inside the field is not a stand-in for a player who follows.** The
  manager picks its mistakes by the distance to the reference. In 32 port races with the reference in
  the field, mistakes happen at a median of 49 m from it instead of 160 m, 13.7 instead of 8.9 per
  race, and stops and pile-ups are two to three times as frequent. Loss tables made that way
  (`tools/ai_loss_matrix.py` without `--player-gap`) compare builds with each other, not with the
  original.

## 8. Brake spins: driver and car against the recordings (row 628, F1763)

Scripted mistake kind 4 drops the rear grip to 0.2 for 3 s. 21 cases in the ten Milan recordings, 100 in
48 port races with a following player.

- [O] There are two outcomes, so medians over all cases mean little. Caught slides (13 and 47 cases):
  largest slip 40 degrees in both, lowest speed 18.6 and 18.3 m/s, after 8 s 44.6 and 43.6 m/s. Full spins
  (8 and 53): both stand, restart to 5 m/s in 0.95 and 0.90 s, reverse for 2.3 s.
- [O] Full spins: 8 of 21 and 53 of 100. BMW 6 of 6 and 32 of 40, the other model 2 of 15 and 21 of 60;
  Fisher p 0.57 and 0.13.
- **Driver test.** `GRID_STATE_INJECT` holds the port's car on the recorded path up to the start of the
  mistake, then the port's driver takes over; grip and torque stay as recorded. 9 full spins, 18 of 21 cases
  end as recorded. Released 0.32 s earlier to 0.48 s later: 10 to 12.
- **Car test.** The car is held on the recorded path and let go for 16 of every 32 ticks with the recorded
  controls. Change over 12 ticks (0.19 s), recorded and port, windows without a rival within 7 m (4 m for
  the full-throttle rows):

  | condition | windows | yaw rate, rad/s | speed, m/s |
  |---|---|---|---|
  | slip 3-4 degrees | 3667 | 0.020, 0.019 | 0.01, 0.01 |
  | slip 6-9 | 2134 | 0.112, 0.109 | -0.41, -0.40 |
  | slip 9-13 | 623 | 0.241, 0.239 | -0.45, -0.44 |
  | slip 13-20 | 126 | 0.448, 0.459 | -0.60, -0.58 |
  | rear grip 0.2, slip 9-13 | 20 | 0.091, 0.073 | -1.69, -1.72 |
  | rear grip 0.2, slip 30-50 | 19 | 0.089, 0.085 | -1.32, -1.29 |
  | full throttle, BMW, 50-60 m/s | 2950 | - | 0.304, 0.304 |
  | full throttle, other model, 60-70 m/s | 938 | - | 0.326, 0.324 |

- The numbers are from runs with all 11 rivals on the track. With one car alone the port gains 0.04 m/s less
  per window at 40-50 m/s and 0.18 less above 60 m/s when a rival is close ahead, and nothing less with the
  next rival 60-120 m ahead: that is the slipstream.
- Long open-loop replays are no test of a slide. With the recorded pedals and steering the port's car leaves
  the recorded path after 0.5 to 1.5 s in most cases, because nobody corrects its small differences.

## 9. Seven San Francisco races with a following player (row 554, 2026-12-24)

Seven recordings of the original (San Francisco 1, 12 pro-tuned cars, Normal, 121 to 326 s, 25 minutes and 77
rivals in all) against 48 port races of three laps, 24 with the stand-in player 100 m behind and 24 with 160 m.
Each port race is cut to the seven recorded lengths, so the numbers compare per race of the same length.

- [O] The original loses no rival. Stops are common and short:

  | per race of the recorded lengths | original | port, 100 m | port, 160 m |
  |---|---|---|---|
  | rivals that stop at least once | 3.1 | 2.7 | 2.3 |
  | stops | 5.4 | 4.9 | 3.9 |
  | median stop, s | 2.0 | 2.0 | 1.7 |
  | longest stop, s | 18 | 272 | 210 |
  | seconds standing, all rivals | 14.9 | 42.8 | 25.8 |
  | rivals lost | 0 | 0.32 | 0.12 |

- [O] So the question of the row is answered: yes, rivals of the original stop at San Francisco as often as the
  port's (23 of them in a ten-car pile-up that clears by itself within 18 s).
- The losses are not proven to differ: seven port races of these lengths have no loss in 12 % (100 m) and 42 %
  (160 m) of draws. Over full three-lap races the port loses 0.62 and 0.12 rivals per race.
- [O] The port's long stops nearly all begin with a spin mistake (kinds 4 and 5), and it carries out more of them
  within 200 m of the player: 12.2 expected at its rate where the original has 4 (Poisson p 0.006). **That is the
  recorded player, not the port.** A mistake is armed for a car 5 to 250 m ahead and dropped when that ends. The
  recorded player was far back when most of them were armed. Spin mistakes carried out of armed, by the distance at
  arming:

  | distance at arming | original | port, 160 m | port, 100 m |
  |---|---|---|---|
  | under 100 m | 0 of 1 | 56 of 102 | 85 of 186 |
  | 100-170 m | 1 of 5 | 44 of 134 | 26 of 102 |
  | over 170 m | 3 of 28 | 23 of 127 | 17 of 83 |

  At these distances the port's rates (160 m) give 7.3 for the original's 34; it has 4 (p 0.15). At Milan, where the
  player kept up, both games carry out the same share: brake spins 25 of 75 and 192 of 740, power-out spins 8 of 64
  and 96 of 768.
- So the row leaves no known difference in San Francisco traffic. What it cannot show with seven recordings is
  whether the port's rare lost cars (0.12 per race at 160 m) are too many.
