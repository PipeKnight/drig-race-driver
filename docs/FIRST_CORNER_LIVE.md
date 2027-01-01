# First corner against a live 12-car field (Donington, F433)

Status: 2026-10-19, Claude Code. Comparison of the original's 12-car Donington field
(F417's capture `field-20261018/field02.tsv`, main checkout `local/driving/`) with the
port's headless field. **No driving change** in F433; the launch was ported in F444 (section 7).

Evidence (ignored, worktree fervent-napier-50814b `local/firstcorner/`):
- `decode_field.py` decodes the FD01 capture into `field02.dec.tsv`;
- `compare.py` aligns the two fields at the go and compares them (`cmp-*.txt`);
- port traces `port-{nopace,pace,hold,grip}.tsv`;
- `local/robust/decomp/g1..g3`: Ghidra 12.1.4 headless, read-only, of 0x775BF0, 0x783180 and
  0x404C90. Capstone 5.0.6 (`pe.py`) for 0x7978D0.

## 1. The capture [V]

- 12 vehicles. Manager slot 0 is the player in grid slot 11; it stays parked at (−94, 29) and
  never moves. Slots 1–11 are the AI in grid slots 0–10, all with the same constant control
  and gear blocks, so one car model.
- Rows are written once per physics step of the original: 2715 rows over 43 s.
  - Between the go and the first corner the step is 15 ms on average (about 67 Hz).
  - It varies from under 8 ms to over 30 ms: unlocked, as the coordinator noted (F419).
  - The capture has no world +0x7C8. Its QPC time agrees with the speeds: distance travelled
    against ∫v dt is 0.97–1.02 in every window from the go to 34 s. So simulation time is
    wall time, and the step deltas below are taken from QPC.
- Timeline: the field is a restart.
  - The cars are placed on the grid at 2.25 s and held to the go at 9.04 s.
  - They reach Redgate (x < −520) 8.6–9.9 s after the go and run on through the Craner
    Curves to 43 s.

Car+0xE1C is the throttle. The doc comment of `tools/capture_grid_field.py` calls +0xE3C a
steering request; in this capture it equals the throttle.

## 2. The grid hold [V live, D static]

Live:
- From placement to 6.0 s (3.7 s), every AI car's throttle is 0.
- From 6.0 s to the go (3.04 s), every car's throttle is exactly 1.0, without pulses.
- At the go the throttle stays 1.0 for about 0.1 s. It then drops to 0.50 and ramps back
  up: the traction-control limiter.

Static:
- The throttle 0x783180 first calls the grid rev 0x775BF0 with the request's start state
  (request +0xA8).
  - States 2 and 3 give the random pulses the port already has.
  - State 1, and any state above 3, gives 0.
  - Below 1, 0x775BF0 clears its "revving" flag (+0x17), and 0x783180 then returns 1.0
    if request flag +0xAC is set, otherwise the usual minimum of the limiters.
- The request setup 0x7978D0 (0x797960–0x7979AE) fills those fields every frame.
  - It reads S = [[ctx+0x38]+0x18] and a held-state object X = [[[ctx+0x30]+4]+0xC]:
    X+8 means held, X+0xC means no rev.
  - While held: S > 1 → +0xA7 = 1 and +0xA8 = S (pulses).
  - S = 1, or X+0xC set → throttle cap +0x7C = 0.
  - S ≤ 0 with X+0xC clear → +0xAC = 1, full throttle.
  - Not held: +0xA8 = S when S ≠ 0.

So this restart held the field in state 1, then for the last 3.04 s in state 0 with full
throttle. The port's app and soak hold use states 2 then 3 (AUTHORED [I], F298). The writers
of S are now found (§22): a race start uses 1 then 0, and states 2/3 only come from
cinematic cameras.

The grid hold does not explain the launch gap. The port's held engine sits at the limiter
(~900 rad/s, `vehicle+0x1894`) at the go, and its launch is the same with or without the
hold (§3).

## 3. The launch: the main difference [V]

Speeds after the go (m/s, slots 0–10):

| Time after the go | Original | Port, no hold | Port, hold 3.7 s + 3.04 s | Port, hold + grip 1.25 from the go |
|---|---|---|---|---|
| 1 s | 15.4–17.1 | 8.4–8.5 | 8.4–8.5 | 10.6–10.7 |
| 3 s | 36.1–37.0 | 30.0–30.4 | 30.0–30.5 | 32.2–32.9 |
| 5 s | 49.1–50.0 | 43.1–44.0 | 43.2–44.0 | 44.5–45.5 |
| 7 s | 57.1–59.0 | 52.1–53.1 | 52.1–53.1 | 53.3–54.2 |

- The original gains 20–26 m/s² in its first half second (for example car 1:
  1.06 → 3.13 m/s in 92 ms) and 15–18 m/s² up to 1 s.
- The port gains 8 m/s² until 10 m/s, traction-limited with the engine at the limiter.
  Above 10 m/s, where the race-start grip factor 1.25 (0x404C90) applies, it gains 17 m/s².
- From 10 m/s up, both accelerate alike: about 10, then 6–7, then 4.5 m/s².
- The original's field launches in two groups. Slots 0, 1, 5, 6 and 7 reach 17.1 m/s at 1 s;
  slots 2, 3, 4, 8, 9 and 10 reach 15.4–15.5. The cause is not known (characteristics?).
- The 10 m/s gate of 0x404C90 is static [V]: car-state +0xD0 (speed in m/s,
  AI_AVOID_RECOVERY_LIVE) compared with 10.0 (0xCAFA58).
- Giving the port 1.25 from the go still leaves 10.7 against 15.4–17.1 m/s. So the grip factor
  alone does not close the gap.
- Open [I]: the AI's car-state speed may keep its pre-restart value (the cars were doing
  47 m/s before the restart) while the field is held, so the 1.25 factor would apply from the
  go after a restart. The rest of the gap needs more than that. A capture of a normal start,
  with the wheel slip and the vehicle's grip scales (wheel +0x80), would settle it.

Consequence: the port reaches Redgate 0.9–1.2 s later than the original (8.6–9.9 s), with the
field in the same order and the same staggered spacing.

## 4. Lines, speeds and contacts through Redgate [V]

Neither field runs side by side on the run to Redgate. Both keep the grid's staggered file,
because the grid slots are offset by about 4.5 m. Side-by-side pairs (|longitudinal| < 5 m,
lateral < 4 m) form only in the braking zone and the corner.

| | Original | Port (hold) |
|---|---|---|
| Pairs side by side, per second from the go | 9 s: 1; 10 s: 3; 11 s: 3; 12 s: 2; 13 s: 2 | 11 s: 1; 12 s: 5; 13 s: 1 |
| Closest centre distances, first 20 s | slots 0–1 1.77 m (11.8–12.4 s), 8–10 2.0 m, 8–9 2.57 m | 0–1 2.42–2.56 m |
| Minimum speed in Redgate (x < −500) | 24.7–37.0 m/s (front 32–37, back 25–28) | 18–32 m/s (front 25–32, back 18–22) |
| Retirements in 2400–2800 ticks | none (all 11 run on to 43 s) | none |

- The original's field gets through Redgate without anyone dropping out. At 11–13 s some
  pairs run with 1.3–1.8 m lateral gaps, less than a car's width. So it probably touches too
  [I: no contact data in the capture].
- The port brakes deeper. The back of its field slows to 18–22 m/s against 25–28 in the
  original. AI braking belongs to the drift-battle-ai session (F417 follow-ups) and is not
  changed here.
- Pacing (`GRID_REFERENCE_CAR=11`, the parked car as the reference) changes none of this.
  The port's race-start grip only switches on at 10 m/s.

## 5. Harness options (grid-opponent-race, research only)

None of these changes the default output. Identities are unchanged.
- `GRID_PARKED_CAR=k`: car k holds the brake, as the idle player at the back of the capture.
- `GRID_GRID_HOLD=idle,full`: every car is held on the handbrake, first at throttle 0, then
  at full throttle (start states 1 and 0), before the AI drives.
- `GRID_FIELD_TRACE=local/X.tsv`: per tick every car's position, speed, controls and
  behaviour, and the contact pairs.

Port runs: `GRID_PARKED_CAR=11 [GRID_GRID_HOLD=3.7,3.04] [GRID_REFERENCE_CAR=11]
GRID_FIELD_TRACE=… grid-opponent-race ROOT CD01 BP01 12 2800 ai`, with DF01 and the
characteristics.

## 6. Next

1. Answered in §22: the start controller writes S. Port the hold (states 1 and 0, full
   throttle) in place of the authored 2/3 schedule (§22.4).
2. A live capture of a normal race start (not a restart) at the 60 Hz lock, adding car-state
   +0xD0 and the wheels' grip scale (+0x80) and slip, to settle the launch.
3. The deeper braking in Redgate (AI braking session).

## 7. The launch, ported (F444)

The launch gap of section 3 was the missing AI traction control 0x77AA10
(docs/AI_DRIVER_PORT.md "Traction control and ABS cap").
- The port's front wheels rolled at about 19.5 m/s while the car did 0.2–6 m/s.
- The original cuts the throttle on that spin. The live trace shows the cut: 1.0 → 0.50 at
  0.1 s, then a ramp.
- Ported with the ABS cap 0x77A2E0, which shares the same wheel inputs.

[V] Port, field held as in the capture (`GRID_GRID_HOLD=3.7,3.04`, `GRID_PARKED_CAR=11`):

| | Original | Port before | Port with TC + ABS |
|---|---|---|---|
| Speed 1 s after the go | 15.4–17.1 m/s | 8.4–8.5 | 13.8–14.0 |
| Speed 3 s after the go | 36.1–37.0 | 30.0–30.5 | 33.5–34.0 |
| Redgate reached (x < −520) | 8.60–9.93 s | 9.70–11.07 | 9.30–10.68 |
| Leader's minimum in Redgate | 37.0 m/s | 32.1 | 32.6 |

- The rest of the launch gap is open. Candidates [I]: the race-start grip factor (section 3,
  a stale pre-restart speed), and the original's two launch groups.
- Redgate: the leader alone is 4.4 m/s slower than the original's, so the port's deeper
  braking there is the base corner speed (brake lines and corner speeds), not traffic. The
  follow brake 0x77A1E0 matches the port 1:1 [D]. Left to the AI braking session.
  Remeasured on 22 December 2026 with unassisted AI steering and the progress at the car's front
  (F1693; same mixed field, held grid, seeds 0–5): Redgate
  reached 8.54–9.87 s after the go, leader's minimum 35.9–37.8 m/s, back markers 28–35 m/s.
- [V] Jarama route 1, 12 cars, DF01 and characteristics, 12,000 ticks: no retirement (the
  pile-up of ROBUSTNESS_RESEARCH §4 retired cars 5, 6, 7 and 10).

## 8. Milan and Spa captures (F450)

2026-10-19, 02:39–02:55 UTC. Research copy only (SHA-256 b1da1b2d…aece34a6), PID 37284.
- Memory reads only; Steam install untouched. 11 of the 19 user files changed and were restored;
  all 19 are hash-verified. The game closed on the close request.
- Evidence: main checkout `local/driving/field-20261019/` (`milan01.tsv`, `spa01.tsv`, manager
  scans, `world-*.json`, `shots/`, `user-before*`), decoded and compared in this worktree's
  `local/firstcorner/` (`launch.py`, `live2/`).
- Setup: Race Day, Touring Cars, Chevrolet Lacetti, Normal, grid Back, 3 laps; each 60 s from a
  restart. Spa replaces the planned Jarama route 1: **Touring Cars did not offer Jarama** (on 2026-12-23 it did, F1727). Its
  locations are Okutama, Detroit, Washington, Spa, Milan, Nürburgring, Donington, Le Mans,
  Yokohama and Shibuya.
- Frame rate: unlocked. World +0x7C8 was 6.1–7.4 ms; the median step after the go was 6.3 ms
  (Milan) and 5.7 ms (Spa), against 13.5 ms in field02.
- The manager scan ran from a scratch copy of `tools/find_reference_vehicle_manager.ps1`, with
  `[Convert]::ToHexString` swapped for `BitConverter` (no PowerShell 7 on the machine).

**Findings [V]:**
1. **The hold is the same on all three tracks.** Throttle 0 from the placement, then exactly 1.0
   for the last 3.02–3.06 s before the go. The whole hold lasts 6.3–6.8 s (§2's start states 1
   and 0).
2. **The AI field is mixed, by grid slot.** The race results list BMW 320si and Chevrolet
   Lacetti. On every track slots 0, 1, 5, 6 and 7 launch to 17.0–17.6 m/s at 1 s and slots 2, 3,
   4, 8, 9 and 10 to 15.0–15.7 m/s. The faster group is the BMW [I]: the port's BMW is the faster
   launcher of the two as well. This also explains §3's "two launch groups".
3. **The launch is barely step-sensitive.** Donington at 13.5 ms and Milan/Spa at 5.7–6.3 ms give
   the same speeds within about 3 %.
4. **Port against original, Spa, mixed field** (BMW / Lacetti means, the field held as in the
   captures):

   | After the go | Original | Port (F444 + F447), no race manager | Port with `GRID_REFERENCE_CAR=11` (F460) |
   |---|---|---|---|
   | 0.5 s | 9.3 / 6.9 m/s | 9.0 / 6.4 | |
   | 1.0 s | 17.0 / 15.0 | 15.7 / 13.1 | 16.8 / 14.7 |
   | 2.0 s | 27.7 / 26.6 | | 27.5 / 26.4 |
   | 3.0 s | 36.1 / 35.3 | 34.0 / 33.0 | 36.0 / 35.1 |

   **Correction (F460, drift-battle-ai):** the gap in the third column comes from the test setup,
   not from the port. `grid-opponent-race` applies the race manager (race-start power ×1.05,
   grip ×1.25) only with `GRID_REFERENCE_CAR`, and the original's Race Day always has it. With
   the parked car 11 as the reference, the port matches the original within 0.3 m/s; throttle and
   the 1→2 shift time already matched. Live comparisons need `GRID_REFERENCE_CAR` (and the mixed
   field).
5. **Milan launch steering.**
   - In the original, steering (car +0xE30) is 0 through the hold. At the go it reaches about
     ±0.32–0.40 within two frames and decays to 0 by 0.5 s. All cars launch alike (14.7–17.6 m/s
     at 1 s).
   - In the port several cars steer to full lock (±1.0), slots 7 and 9 to the opposite side.
     Slots 9 and 10 brake at 1.5 s, and the field is at 11.9–12.8 m/s at 1 s (without the race
     manager).
   - On main with F455 (the standing-start `race_start` behaviour and the lateral PID 0x7892E0)
     and the race manager: 14.0–17.1 m/s at 1 s, no car contacts (drift-battle-ai, F460).
   - Below 3 m/s both plan at the car's own lateral offset. The port's heading error to the
     look-ahead target at standstill is therefore at least 12° against about 4° in the
     original: the standstill look-ahead target differs (open).
6. Car +0xE3C equals the throttle in all captures. The steering is +0xE30. The decoder's
   `steer` column reads +0xE3C and is relabelled in the notes.

Next:
- the standstill look-ahead and target point (`update_look_ahead` below laSpeedMin) against the
  original at the Milan grid;
- ~~the 0.5–1 s launch gap~~: the race manager's race-start factors (F460);
- port comparisons need the mixed field and the race manager: `GRID_REFERENCE_CAR=11 … --cars bmw,bmw,lac,lac,lac,bmw,bmw,bmw,lac,lac,lac,lac`.

## 9. First-corner queues against the original; alongside parts, observer list and path scan ported

2026-10-26, Claude Code (drift-battle-ai). The owner approved a live x32dbg capture at Jarama
route 0 with touring cars; it was **not run**: Race Day Touring Cars does not offer Jarama
(§8). The three existing 12-car touring captures (Donington field02, Milan01, Spa01; one
car model per grid slot as in §8) already pass through corners where the port loses cars, so
they were compared with the port first. No game run, no user files changed.

Evidence (ignored, this worktree `local/alongside/`): `live/queue.py` (queue geometry from the
go: nearest car ahead in a 2.2 m corridor, bumper gap, overlaps; time-weighted), `live/stall.py`
(the matrix's "above 10 m/s, then below 3 m/s within 30 s" rule), `live/corner.py`,
`live/spread.py`, `live/offref.py` (lateral offset from the live leader's path), port runs
`live/{base,all,final}-s{0,1,2}/` with `GRID_PARKED_CAR=11 GRID_GRID_HOLD=3.7,3.04
GRID_REFERENCE_CAR=11 --cars bmw,bmw,lac,lac,lac,bmw,bmw,bmw,lac,lac,lac,lac`, the alongside
decision trace `live/al-don.err`, matrices `matrix3.log`, `matrix4.log`.

**Observations [V]** (25 s from the go, AI cars):

| | original Donington / Milan / Spa | port base, 3 seeds (range) |
|---|---|---|
| a car ahead within 3 m bumper gap | 7.3 / 14.0 / 9.3 % of the time | 3.7–6.0 / 0.9–1.7 / 6.3–8.1 % |
| bumper gap p5 | 2.25 / 0.48 / 1.35 m | 0.4–2.9 / 4.2–4.8 / 0.0–1.1 m |
| overlapped (along < 4.6 m and lateral < 4 m apart) | 8.6 / 19.6 / 8.5 % | 6–9 / 1–6 / 8–15 % |
| cars stalled within 30 s | 0 / 0 / 0 | 1–2 / 0–1 / 2–3 per seed |
| Spa leader's minimum at La Source | 20.9 m/s | 16.4–16.6 m/s |

- The original queues nose-to-tail at least as tightly as the port (Milan's tail runs under
  0.5 m bumper gap 5 % of the time). So the faithful gap-0 "alongside" of a car directly ahead
  (0x795C00) is a normal state in the original, not the cause of pile-ups.
- Lateral spread from the leader's path through La Source is the same (mean 2.9 m original,
  2.3–2.8 m port).
- Spa: the port's cars 7 and 9 hit the hairpin wall at about 10 m/s (no car contact), behind a
  leader 4–5 m/s slower than the original's. The corner-speed gap is the AI braking/corner-speed
  topic, not traffic.
- Donington: the port's grid slots 2/4/6 drift 1–2.6 m further left than the original's before
  Redgate (slot 4: −4.1 m against −1.5 m at 8 s). Slot 4 is in Alongside with a car on its right
  at 1.2 m gap; the min-space move takes its planned offset to −2.9 m while the racing limit at
  the car is −1.0 m (the clamp uses the look-ahead limits, as 0x7878F0 does). It leaves the
  road at 58 m/s, scores Recovery, holds full lock and hits the wall at 10 s, in every variant.

**Static fix [V]:** 0x798E90 fills view +0x218/+0x21C (track) and +0x220/+0x224 (racing
limits) from the +0x150 block **at the car**, and +0x228/+0x22C and **+0x230/+0x234 from the
+0x90 block at the look-ahead**; 0x797190 returns (block planned offset + line length) − left
limit and right limit − that. AI_OVERTAKING_RESEARCH §1 had the two the other way round, and
the port followed it in five readers. Now the room at the look-ahead is used by the race start
(0x78A740 room, 0x776740 side), the overtake side choice (0x77BD20) and the yield (0x789780),
and the alongside squeeze (0x799630) is `room_ahead − ((room_car + asTargetBuffer) − g) <
minSpace`. The room at the car uses the planned offset +0xE0 for the car link's own +0x1A0,
which the port does not keep [I].

**Measured** (24 first-corner starts: Jarama 0/1, Long Beach 0/1/3/4, Detroit 1, Nürburgring 0
at 10/11/12 cars, 2000 ticks; cars lost per seed offset):

| variant | s0 | s1 | s2 | s3 | s4 | s5 | sum | 12-car starts | contacts |
|---|---|---|---|---|---|---|---|---|---|
| old main | 40 | 53 | 43 | 39 | 45 | 66 | 286 | 103 | 196k |
| room fix only | 37 | 63 | 28 | 34 | 37 | 60 | 259 | 98 | 184k |
| room fix + alongside parts + observer list + path scan (adopted) | 39 | 38 | 63 | 29 | 38 | 33 | 240 | 83 | 171k |
| (seeds 0–2) fix + alongside parts only | 53 | 65 | 53 | | | | | | |
| (seeds 0–2) fix + parts + scan, no list | 46 | 38 | 55 | | | | | | |
| (seeds 0–2, before the fix) all three | 60 | 54 | 69 | | | | | | |

The seed spread (28–66) is larger than any one difference; over six seeds the adopted
variant loses 16 % fewer cars than old main. On the three live-capture tracks it is unchanged
(12 stalls over 3 seeds, as old main); the original loses none. Those stalls are the La
Source corner speed and the Donington run-off above, not the parts ported here.

**What a live capture would still settle:** the planned offsets +0xE0/+0x1A0 and the
alongside fields (+0x0C/+0x10 gaps, +0x24/+0x25) of the cars at Donington's run to Redgate,
grid slots 2–6, 5–9 s after the go (Race Day, Touring Cars, Donington GP, grid Back): whether
the original's min-space move pushes a car past the racing limit at the car as the port's
does. Breakpoint logging at 0x799630 entry (ECX test object, view = [arg+0x18]: +0xE0,
+0x1A0, +0x220..+0x234) and 0x795C00 return, read-only.

## 10. La Source: the corner lift works only above the line target

2026-10-27, Claude Code (drift-battle-ai). Static; the original was not run. Evidence (ignored,
this worktree `local/corners2/`): `live.sh` (the §9 12-car runs with the prepush
characteristics), `run.sh` and `matrix*.sh` (the §9 24-start matrix, with characteristics),
`lead2.py`, port runs `base-s*`, `gate*-s*`, `m-*-s*`, logs `matrix.log`, `matrix2.log`.

**Observation [V]:** Spa01 leader (live car 1) against the port's car 0, seed 0: both brake from
54–55 m/s at the same place, with the same pedal (0.58 → 0.91), to 23.5 / 22.6 m/s. After the
release the original's throttle is 0.6–1.0 through the hairpin (21–24.7 m/s). The port's sits
at 0.2, `thCornerLiftMin`, and the car slows to 16.9 m/s without braking.

**Static [V]:** 0x77A940 starts with `comiss [car state +0xD0], [ecx+8]; jbe → return 1`: the
corner lift applies only while the speed is above controller +0x8. The governor 0x77A4C0 reads
the same field as the active line's target (it subtracts `thBrakeLineSpeedDrop` from it), and
0x7886C0 writes it from the request line's target (`[ebp+0x20]`) whenever the class data is
valid. That is the port's `lines.target`. The port applied the lift at any speed; now only above
the target.

**Measured** (12-car Donington / Milan / Spa as §9, seeds 0–2, cars stalled within 30 s of the
go; and the §9 matrix, 24 starts × seeds 0–5, now with `GRID_AI_CHARACTERISTICS`):

| variant | live tracks, stalls in 3 seeds (Spa) | matrix lost cars | in 12-car starts | contacts |
|---|---|---|---|---|
| before (main 0947dd94) | 17 (13) | 220 | 83 | 178k |
| corner-lift gate | 4 (0) | 203 | 80 | 172k |

Spa leader at La Source: 22.0 m/s in seed 0 (original 20.9; before 16.4–16.6). The four stalls
left are Donington (slot 4 in seeds 0–2, see the next section) and Milan car 10 at 27.6 s.

## 11. Donington: the car-link planned offset and the limit clamp

2026-10-27, Claude Code (drift-battle-ai). Static; the original was not run, and §9's proposed
x32dbg capture is not needed for this. Evidence as §10, plus `off-s2/` (offset trace of seed 2).

**Observation [V port]:** in Alongside, with a car on its right inside minSpace, slot 4's request
is its own look-ahead offset minus minSpace (0x799630, ported faithfully in §9), so the planned
offset walks left every tick: −0.0 → −4.1 m in 1 s at 56–59 m/s before Redgate. The left racing
limit there is 0.5–1.0 m from the line (look-ahead and car), so limit + half width lies right of
the line, and the port's clamp let the offset pass. The car leaves the road and goes into
Recovery.

**Static [V]:**
- 0x782D20 (called by both 0x7878F0 and 0x788030) measures the signed lateral `s` of the limit
  point moved inward by the half width (0x782FE0 with ∓view+0x60). If `s` lies between the line
  and the offset, the offset becomes `s` (0x779CB0 writes block +0x50 and the planned point).
  Otherwise, with the offset on the left (right) and `s` on the far side, right (left) of the
  line, `s` is cleared and the offset becomes 0. AI_DRIVER_RESEARCH §3 item 8 had "does not move
  it" for the second case, and the port followed it.
- 0x788030 moves the car-link block's planned offset +0x1A0 toward request +0x98 at request
  +0x9C, like 0x7878F0 does +0xE0, and stops it at the limit links of the car's block
  (+0x210/+0x214, 0x782D20). The lateral PID 0x7892E0 measures its error from +0x190 (line point
  + lateral × +0x1A0), and 0x797190 computes the room at the car (+0x220/+0x224) from it. The port
  kept only +0xE0 and used it for both.

**Port:** `stop_at_limits` with the far-side case, for both offsets; a second planned offset
`offset_here` that moves with the same request and rate, is stopped at the limits at the car
(racing, or track when the request selects track limits), feeds the PID error and the
squeeze's room at the car, and is reset and shifted with `offset`.

**Measured** (as §10; the first row is §10's gate, now on main):

| variant | live tracks, stalls in 3 seeds | matrix lost cars | in 12-car starts | contacts |
|---|---|---|---|---|
| corner-lift gate (F601) | 4 | 203 | 80 | 172k |
| + car-link offset only | 2 | 243 | 83 | 153k |
| + clamp correction only | 1 | 137 | 50 | 168k |
| + both (adopted) | 1 | 109 | 47 | 146k |

Per seed (adopted): 13 8 21 30 30 7; gate only 19 37 57 26 27 37. Donington slot 4 no longer
runs off in seeds 0–2; the one stall left on the live tracks is Milan car 10 at 27.7 s, after
the first corner. Against old main (F585, characteristics set, 220) the matrix loses half as many
cars.

## 12. Shibuya: the `start` racing line before the start line (F649)

**Report** (owner playtest, Shibuya route 0, BMW field, backlog row 93): at the go every opponent
shifts right by a few metres, then drives normally.

**Port before F649 [V headless].** `grid-opponent-race --route tracks/japan/shibuya/route_0 --cars bmw
12 900 ai`: at the go every car steers full lock right (−1.00) for about 0.3 s, then +0.3–0.5 back;
heading errors −0.25 … −0.78 rad. grid-app (TMP trace, muted) showed the same −1.00 at tick 320.
The race start's side and lane choice (0x776740, 0x78A740), the observer list and the lateral PID
match their decompiles and were not the cause. A gate-plane progress (0x79C360 → 0x793F60) tried as
the track view did not help either (contacts 151 → 280, heading errors unchanged) and was dropped.

**Cause [D].** Line choice 0x794870 (DISCIPLINES "Line choice") selects kind 7, `start`, while the
race progress is negative. The port read only `optimal` (and `drift`). On Shibuya the optimal line's
last-hairpin exit runs diagonally across the grid (line points 148–163, x 112–157, z 62–121): the
slot heading against the line tangent falls from 0.993 (slot 0) to 0.377 (slot 11), so every car
aims to the right of its slot. The `start` line differs from `optimal` on gates 0–2 and 150–163
and runs along the grid (gate 158: optimal 3.87 m, start 20.83 m from the left edge).

**Which routes ship it.** Of the 92 routes' ai_track.xml files only Shibuya routes 0–1 and Yokohama
Docks routes 0, 1 and 9 carry a `start` racing line (all 164/162/142/145/101 gates). Haruna also
ships `traffic` (kind 5, trafficBehaviour), not ported.

**Port (F649).** `AiData::start` holds the route data on the `start` line, built when any gate's
`start` line differs from `optimal`. `AiDriver::controls` follows it while `RaceView::progress < 0`,
then `drift` (drift behaviour) or `optimal`; a kind the route lacks falls back to optimal, and the
planned offsets shift by the two lines' lateral distance at the change, as for the drift line [I].
The corner-speed factor off the optimal line (tgNonOptimalSpeedFactor) applies on `start` too, as
0x792C80 tests "not optimal". The context flag param_4+0x1C is unidentified [I] and taken as clear.
grid-opponent-race now passes the race progress in every race, not only drift events (grid-app
already did); RaceView's default progress 0 keeps the optimal line in tools that set none.

**Measured (12 BMWs, 900 ticks, same seed):**

| route | car-7 steer at tick 30 | car 5–7 gap t30–t300 | contacts before → after |
|---|---|---|---|
| Shibuya route 0 | −1.00 → +0.05 | before 8.0 → 37.3 m (strung out); after 8.0 → 8.1 m | 151 → 2342 |
| Donington, Milan, Spa, Jarama, Long Beach route 0 | unchanged | unchanged | identical (189, 0, 1298, 33, 126) |
| Yokohama Docks route 0 | (no baseline) | — | 2963 after |

The start is now straight: the field holds its two columns to the first corner. It reaches that
corner (arc ≈ 100 m) in formation at about 43 m/s and piles up there (cars 5, 7, 9, 10 in Avoid and
Recovery from tick 450), where before the swerve had strung it out. This is the open first-corner
problem of backlog row 31 (as Spa's 1298 contacts), now visible on Shibuya; not compared with the
original's Shibuya start.

## 13. The matrix without breakable props; start-line routes; what is left (F651)

2026-10-30, Claude Code. Headless only. Evidence (ignored, this worktree `local/corners2/`):
`run.sh` (now takes `ROUTES`), `mm.sh` (the §9 matrix, seeds 0–5), `startm.sh` (start-line routes),
scores `m-f649*-s*.score`, `sm-f649*-s*.score`, traces `yk0.*`, `lb1.*`.

**Harness gap [V].** grid-app always calls `enable_dynamic_props` (opponent races included);
`grid-opponent-race` does so only with `GRID_DYNAMIC_PROPS=1`, which the §9–§11 matrix never set.
Without it every breakable entity stays an intact static box, so a car that clips a
`close_drift_flag` pole or a tyre stack hits a wall. From now on the matrix runs with
`GRID_DYNAMIC_PROPS=1`, as the game does.

**Measured at main F649** (24 starts × seeds 0–5, characteristics and DF as §10):

| props | lost cars per seed | sum | in 12-car starts | contacts |
|---|---|---|---|---|
| off (as §9–§11) | 13 8 21 30 30 7 | 109 | 47 | 146k |
| on | 7 5 15 13 21 8 | 69 | 24 | 136k |

Per route with props (sum of seeds, 10–12 cars): Long Beach 1 31, Nürburgring 0 12, Jarama 1 8,
Detroit 1 7, Long Beach 4 7, Long Beach 0 4, Jarama 0 0, Long Beach 3 0.

**Start-line routes** (F649; 15 starts × 6 seeds, props off → on): Shibuya 0 6 → 6, Shibuya 1 2 → 2,
Yokohama Docks 0 131 → 7, Yokohama Docks 1 93 → 93, Yokohama Docks 9 122 → 122. Without F649
(no race progress, the optimal line before the start; props off) Shibuya route 0 lost 4–5 cars per
start and 2400–6900 contacts; with F649 none and 2100–2300. So in this setup F649 improves
Shibuya; §12's BMW-only run (151 → 2342 contacts, no characteristics) is the exception.

**Close-drift flag bases do not break [V port].** On Yokohama Docks route 0 the whole field
stopped at a `close_drift_flag` on the racing line (x −81, z 78; the leader 32 → 19 m/s in three
ticks, terminal damage) with props off; with props on the pole (bPhantom, 50) breaks and the field
passes. On routes 1 and 9 the cars meet the flag **base** (box 0.96 × 0.26 m, bHeavy 2000; route 1
entity 106 at x −160, z −157): the car stops dead from 31 m/s, climbs it (y +0.3 m) and the entity
never breaks. Over all props-on runs 118 flags broke, every one at force 50 (the pole), none at 2000.
Not yet explained: whether the base contact reaches the solver as a car-box contact (the break
check 0x7BDFD0 sees only car-box pairs) or through the wheels. Physics/props topic, not AI.
Whether the original places the flags in a normal race at all is not known [I]. F681: it places them, but race setup frees their physics in every non-drift format [V] (DISCIPLINES §4.3.1); the port now does the same, so race fields no longer meet them.

**Start-line matrix after F681 [V port]** (F690; `local/corners3/startm.sh`, props on, 15 starts ×
seeds 0–5, main 4baec5e9; lost cars per route, F649 props-on → now): Yokohama Docks 0 7 → 6,
Yokohama Docks 1 93 → 2, Yokohama Docks 9 122 → 19, Shibuya 1 2 → 1, Shibuya 0 6 → 16. The
Yokohama fields no longer stop at the flag bases. Shibuya 0 was already 17 on main ea1688db (before
F680/F681, `sm-shib0main`), so its rise came between F649 and F679, not from the flags: in seed 0,
cars 2 and 3 stop at tick 607 at every field size. Not yet bisected.

**Long Beach route 1 [V port].** Car 0 (the leader) stops in every seed at tick 857–883. In
Alongside from tick 600 its planned offset walks left by about 0.64 m per 10 ticks, 0 → −5.5 m
(arc 381–437), as §11's slot 4 did at Donington before the clamp fix; it swings back, meets the wall
at x 124 (Recovery at tick 780 with full lock) and slides to a stop. The car beside it and the
limits at the car are the next things to read; §9's proposed capture of the alongside fields would
settle whether the original's squeeze walks this far.

**Long Beach route 1, the profile [V port]** (`grid-line-near` now prints the lateral and both
limit pairs at a point; seed 0, 12 cars, props on). The corner at arc 400–445 is a right-hander
with the line on the right racing limit (right limit 0.35 m at arc 433). Car 1 comes up on the
leader's right and cuts inside (lateral +6.2 → −2.3 m); the leader's squeeze moves it to the
outside (lateral −0.3 → −6.3 m at arc 457), inside the limits there (racing −10.8, track −24.6 m
at arc 438). After the corner the left track limit closes from −24.6 m (arc 438) to −4.1 m
(arc 472). The planned offset is back at −0.3 m by arc 467 (the look-ahead clamp, look-ahead about
15 m at 33 m/s), but the car is still at −5 m and meets the wall at arc 468–472, then Recovery.
Every port step on the way matches its decompile (§9–§11); the open question is the original's
squeeze distance with a car inside, which §9's capture of the alongside fields would settle (or
the same on a Long Beach route 1 start).

**The other losses (props on) [V port].** Nürburgring 0 (seeds 2–3) and Detroit 1 (seed 3) lose
the leader in the same way: in Alongside with car 1 inside it, the leader's planned offset holds
or walks wide (Detroit +5.2 m at 39 m/s; Nürburgring with car 1 in contact, contact type 4, for
1.2 s), and where the limits close the car cannot come back (Detroit: right track limit 11.2 →
7.6 m over 27 m at 40.7 m/s, full lock, full throttle; the next brake line (target 28.1 m/s) does not activate before the wall, not checked further; Nürburgring:
pushed to −28 m). Jarama 1 car 7 is pushed wide by car 8 in contact (type 3) at 40–50 m/s; Long
Beach 4 car 2 holds a 7.5 m Alongside offset. No loss traced outside Alongside, so every remaining
matrix loss waits on the same question as Long Beach 1.

**Prepared capture (not run; needs the owner's go).** `tools/alongside_capture.py commands` writes
the x32dbg lines for a silent, fast-resuming hardware breakpoint at 0x799630 that logs per call the
planned offset view+0xE0, the car-link offset +0x1A0, the rooms +0x220..+0x234, the car point,
the test's gaps, slot ids and flags, the previous desired offset (request +0x98), asTargetBuffer
and min/max space; `decode` turns the log into a TSV. Plan: Race Day, Touring Cars, Nürburgring GP
(route 0, on the list), grid back, 12 cars; `find_reference_vehicle_manager.ps1` on the grid, then
`capture_grid_field.py` for 30 s from the go with the breakpoint armed; compare each car's
view+0xE0 walk while alongside with the port's on the same grid (`GRID_PARKED_CAR`,
`GRID_GRID_HOLD` as §5). The commands were accepted live (F662), but FastResume is not honoured (below); check the first lines of the log
before the race starts.

**Live run of 2026-10-30 (F662) [O original, V port].** The owner set up the research copy
(Race Day, Touring Cars, Nürburgring GP, grid back, 12 cars) and paused it; the run then went
unattended. The pause was not on the grid but in lap 1 (cars at about 42 m/s, arcs 60–150 m), so
the capture covers the field from there. The 19 user files were snapshotted (with the game already
running) and hash-identical after the restore; the manager scan needs `-ScanLimitBytes 268435456`
(0 managers at the 64 MB default). `capture_grid_field.py` ran for 30 s from the unpause: median
frame dt 16.0 ms, p90 16.9 ms (about 60 Hz; the owner had not changed the refresh rate and no cap
is confirmed, so arcs and speeds were compared per row, not per frame). The x32dbg breakpoint did
not log: headless x32dbg does not honour `SetHardwareBreakpointFastResume`, the target paused on
the first hit of 0x799630, and the driver's safety path cleared it, resumed and detached (1 hit,
game unaffected). So the squeeze internals are still not captured; `alongside_capture.py` needs a
different logging route before another try.

Original's first corner (route 0, arc 600–800 m): two columns, at lateral about 0 and +5…+9 m,
folding to −6.7…+7.4 m at arc 700–800 m; minimum speeds 7–24 m/s (the leader 16.8 m/s); no AI car
lost. The port on the same setup (`GRID_PARKED_CAR=11`, `GRID_REFERENCE_CAR=11`, the captured
BMW/Lacetti order, props, characteristics, deformation parameters, seeds 0–5): the same two
columns, the fold to −8…+0.4 m, minimum speeds 11–21 m/s, 0 AI cars lost in 6 seeds. On this
corner the port's Alongside walk matches the original's field within the seed spread.
Evidence: `local/driving/along-20261030/` (field.dec.tsv, lat.tsv, port/, summary.py).

## 14. The matrix with the race manager (F662)

**The harness ran without the race manager [V port].** grid-app always runs `ai_pacing::Field` with
the player as the reference car (race-start power ×1.05 and grip ×1.25, F460), and the original's
Race Day always has it; `grid-opponent-race` only does with `GRID_REFERENCE_CAR`. The §9–§13
matrices ran without it. Same binary (main after F659), props on, characteristics and deformation
parameters, seeds 0–5, 24 starts each:

| Route | lost, no manager | lost, reference car = last |
|---|---:|---:|
| Detroit 1 | 8 | 0 |
| Jarama 0 | 0 | 0 |
| Jarama 1 | 8 | 7 |
| Long Beach 0 | 3 | 3 |
| Long Beach 1 | 49 | 0 |
| Long Beach 3 | 0 | 0 |
| Long Beach 4 | 7 | 0 |
| Nürburgring 0 | 12 | 12 |
| total | 87 | 22 |

So most of the §12–§13 losses (Long Beach 1 alone 49) came from the harness, not from a game race.
The losses left with the manager: Nürburgring 0 seeds 1 and 5, the front row (cars 0 and 1)
side by side 3.5 m apart in Alongside, full throttle and full lock from arc 680 m at 28–32 m/s,
both run off the closing left limit (−22 → −6 m over 30 m) to lateral −27 m; the same shape as the
Long Beach 1 leader of §13 but here with the reference car's pace. In the captured original the
leader takes this corner at 16.8 m/s, so the open question is the leaders' speed through the
exit, not the walk. Jarama 1 (seeds 0, 2, 4: cars 6–10) belongs with FIDELITY_BACKLOG row 89;
Long Beach 0 (seeds 2, 4: car 1 at about 1140 ticks) not traced. Matrices from now on run with
the reference car (`REF=1` in `local/corners2/run.sh`).

With the in-air steering blend of F662 on top (same setup): 16 lost (Detroit 1 1, Jarama 1 6,
Long Beach 0/1/3 1 each, Nürburgring 0 6), within the seed spread of the 22.

## 15. The two losses left: an inside car clamped onto the line (F674)

Tool: `GRID_FIELD_DETAIL=1` with `GRID_FIELD_TRACE` writes the behaviour column as
`Behaviour/o<planned offset>/e<line error>/lt<line target>/gt<governor target>/h<heading error>/c<contact type>/arc<arc>/L<slot>/R<slot>`,
a slot being `<car id>[s]g<gap>` (id = index + 1, `s` strict overlap) or `-` (empty, `g0.0` when the
empty side's edge is past the racing limit). The slots come from `Telemetry::alongside`.
Both runs: race manager on (reference car 11), props, characteristics, deformation parameters,
12 cars, all Lacetti (the matrix's field). Evidence: `local/corners2/nb/` (s1.*, j0.*).

**Nürburgring route 0, seed 1 [V port].** Cars 0 and 1 leave the grid side by side and stay in
Alongside: car 0 on the inside (right) at +8 m, car 1 on the line, each in the other's slot
(strict, gap 6.2 m). Into the right-hander the right racing limit at the look-ahead closes to
0.3–1 m at arc 690–700, so the limit clamp 0x782D20 (`stop_at_limits`) moves car 0's planned
offset from +8 to exactly 0 between ticks 840 and 900 (2.3 → 0 m in 20 ticks). Car 1 sees
car 0's gap fall below minSpace and walks left at the alongside merge rate (0 → −1.5 m by tick
900, about 4 m/s). The gap reaches 0 at tick 905; contact (types 4/7/8) yaws car 0 to a 1.6 rad
heading error at full counter-lock and full throttle, and both run off the closing left limit.
Neither car yields (0x789780): car 0 is ahead of car 1, and car 1 has room to move away.

**Jarama route 1, seed 0 [V port].** Car 7, the inside car of a left-hander, has its planned
offset held at 0.00 by the same clamp (the left racing limit is on the line); car 8 is in its
right slot at 3.8 → 0.4 m and walks right at the merge rate while a third car (id 10) is in
car 8's right slot at gap 0, so car 8 is three wide. Contact (types 3/6) from tick 720 pushes
car 7 to +18 m from the line; it stops in Recovery at tick 860.

**What this settles and what not.** Each step is the ported decompile (slots 0x795C00, squeeze
0x799630, clamp 0x782D20, yield 0x789780; §9–§11), and no step differs from it. Through arc
560–680 of the Nürburgring corner the port's minimum speeds match the captured original's within
1–3 m/s; at arc 680–700 the original's leader is at 16.8 m/s where the port's front cars hold
20–25 m/s (captured field, §13) or accelerate to 32 m/s (all Lacetti, full throttle in Alongside).
The single capture had a mixed BMW/Lacetti field and lost nobody; the port on that field lost
nobody in 6 seeds. Whether the original's inside car also lands on the outside car in an
all-Lacetti start, or slows at the apex in a way the port does not, needs an original capture
of such a start (CAPTURE_BACKLOG row 1); the 0x799630 squeeze log needs a logging route that does
not stop the game (FastResume is not honoured by headless x32dbg, §13). No per-track change was
made.


## 16. Nürburgring start from the grid: the original's leader slows by side contact (F683)

**Run of 2026-11-02 [O original].** The owner set up the research copy (SHA-256 b1da1b2d…):
Race Day, Touring Cars, Chevrolet Lacetti, Nürburgring GP, 12 cars, grid back, difficulty
Normal, all assists on, and paused about 0.6 s after the go (AI cars at 7–9 m/s, still in their
grid rows). The run was unattended, with no x32dbg. The 19 user files were snapshotted with the
game running and were hash-identical after it closed, so nothing had to be restored. The manager
scan (`-ScanLimitBytes 268435456`) found 12 cars, the player (kind 0) in grid slot 11.
`capture_grid_field.py` sampled for 40 s from the unpause: 3076 rows, median frame dt 15.7 ms,
p90 16.8 ms (about 60 Hz; compared per arc, not per frame). The launch groups at the first
rows (BMW 9.35 m/s in slots 0, 1, 5, 6, 7; Lacetti 7.1–7.2 m/s in 2, 3, 4, 8, 9, 10) give the same
field as F662 (`--cars bmw,bmw,lac,lac,lac,bmw,bmw,bmw,lac,lac,lac,lac`, the player a Lacetti).
Race Day cannot give an all-Lacetti field (it draws BMW and Lacetti), and Jarama is not on the
Touring Cars Race Day list (§8), so the all-Lacetti cases of §15 were not capturable this way.
Evidence: `local/driving/nb-grid-20261102/` (field.dec.tsv, lat.tsv, spd.py, slip.py).

**Leader's apex speed [O].** Grid slot 0 (capture car 1) has its minimum speed of 16.5 m/s at
arc 704 (16.9 at arc 700). The F662 sample had 16.8 m/s at arc 697, so the two runs agree. Speed
by arc for the front row:

| arc (m) | 650 | 680 | 690 | 700 | 710 | 760 |
|---|---:|---:|---:|---:|---:|---:|
| original, slot 0 | 32.1 | 27.2 | 22.9 | 16.9 | 17.6 | 24.2 |
| original, slot 1 | 33.4 | 27.7 | 24.0 | 24.0 | 23.9 | 27.7 |
| port s0, slot 0 | 33.4 | 27.6 | 26.2 | 25.3 | 23.8 | 25.4 |
| port s0, slot 1 | 35.5 | 26.7 | 26.5 | 25.9 | 22.4 | 25.4 |

The port rows come from F662's runs on the same field (`local/driving/along-20261030/port/`);
seeds 1–5 give slot 0 18.5–25.4 m/s at arc 700.

**How the original loses the speed [O].** Slot 0 brakes from arc 640 to 662 and is at full
throttle with no brake from arc 669 on. Between arc 680 and 704 it crosses from +2.5 m to −1.6 m
(it had been the inside car at +7.7 m) while slot 1 walks from 0 to −5 m beside it. From
t = 17.4 s to 17.8 s slot 1 sits 1.64–1.70 m to slot 0's left and 2.2 m behind, a constant gap
narrower than the car, which is resting side contact. During it slot 0 slides at 8–14° body slip
(velocity against the body's forward axis, matrix row 2), yawing at −1.5 rad/s, and sheds
27 → 16.5 m/s at full throttle. Slot 1 keeps 24 m/s, and both continue; no car is lost.

**Port on the same field [V port, F662 runs].** The front row also comes close (lateral 0.7–1.2 m
apart), but slot 0 is 2.8–4.3 m ahead of slot 1 when they meet and crosses further, to −4 m at
arc 700, in front of slot 1, so it is never pinned and keeps 23–26 m/s.

**What this settles [I].** The original's inside car does land on the outside car at this apex,
as §15's port runs do. The original's leader takes the apex slowly because of that contact and
its slide, not because of a lower planned speed: there is no braking or lift through arc 669–704.
So the 16.8 m/s of §13–§15 is not a speed target the port misses. What differs is the geometry of
the meeting: the original's slot 0 is about 1 m less ahead at arc 690 and stays pinned, while the
port's slot 0 gets clear. The losses in §15's all-Lacetti runs are a different outcome of the same
contact (full counter-lock and a 1.6 rad heading error, then both run off). The original scrubs
speed in its slide; the port spins. The next comparison is the contact response: the port's yaw
and slip of the pinned car against the 8–14° and −1.5 rad/s here. Nothing in the port was
changed.

## 17. The pinned contact, port against original (F686)

Tools: `GRID_FIELD_DETAIL=1` now also writes body slip `b` (degrees, velocity against the
pose's forward row 2) and yaw rate `w` (rad/s) and gear `g`. `GRID_SINK_TRACE` prints each
contact's full point. Port run: Nürburgring 0, seed 1, 12 Lacettis, race manager on (reference
car 11), props, characteristics, deformation parameters (§15's losing case). Evidence:
`local/corners2/pin/` (s1.*, s1b.* with the contact dump, one.sh, show.py). Original: §16's capture,
steering read at +E30 (`decode_field.py` had read +E3C, which repeats the throttle; fixed in
the local copy).

| | pinned (inside) car | outside car |
|---|---|---|
| original, before contact | slip −3…−10°, yaw −1.2…−1.5 rad/s, steer −0.5…−1.0, 27.3 → 25.9 m/s | slip −5…−9°, yaw −1.1…−1.5 |
| original, in contact (0.4 s) | slip −8…−14°, yaw −1.4…−1.8 (unchanged), steer −1.0, 27 → 16.5 m/s | yaw −1.5 → −0.6 at first touch, slip −11…−14°, steer −0.1…+0.2 (countersteer), 27 → 24 m/s |
| port, before contact | slip −6…−9°, yaw −1.3…−1.4, steer −1.0, 27.6 → 28.1 m/s | slip −5…−8°, yaw −0.5…−0.7 |
| port, in contact | yaw −1.39 → −0.06 in one tick, slip → 0…+1.5°, steer −1.0, 28 → 32 m/s | yaw −0.73 → +0.27, slip → −0.5…−3°, steer −1.0, 27 → 32 m/s |

**[V port]** The first touch (tick 909) is one impulse summing 1867 on car 0. It lands at 1.0–1.7 m
behind car 0's centre on its flank (lateral −0.9 m), with car 1 2.6 m behind and 1.79 m across.
It stops car 0's yaw in that tick: an angular impulse of about 2700 for a Δω of 1.33 rad/s, a yaw
inertia near 2000 kg·m², consistent rigid-body numbers. The lateral closing speed before it is
6.6 m/s. Afterwards the pair runs locked 1.78 m apart (the Lacettis' combined half-widths are
1.82 m) with forces of 10–60 per tick. Both cars are at full lock with almost no slip, which is
understeer, and they gain speed to 32 m/s in 2nd.

**[O]** In the original the outside car is 2.2 m behind and 1.6–1.7 m across for 0.4 s. That is
about 0.3 m nearer than the BMWs' combined half-widths of 1.89 m, and no third car is within 6 m.
The pinned car's yaw is not disturbed. Both cars stay in a 10–14° slide, and the pinned car
loses 11 m/s at full throttle.

**Ruled out [V].** Gearing: the maximum speed per gear in the port matches the original's
Lacetti (2nd 34.8 against 33.5 m/s, 3rd 44.6 against 44.5, 4th 55.2 against 55.2). The engine
is the same in 2nd at 27–32 m/s.

**Open [I].** Two things differ, and one run cannot separate cause from geometry.
- Where the first touch lands: 1.4 m behind the centre in the port, near the centre in the original.
- How deep the cars go: 0.04 m in the port, about 0.3 m held for 0.4 s in the original.

A deformed collision hull (DEFORMED_COLLISION_GEOMETRY) or the outside car's tapered front corner
would both let the original's cars overlap further. A different lever arm alone would explain why
the original's pinned car keeps its yaw. The port's contact solver and deformation path are
verified against the original instruction by instruction on supplied inputs (MAIN_CONTACT_RESPONSE,
DEFORMED_COLLISION_GEOMETRY). No step was found that departs from its decompile, so nothing was
changed.

What would settle it: an original capture of the two cars' contact records during a pinned
contact, meaning the contact points, the solved impulses (+0x3C) and the collision-hull state.
Alternatively, a port run started from the captured poses and velocities of §16 at t = 17.2 s.
The port cannot yet start from a captured field state.

## 18. The captured state injected into the port: contact and tyres match (F692)

Tools (diagnostic, `grid-opponent-race`):
- `GRID_STATE_INJECT=FILE:TICK` moves cars at that tick to a given pose with given linear and
  angular velocity through the same pose and velocity setters as a re-placement
  (`MultiRuntime::set_moving_state`). Each car keeps its own wheel spin, suspension and gear.
  Without `:TICK` each row starts with its own tick: a car can be held on a path and let go.
- `GRID_CONTROL_REPLAY=FILE` replaces cars' controls per tick. Rows may add the torque factor and four
  grips; `-` as the throttle keeps the driver's own controls.
- `local/corners2/pin/inject.py` writes both files from a `capture_grid_field.py` capture. The
  capture's c0 is port car 11 and c1..c11 are cars 0..10. Replay row n is the capture row
  nearest T + n × 0.016 s.

Set-up: the §16 field order (`--cars bmw,bmw,lac,lac,lac,bmw,bmw,bmw,lac,lac,lac,lac`), car 11
parked, race manager on, props, characteristics, deformation parameters, seed 0. All 12 cars
are injected at tick 885 with §16's state at t = 17.10 s. The leader is at about arc 678 and
27.3 m/s, the outside car 3.2 m across, not yet touching. At tick 885 the port's own front
pair runs 26.5–27.8 m/s, so the wheel spin left in place is within about 1 m/s.
Evidence: `local/corners2/pin/` (state.txt, replay.txt, injA.*, injB.*, cmp.py).

**Run B, the original's controls replayed [V port against O].** The port reproduces the
original's contact:

| t (s) | 17.42 | 17.74 | 18.02 | 18.38 |
|---|---|---|---|---|
| original leader (m/s, slip, yaw) | 25.2, −12°, −1.55 | 19.8, −9°, −1.71 | 16.8, −10°, −1.59 | 16.5 (minimum) |
| port leader | 25.8, −12°, −1.27 | 21.4, −17°, −2.06 | ≈17.7, −20°, −1.6 | 15.8 (minimum) |
| original outside car (m/s) | 27.3 | 24.1 | 24.1 | 24.6 |
| port outside car | 27.8 | 26.0 | ≈24.4 | 24.5 |

The leader slides at full lock and full throttle, keeps its yaw and sheds 12 m/s. The
outside car keeps about 24 m/s and both continue. The port's leader slides up to about 8°
further than the original's, within what one injected state can show. So the contact and tyre
response is not where the port departs from the original: no step needs bisecting.

**Run A, the port's AI from the captured state [V port].** The pair also scrubs (the leader
to 18.4 m/s) and both continue; no car is lost. The outside car's AI differs from the
original's. It holds full lock (−1.0) from 17.26 to 17.90 s while its slip grows from −9° to
−36°, and it countersteers only at 17.98 s, falling to 11.7 m/s. The original's outside car
eases to −0.1…+0.2 at −12…−14° slip (17.42–17.80 s) and keeps 24 m/s.

**What this settles [I].** §17's spin is not a contact or tyre fault. It comes from how the
port's own field arrives at the corner: car 1 is 2.6 m behind at 6.6 m/s lateral closing
speed, and the first touch lands 1.4 m behind car 0's centre. The original's touch lands
near the centre. A second, independent lead is the AI's steering in a slide: the original's
outside car countersteers at about 12° body slip, and the port's does so only past 30°.
Next: compare the AI steering path's slide correction against its decompile. Run A gives a
reproducible case without the owner.

## 19. Shibuya route 0: the F649–F679 "rise" is seed spread; the outside car's slide steering follows the ported law (F693)

**Bisect [V port].** Setup as F690 (collision-sweep): Shibuya 0, 10/11/12 cars, seeds 0–5,
props on, no reference car, prepush characteristics and deformation parameters, scored by
`local/corners/score.py`. Each revision's release `grid-opponent-race` was built in a
separate worktree (`local/bisect-shibuya`; scripts `local/corners2/shib/bis.sh`, `more.sh`):

| revision | lost (seeds 0–5) | contacts |
|---|---:|---:|
| 6ff01747 (F649) | 6 | 27,672 |
| 2b82716b (F659) | 3 | 26,560 |
| 8efcc24d (F662) | 17 | 38,765 |

8efcc24d already gives ea1688db's 17 and 38,765. Its only simulation change is the in-air
steering blend (0x77AC50, all four wheel contact words +0xC0 zero).

**How the blend changes Shibuya [V port].** No car is airborne in the race before tick 567
(seed 0, 12 cars, `/a` in the detail trace), but every car is "airborne" on tick 1. Right
after the grid placement no suspension pass has run, so every wheel's contact word is still
0. The blend then gives a steering of 0 (the slip angle at rest) instead of the ground law's
−0.06…−0.26. The two revisions' traces first differ at tick 1 (steering only), then in
speed by 0.001 m/s at tick 2, and the field diverges from there.

**Seed spread [V port].** Lost cars per seed, seeds 0–17 (each the sum over 10, 11 and 12 cars):

| revision | per seed | lost in 54 runs |
|---|---|---:|
| 2b82716b | 0 0 0 3 0 0 9 0 7 0 0 0 0 0 2 0 8 0 | 29 |
| 8efcc24d | 14 0 0 3 0 0 6 0 9 0 0 7 0 0 1 0 4 0 | 44 |

The losses cluster on a few seeds. Seeds 6, 8 and 16 lose 4–9 cars in both binaries; seeds
0 and 11 change sides. So the 6 → 17 on seeds 0–5 is one seed (0) moving, not a regression.
Shibuya 0 has a standing first-corner loss rate of about 0.5–0.8 cars per run in both. At
seed 0 on current main (12 cars), cars 2 and 3 run in RaceStart in contact from tick 500 at
38–42 m/s and spin at tick 600 (car 2: slip 13° → 80°, yaw +0.3 → +3.1 rad/s at full right
lock). Cars 0, 1 and 4 leave the ground for 7–9 ticks over the crest at arc 236–250.

The tick-1 "airborne" state is a harness start difference. The original runs physics through
the countdown, so the wheels are in contact before the AI steers; `grid-opponent-race`
without `GRID_GRID_HOLD` steers from the first tick. It is not changed here: it only moves
seeds around.

**Outside car's slide steering (F692 follow-up) [V port].** In §18's run A the outside car's
steering equals the ported law (2.7·heading error − 0.4·yaw rate) / 0.576 on every sampled
tick. It holds full right lock because its heading error grows to −0.87 rad while its yaw
rate stays at −0.7…−1.5 rad/s. The law alone gives about +0.6 rad (more than full lock)
toward countersteer at the original's −1.5 rad/s. The original's outside car at steer about 0
therefore implies a heading error near −0.22 rad. Even with the original's controls (run B)
the port's outside car yaws at −0.7…−0.9 rad/s against the original's −1.3…−1.5. So no
threshold or recovery step differs (stSlideFactor is 0 and inert, AI_DRIVER_RESEARCH §5).
The difference is the outside car's yaw response in the contact. The injected wheel and
suspension state (left from the port's own run) is the first suspect.

Next: Shibuya 0 seeds 6, 8 and 16 (losses in both binaries) as the reproducible first-corner
cases for row 93's start, and the outside car's yaw response with a fully settled injection
(inject several ticks before and let the wheels settle).

## 20. No countersteer threshold in the original; with the same inputs the port's car yaws less (F701)

Coordinator's task: find the threshold at which the original's AI countersteers (about 12°
against the port's 30°, §17–§19) and port it.

**The original has no slip threshold in its steering [V].** Reread of 0x77AC50
(`grid_re.py decompile`; master project): the ground command is
`|car state +0xD4| · [params +0x180] + [cfg +0x2C or drift +0x3B0] · (−ω·up) + G · heading error`,
followed by the all-wheels-off blend (+0xE2) and the division by the steering lock. The only
slip term is unsigned (|slip| · stSlideFactor), so it cannot make a direction-dependent
countersteer. The port's parser reads stSlideFactor = 0.0 from `ai/ai_driver_config.xml` in both
the `default` and `drift_battle` sections, so the term is inert as in AI_DRIVER_RESEARCH §5. The
other values are stAngVelFactor −0.4, driftStAngVelFactor −0.3, vehicle stAngleFactorMin 2.7 and
stProportionRabbitWhenInAir 0. The "12°" was the slip at which one car's command crossed zero in
one contact. It follows from that car's yaw rate and heading error, not from a constant. Nothing
was ported, so the first-corner matrix and Drift Battle were not rerun.

**With the same inputs the port's car yaws less [V port against O].** §18's injection 0.5 s
earlier (capture t = 16.60 s, port tick 854, under braking at arc ≈ 660) with the original's
controls replayed. Leader (slot 0, BMW), t = 16.6 → 17.45 s, before the original's contact:

| | slip | yaw (rad/s) | speed (m/s) |
|---|---|---|---|
| original | +2.6° → −12.4° | −0.29 → −1.55 | 27.0 → 25.2 |
| port, race manager on (reference car 11) | +1.4° → −5.2° | −0.19 → −1.02 | 27.2 → 28.6 |
| port, race manager off | +1.2° → −17.4° | −0.16 → −0.89 | 27.4 → 28.6 |

Open loop, the pair then separates in both port runs (no contact), because the port's leader is
already ahead. On the same steering, throttle and brake from the captured motion, the port's car
reaches about 60% of the original's yaw rate and gains 1.2–1.5 m/s at full throttle in 2nd. The
original's loses 1.8 m/s. Each car keeps its own wheel spin and suspension from the port's run;
they settle within a few ticks of the injection.

**Resolved in part (F1696, [AI_STEERING_CLASS.md](AI_STEERING_CLASS.md)):** the port gave AI
cars the player's assisted steering, which cuts the lock with speed. In the original they steer
unassisted, so the same command gave the port's car less front-wheel angle.

**What this pointed to at the time [I].** The difference behind §17–§19 is upstream of the AI's steering
law: either the car's response (tyre lateral force or drag at 5–12° slip, steering geometry)
or the per-car race manager multipliers (torque and the four grips that `set_ai_pacing` sets
each tick, which the capture does not record). Next:
- read the original's per-car pacing torque and grips in a capture (vehicle words beside +0xE00);
- a single-car steady cornering comparison (port against original on the same inputs) at
  25–30 m/s and 5–15° slip.

## 21. Yield full brake and backwards brake ported; the systematic losses are in the car's response (F753)

Coordinator's task: continue the alongside and side-by-side port (backlog rows 30/31) and run the
first-corner matrix before and after.

**Static analysis [V, disassembly and `grid_re.py decompile`].**
- The alongside drive 0x79C5A0 sets merge = cfg+0x43C, calls the squeeze 0x799630 and, when
  map+0x5C > 0, the yield 0x78EC90 → 0x789780 (AI_OVERTAKING §8.3). Every behaviour drive returns 0
  (all 16 read), so the arbitration 0x79A400 always runs the shared race drive 0x797B50 after it.
- The yield's flag +0xB2 is the request's full-brake flag: 0x78E8A0 returns full brake outside
  the ABS cap. 0x78990B..0x78992C sets it when |car state +0xD4| > 0.1 rad (0xCAFCD4). A car that
  slides while it yields brakes fully beside the other car. The port set only the follow target
  and its brake cap. **Ported.**
- The tail of 0x797B50 calls 0x7764C0. Without a reverse request (+0xAF), above 0.5 m/s, a car whose
  forward · velocity < 0 sets full brake (+0xB2) and no steer (+0xA6). It was missing from the port
  and the docs. **Ported.**
- Also read, nothing to port for the first corner:
  - 0x789D30 is a timer on cfg+0xC70 that sets req+0xB5.
  - 0x77B8F0 applies an external object's speed cap (+0x10 → req+0x84) and its follow of the
    nearest car ahead within 8 m laterally (follow distance 32, req+0xA5 below 24 m). That looks
    like race control, and its consumers are not traced.
  - The squeezed flag +0x30 of the alongside slot has no consumer in 0x770000–0x7B0000.
- Race start grip: the race manager 0x404C90 applies grip cfg+0xBFC (1.25) when the distance
  0x4022A0 (race progress × lap length) < cfg+0xBF4 (750). Progress is negative before the line
  (F649), so the original also has grip 1.25 at the first corner, as the port does. Closed.

**Matrix.** 13 routes, 10/11/12 cars, seeds 0–5 (234 starts). The race manager is on (reference
car n−1) and breakable props are on. A car counts as lost if it crashed or stalled within 1875
ticks, retired, or was wrecked. Before is HEAD F752; after is this change.

| route | before | after |
|---|---|---|
| Detroit 1 | 1 | 3 |
| Jarama 0 | 0 | 4 |
| Jarama 1 | 5 | 6 |
| Long Beach 0 / 1 / 3 / 4 | 1 / 0 / 1 / 0 | 1 / 0 / 0 / 0 |
| Nürburgring 0 | 6 | 6 |
| Shibuya 0 | 6 | 6 |
| Shibuya 1 | 12 | 3 |
| Yokohama Docks 0 / 1 / 9 | 0 / 3 / 8 | 0 / 3 / 7 |
| **total (12-car)** | **43 (16)** | **39 (19)** |
| car contacts | 194 828 | 212 381 |

By seed, before s0–s5 = 11/8/3/10/4/7 and after 10/0/0/15/8/6. The single multi-car clusters move
between seeds, for example Shibuya 1 s1 11-car (7 lost before) and Nürburgring s3 12-car (6 after).
So the net change is within the seed spread of §19. Solo identity and lap times are unchanged
(84.766 s, 82.629 s). The 12-car identity race finishes with all cars running in both builds.

**The losses that do not move [O port].** The same car is lost at 10, 11 and 12 cars, with the
same seed, in both builds:
- Jarama 1 car 7 s0;
- Yokohama 1 car 7 s0;
- Yokohama 9 car 8 s0;
- Shibuya 0 cars 1–2 s3;
- Yokohama 9 car 9 s3.

These are 17 of the 39. Two were traced with `GRID_FIELD_DETAIL`:
- *Yokohama 1 car 7*: inside a left-hand corner, in side contact (types 3/2) with car 8 from tick
  360 to 450. Both cars are at full lock. The heading error of car 7 grows from 0.4 to 1.3 rad and
  its line error from 0.4 to 11.6 m, at a yaw rate of only 0.1–0.4 rad/s. Below the line target of
  34.2 m/s it holds full throttle and runs wide into the wall at tick ~460.
- *Jarama 1 car 7*: side contact with the car on its right at tick 720 (type 3), then the yaw rate
  turns to −0.7…−1.6 rad/s against full-lock steering. Slip grows from −4° to −44° and the car
  spins. The throttle of 0.6–0.9 matches the slide lift 0x77A880 at 0.2–0.3 rad.

In both cases every AI step matches its decompile (§15, §20). What differs is how the car responds
to contact and lock, the same gap §20 measured: with the same inputs the port's car yaws at about
60% of the original's rate. Next, still needing an original capture: the per-car pacing torque and
grips, a steady cornering comparison at 25–30 m/s and 5–15° slip, and the side-contact impulse on
yaw.

## 22. Who writes the start state S; the grid hold for every track (row 161)

Static reading. Addresses are in docs/re/symbols.tsv once the symbol rows land.

### 22.1 The value path [V]

- S is the per-car start state at drv+0x3168. The request setup 0x7978D0 copies it into
  request +0xA8, and the throttle 0x783180 passes it to the grid rev 0x775BF0 (§2).
- The held object X of §2 is the behaviour-test array at ctx+0x30, read through its
  fired flags (+8):
  - stop test 0x77E7D0 (type 2);
  - wait_for_start test 0x77EC10 (type 3).
- While the car is in PreLights with S < 2, the setup writes throttle cap 0 and the force
  brake (request +0xA5). The published handbrake is on as well: §22.5.
- In AtLights with S ≤ 0 it sets request +0xAC, so 0x783180 returns exactly 1.0. S = 1 gives
  0, and S ≥ 2 gives the 0x775BF0 pulses.

### 22.2 The writer: the start controller at race-manager +0xAF0 [V]

The controller has vtable 0xCAFF68. Its constructor 0x407C40 sets the per-car array at +0x10
(capacity 0x14) and a 10.0 s value at +0xC0 (.rdata 0xCAFA58).

| Function | Effect |
|---|---|
| 0x4045C0 | set S for every car |
| 0x404570 | set S for one car (index, S) |
| 0x4044A0 | begin a hold |
| 0x404500 | end the hold: S = 0 for every car |
| 0x401A00 | clear +0xC8/+0xD0 and set `[ctrl+0xC4]+0xE44` = 1 |
| 0x401A30 | per-car timer |

Callers by value:
- **S = 1, all cars**: the intro and pan camera sequences (calls at 0x57A8B3, 0x5978DC,
  0x598070, 0x59A889, 0x59BDCD, 0x59C52B, 0x59D1D4, 0x59D330/0x59D3DE).
- **S = 3, all cars**: only 0x59D10E, in 0x59D050 (vtable 0xCDB7D0 slot 5, StateRaceIntroDrift,
  DISCIPLINES.md: a cinematic intro state). It uses 3 when its state +0x178 is 0, else 1.
- **One car**: S = 2 at 0x597825 and 0x59E1D7, and S = 3 at 0x59C33A. These are cinematic
  shots that feature one car.
- **Restore S = 0**: 0x57AACE, 0x58BED2 and 0x5985E5, through 0x404500.

### 22.3 What a race start does [V writers, I sequence]

Corrected by §24: the race intro writes S = 2 to the whole field and the drift intro S = 3;
the one-car write is the looked-at car's S = 3.

1. **PreLights**: the intro or pan camera holds the whole field with S = 1, so throttle is 0
   with the force brake. This is the 3.7 s throttle-0 phase of §2, and its length is the
   intro's length.
2. **AtLights**: the camera sequence ends, 0x404500 restores S = 0, and every car holds
   throttle exactly 1.0 until the go. This is the 3.04 s full-throttle phase of §2.
3. The random rev pulses of 0x775BF0 (states 2 and 3) appear only while a cinematic camera
   holds S = 2/3: replays, attract mode and featured-car shots. No race-start path writes
   2 or 3 for the whole field.

Still unknown:
- the writer of the AI status byte +1 (owner +0x209C/+0x20A0 are bound by 0x775750);
  [I] it is the start-lights flag;
- the `[ctx+0x14]+0x1C` flag;
- adapter +0x24A/+0x24B (readers 0x408630, 0x508A6F, 0x520xxx, 0x52Fxxx);
- the meaning of `[ctrl+0xC4]+0xE44`.

### 22.4 Port plan (every track and car; no per-track data)

- `crates/grid-app/src/drive_tick.rs` (≈227–228 `rev_state`, 273 `grid_rev`) and
  `crates/grid-tools/src/soak.rs` (≈1162–1170, 1192), held branch:
  - during the light countdown, set throttle 1.0 every tick (S = 0 semantics) and call no
    `grid_rev`;
  - if the port adds a pre-lights phase (an intro camera before the countdown), set
    throttle 0 there (S = 1).
- Keep `AiDriver::grid_rev` (states 2/3) for a future replay or cinematic path only, and
  remove the authored "2 then 3" schedule.
- Superseded by §22.5: the original does hold every car with the handbrake.
  - The port's reconstructed controls engage the clutch with the handbrake (drive_tick.rs
    ≈77).
  - Change the hold input only after a launch comparison: the clutch behaviour may differ,
    and §3 shows the launch gap is not caused by the hold.
- Validation:
  - a unit test that every held tick returns throttle 1.0 for each start-lights length
    (Donington 4.0 s, the 5.0 s tracks, Yokohama 2.0 s from `start_lights.rs`);
  - one matched Donington start against the §7 capture: engine speed at the go and the
    0–3 s gaps.

### 22.5 The hold itself is the handbrake, for every car (row 302) [V code]

Static reading of the input stage 0x828670 (vtable 0xD0128C, constructor 0x83A780). One stage
serves the whole race and walks every car's controller, the AI's and the player's. Before it
copies a controller's packet to the car (0x996220 id 8 = vehicle +0xE38), it applies its hold
state (stage +0x30, race object +0x43C; jump table 0x828C84):

| State | Packet of every car |
|---|---|
| 0, 1 | handbrake = 1, bytes +8/+9 = 0; throttle, brake and steering pass |
| 2 | as 0, and throttle, brake, +0x10 and the gear = 0 |
| 3 | an AI car as in state 2; a human's packet is not touched |
| 4 | nothing is changed |

- The constructor sets 2. "Racing Race State" (0x5EA3D0) sets 4 at the go. StateRaceIntroDrift
  sets 1 (0x59D050) and restores the old value on exit (0x598180). The script action 0x62A230
  sets 2, 0 or 4 for its values 0, 1 and 2.
- The live countdown of row 332 (LAUNCH_AND_GRID_START.md) has handbrake 1 while the player's
  throttle passes, which is state 0 or 1. The state is not per car, so the AI cars are held the
  same way [V code, no AI car was captured].
- The forced brake (request +0xA5) comes on top of it, only in PreLights. At the lights an AI
  car has throttle 1.0, brake 0 and handbrake 1, the same as the port's hold.
- So the port's hold needs no change. The one difference is the published brake before the
  lights, at a standstill with the handbrake on; it ends before the lights start.

## 23. Milan route 0: car 9's three-wide loss is the formation, not an AI rule (F1386)

Coordinator's task: on the port's Milan first corner (the AI_LIVE_ROWS_2026_12 field: 12 cars,
mixed BMW/Lacetti, car 11 parked), car 9 (d10) goes three wide at about 46 m/s into the wall and
retires. Find the root cause in the shared AI path (braking point, line choice or side-by-side
spacing) against the original. Evidence: the capture `local/driving/ai-rows-20261212/race1.dec.tsv`
(main checkout) and the port runs `port1`/`port2` there. The worktree runs are under
`local/fc/` (`dbg/`, `dbg3/`, `rp/`, `base/`), kept in the main checkout's `local/fc-milan-20261212/`.
The port car k is the original's driver d(k+1).

**The sequence in the port [O, port GRID_FIELD_DETAIL, AI seed 0].**
- Cars 8 and 10 are both on car 9's right: slot R11 for car 9, slot L10 for cars 8 and 10. The gaps
  are 3–5 m at t 31.4–32.2 (arc 690–740).
- Into the right-hander the look-ahead limit clamp 0x782D20 brings every planned offset towards 0:
  - car 8: +5.9 → +0.9 m;
  - car 10: +6.2 → +1.0 m;
  - car 9: held at 0.0, the same pattern as §15.
- The gaps fall to 0 at tick 1440 (t 33.0). There are contacts (types 4/1/8), and the heading errors
  of cars 8 and 9 grow to 0.65–0.69 rad. Both retire at tick 1490.

**The corner braking point matches [O].**
- The point where each car starts to brake, projected onto the original d2's path, is within ±7 m
  of the original's for every car that brakes for the corner itself: d3 −5, d4 +6, d6 −7, d9 −7 m.
- Car 9 brakes 18 m (0.3 s) later than the original d10. In the original, d10 was following d8
  straight ahead: `fol` = d8 from t 32.4, then d9 from t 32.8. Like d9, it lifts at 32.4 because of
  that follow.
- In the port, car 9 has cars beside it and none ahead. Its onset, 371.6 m, lies inside the field's
  corner-only spread of 355–378 m.

**Brake for a vehicle and the path scan match the decompile [V].**
- 0x78F6F0 (`brake_for_vehicle`) reads only the scan's kept obstacle.
- The pass test is the heading dot above |cos pass_angle| and a lateral gap above the buffer.
- On the similar-heading branch, the distance is the other car's rear minus our front along our
  heading, and closing is the difference of the two speeds.
- The separation is remapped by closing, then by speed. The multiplier runs from 1 to
  extra_prediction + prediction_ratio. The 0x78CA20 safe test and the follow distance (sep2 below
  cruise speed, else 100) are the ported code line for line.
- 0x78B560 takes the relative velocity as own +0xA0 minus record +0x90 (both velocities), as the
  port does.

**What differs is the formation [O].**
- When a car is straight ahead (8.5–12 m, |lateral| < 1.8 m, closing) and the own car is above
  45 m/s in Alongside or Overtake:

  | | frames | kept obstacle = that car | no obstacle | follows that car |
  |---|---|---|---|---|
  | Original | 718 | 0.65 | 0.15 | 0.52 |
  | Port | 1129 | 0.31 | 0.45 | 0.12 |

- The scan's skips in the port are mostly the lateral test of the 500 m sweep, with sideways relative
  velocity, for example closing 0.8 m/s at 2 m/s lateral.
- Against the car straight ahead (heading difference below 1.5°):

  | Median | Original | Port |
  |---|---|---|
  | lateral relative speed | 1.5 m/s | 2.0 m/s |
  | closing | 3.5 m/s | 1.9 m/s |

  So the port's cars more often run beside a car than straight behind it. Each car's own lateral
  speed is similar: median 1.5 m/s in the original and 1.7 m/s in the port.
- The formation splits early, from the race-start draws:
  - [O] The original d9 left race_start at t 21.16 at 46.2 m/s. The port's car 8 (d9) left it at
    19.49 at 35.0 m/s, drifted across (offset +0.5 → +3.0), and car 9 picked the other side.
  - [V] 0x78A8F0 draws the end speed uniformly from rsEndSpeed1/2 (30/50) per car. The
    original's generator is not identified, so per-car draws cannot match. Both fields spread
    over 31–49 m/s.
  - [O] The offset jump at the race_start → race switch is original behaviour too: d3's offset goes
    −1.39 → −0.29 m in one sample.
- Partial throttle above 45 m/s in Alongside is 15% of frames in the original and 5% in the port.
  This is an observation only; it may come from the pedal filter or the car's response (§20).

**Seeds [O].** The same field and exe (main 6e9a2d6bb, `local/fc/rp.ps1`, 2500 ticks) over AI seed offsets 0–5. The parked reference car 11 retires as ai-failure at tick 1251 in every seed, as designed (§6 of AI_LIVE_ROWS_2026_12):

| seed | first-corner losses |
|---|---|
| 0 | car 9 (tick 1541), car 8 (1592) |
| 1 | car 1 (1275) |
| 2 | none |
| 3 | none |
| 4 | cars 8, 2, 3 (1525–1663) |
| 5 | cars 6, 2, 8 (1517–1678; car 8 lost a wheel) |

Car 9 is lost only with seed 0, the default that `port1`/`port2` used, so "every run" was one seed run twice. The first corner still costs 0–3 cars per seed in this field, and the cars differ by seed. The single original capture lost none. That rate is open and stays with §20/§21 and CAPTURE_BACKLOG row 1.

**Verdict.**
- No AI rule on the path differs from the decompile: braking point, line choice, the
  `brake_for_vehicle` scan and pass test, the alongside squeeze 0x799630 and the clamp 0x782D20.
- The loss needs a formation that puts three cars abreast into the clamp. That formation comes from
  per-car random draws, plus the car-response gap of §20/§21.
- No code change was made, and no per-track change.
- Still open:
  - an original capture of a three-abreast entry, to see whether the original gives way there
    (CAPTURE_BACKLOG row 1);
  - the yaw response of §20.

## 24. The intro and pan cameras' start states, ported (row 260, F1427)

Static reading of the camera states (vtable slots: 3 enter, 5 activated, 6 update, 10 exit,
13 cue handler). Code [V], sequence [I]; no live capture.

| State (vtable) | Function | S written |
|---|---|---|
| StateRaceIntro (0xCDB6E8) | enter 0x59DC10 (write at 0x59E1D7) | 2 for every car except race-info +0x2B0 entry 0, which goes to 0x404740 and gets no write |
| | next shot 0x5977B0 (0x597825) | 2 for every car, at each new featured shot |
| | cue handler 0x59BE60, `start_look_at` (0x59C33A) | 3 for the looked-at car only |
| | `end` cue (0x59C52B), sequence end (0x5978DC), list exhausted 0x597FB0 (0x598070), skip action 0x25 in update 0x59BCC0 (0x59BDCD) | 1 for every car |
| | exit 0x58BAF0 | 0 (0x404500) |
| StateRaceIntroDrift (0xCDB7D0) | slot 5 0x59D050 (0x59D10E/0x59D1D4) | 3 if `results_sequence` (+0x178) is 0, else 1 |
| | update 0x59D220: skip (0x59D330), after the 1.1 s pre-fade hold (0x59D3DE) | 1 when +0x178 is 0 |
| | exit 0x598180 | 0 |
| StateInGamePanToVehicle (0xCDB184) | enter 0x57A840 (0x57A8B3) | 1 for every car |
| | exit 0x57A9C0 | 0 |

- 0x59A889 is never reached. Nothing writes S at the lights or at the go: each camera state's
  exit has already restored 0. Every set-S call also reloads the controller's 10 s timer
  (+0xD0), which looks inert [I]. S before the first intro write is unknown [I: 0].
- So a career race with the head cam: S = 2 (the looked-at car 3) through the intro, 1 from its
  `end`, then 0. With the pan: the same, then 1 during the pan and 0 at the pre-light wait. The
  drift intro (Pro Touge, Drift GP): 3 through the intro, 1 after its pre-fade hold, then 0.
  Restart Race and the no-intro disciplines run only the pan (S = 1, then 0) or nothing.
- The `end` cue also asks for `fade_to_black` (0x476890 with 1) [D], and the state returns `complete` only when no fade is
  active or requested (0x57DB70, screen manager +0x5C and +0x60) [D]. So S = 1 holds while the picture fades, and the exit's 0
  comes under the black. How much of the original's last 0.8 s of black lies after the exit is open [I: the two-frame delay];
  the port leaves them out (FRONT_END_FLOW.md).
- The port takes race-info entry 0 to be the player [I]; the player's own controls never use S.
- This matches the live restart of §2 (3.7 s at throttle 0 during the pan, then 3.04 s at
  1.0), and corrects §22.3, which had the field at S = 1 during the intro.

Port: `race_start::Presentation::start_state(car)` maps the presentation phase to these values
(Reveal/Approach: the intro's own writes from `reveal::Reveal::start_state`; Pan: 1; Waiting,
Prepare, Handoff, PreLights and Lights: 0), and `drive_tick` holds each opponent with
`AiDriver::held_throttle(state)`: 1 → throttle 0, 2/3 → the 0x775BF0 rev pulses, 0 → 1.0. The
presentation runs for every offline grid discipline (standard races, Pro Touge, Drift GP, Race
Day Battle and Derby without the intro), so they share one path; runs without a presentation
(the soak, scripted tests) keep S = 0. Tests: the race_start presentation tests assert S in
every phase for the pan, the head cam, the Grid `race_intro` (featured 2 → 3, field 2 → 1),
Pro Touge and Drift GP (3, then 0), and restarts.

Remaining differences, each with its own backlog row:
- closed (F1694, row 302): the original holds every car with the
  handbrake too (§22.5);
- closed (F1694, row 303): the original's rev pulses also draw from the driver's own MT19937
  (driver +8, passed by 0x79ED20 to the control object 0x792900), so the intro's length shifts
  the driver's later draws there too. The port restarted the pulse when the state changed; the
  original keeps the phase and timer and swaps only the ranges. The port now does the same;
- closed (F1694, row 304): the game and the soak skip the race manager while the grid is held
  since F336. Only `grid-opponent-race` with `GRID_GRID_HOLD` ran it from tick 0. The original's
  tick 0x4093B0 returns while the race time equals 0 (64-bit comparison 0x908520).

## 25. The matrix recounted; the car-response gap was the steering class (F1696)

**Method.** `tools/ai_loss_matrix.py`: 13 routes, 10/11/12 cars, seeds 0-5 (234 starts), 2000 ticks,
breakable props on, race manager on (reference car n-1), skills from the local
`ai-driver-characteristics.tsv` on every side. A car is *out of the race* when it retired, was
disqualified or covered less than half the field's median distance (the rule of F1419-F1492). A
*stall* is a car that exceeded 10 m/s and then fell below 3 m/s; it often drives on. F753 used a
third rule, so its 43 -> 39 cannot be compared with either number.

| build | out of the race | stalls and out | contacts |
|---|---:|---:|---:|
| F1419 / F1492 before / F1492 after, as recorded | 75 / 76 / 59 | not counted | not comparable |
| main ce35ee6d2 | 41 | 437 | 676,921 |
| with the suspension travel cap (F1675) | 52 | 386 | 569,901 |
| with the AI's own steering class | **0** | **61** | 481,848 |

The cap's change is within the seed spread (0.047 ± 0.036 per run). The steering class is not.

**What §15-§21 measured [V].** The original's AI cars steer without the player's steering aid; the
port's had it ([AI_STEERING_CLASS.md](AI_STEERING_CLASS.md)). The aid cuts the lock in proportion to
speed, so the port's car yawed about 40 % less on the same command (§20) and could not follow its
line beside another car (§15, §17, §21). The path curvature per steering command now matches the capture
to within 10 % at every speed from 20 to 56 m/s. None of the 17 systematic losses of §21 is left.

**The 61 stalls left [V port].** Each lost run was replayed with its race-manager events.

| the stall | count |
|---|---:|
| of a car carrying out a scripted `brake_spin` (AI mistakes, trigger `major_errors`) | 36 |
| of another car, less than 900 ticks after such a spin | 19 |
| with no scripted spin before it | 6 |

So the mistakes feature of the original (AI_MISTAKES_PACING_RESEARCH, `major_errors`) causes 36 of them.
A control run confirms it: with the mistakes switched off, the same 234 starts lose 10 cars in 4 starts instead of
68 in 40 (build with the later front-point progress, whose own count with mistakes on is 68, not 61).
For the 19 that follow one, contact or avoiding it is likely but was not traced one by one [I]. Of the 6 others,
5 are Long Beach 0 (11 cars, seeds 1 and 2; 12 cars, seeds 0 and 3) and 1 is Nürburgring 0 (12 cars, seed 5).
No car is out of the race in any run.

The capture of an all-Lacetti start (§15) and of an injected contact (§18) are no longer needed to
explain losses. The squeeze distance in 0x799630 is still ported from the decompile only.
