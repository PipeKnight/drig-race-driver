# Start formation: how the original places a field on the grid

Status: 2026-12-12, Claude Code (Task 4 of the AI/race-rules series; F1386 traced the Milan
first-corner losses to the start draws). Static analysis of the hash-pinned
`grid-unpacked.exe` (sha256 `aac46a64...4f34514`) through `tools/re/grid_re.py` and the
master Ghidra project (read-only), plus an isolated in-process run of the original placement
(section 6). Private pseudocode stays in `local/re-cache/`; evidence in this worktree's
`local/sf/` and `local/formation/` (copied to the main checkout's `local/formation/`).

Tags: [V] read in the code or measured, [I] inferred.

## 1. Summary

| Question | Original | Port before | Port now |
|---|---|---|---|
| Slot order | grid position → `slot_NN` (RACE_RULES_RESEARCH.md section 5) | same (`race::grid_slot`) | unchanged |
| Longitudinal offset, standing start | car front on the slot's front edge (mode 1) | same, bit-exact (LIVE_SPAWN_CAPTURE.md) | unchanged |
| Lateral offset | uniform in ±(slot half width − car half width) when positive, from the grid manager's Mt seeded `0x12345678` | always 0 | ported (`source_vehicle::Formation`) |
| Rolling start | only test drive (game mode 4): 0.95 × route speed | not modelled | not modelled (section 5) |
| AI start-reaction draws | per-driver Mt seeded from the performance counter | per-driver Mt with an authored seed | ported generator, authored seed (section 4) |

The only difference in the shared start path was the random lateral offset. It is now in the
one path every race uses (`Runtime::load` / `load_in_formation`, `Runtime::grid_pose`, the
multi-car field `multi::load_deforming_on` and the Drift GP pair), so every track, discipline
and car gets it. On most grids it changes nothing: the slot is narrower than the car
(section 3).

## 2. Placement chain [V]

- `0x916F20` place_field walks the vehicles (`0x9AD030` count, `0x9EE370(i)`). It skips a car
  whose slot (`+0x2E4C`) is negative or whose status (`+0x6C`) is 3 or 4, and calls
  `0x915A40(car, slot, mode = car+0x2E50, group = manager+0x23C)`. Callers: `0x5BF7E0`,
  `0x600520`, `0x60DB40`, `0x65B2C0`.
- `0x915A40` builds the start-speed pair: `{0, absolute}` by default, `{manager+0x244,
  manager+0x248}` for a rolling group (type 2). It calls `0x9159D0(car, slot, rng =
  manager+0x24C, &speed, mode)`.
- `0x9159D0` picks mode 0's meaning from the group type: 1..5 → mode 1, 6 → mode 3, other →
  mode 2; finds the slot record (`0x911790`) and calls `0x915270`.
- `0x915270` grid_pose_in_slot (thiscall on the slot; stack: vehicle, rng, mode, speed). The
  slot rectangle has corners A `+0x20`, B `+0x30`, C `+0x40`; heading A − C; across B − A.
  - Half width w: the collision hull's max X from `0x9B8750` vehicle_body_extents.
  - slack = |B − A| · 0.5 (`0xCAF88C`) − w, with the SSE reciprocal-square-root length the
    port already reproduces (`spawn::reference_length`).
  - slack > 0: lateral = `0xA683B0 float(−0.0 − slack, slack)` on the rng (call at
    `0x9155AC`, `ecx = [ebp+0xC]`); x87 `lo + genrand · 2⁻³² · (hi − lo)`. Otherwise 0 and no
    draw.
  - mode 1: centre + lateral along the unit B − A + (length/2 − front) along A − C.
    mode 2: longitudinal (|rear| + |front|)/2 − |front|. mode 3: lateral only.
  - Then `0x915170` start speed: the pair's value if its flag is set, else value × the route
    speed at the point (20 m/s fallback); the pose and speed go to `0x9EF040`.
- `0x916DB0` grid-manager ctor (from `0x6791F0`, race-world setup): `+0x244 = 0.0`,
  `+0x248 = 1`, and `0xA68440(0x12345678)` seeds the Mt at `+0x24C`. Of the 52 callers of the
  seeder this is the only one on `+0x24C`, so the stream is not reseeded during a race [V];
  a new race builds a new manager [I]. A restart keeps it (section 8).

So the lateral offsets of one field are a fixed sequence: the n-th car (in place_field order)
that has room takes the n-th draw of `Mt(0x12345678)`. Cars without room take no draw.

## 3. Where the lateral offset applies

Slot survey over all 92 routes' `grids.pssg` (`local/sf/slots.py`, `slots.tsv`), slot width
|B − A|:

| Width | Groups | Routes |
|---|---|---|
| 1.0 m | standing 964 slots, rolling 59 | most circuits (Donington, Istanbul, …) |
| 1.61 m | standing 256, rolling 8 | Le Mans, Milan, Washington |
| 2.0 m | standing 140, rolling 10 | Shibuya routes 0–7, Detroit routes 8–9 |
| 2.0 m | drift_intro 168 | all Drift GP intros |

Collision-hull half widths of the 44 cars (`local/sf/ned/`) run from 0.577 (fmj) to 1.067
(390); the Lacetti is 0.9133. So:
- 1.0 m slots: no car has room; the field lines up on the slot centres as before.
- 1.61 m slots: only the narrowest cars (fmj, df3) draw.
- 2.0 m slots (Shibuya, Detroit stadium, drift intros): 25 cars draw, up to ±0.42 m.

The F1386 Milan field (Lacetti-class cars) therefore starts exactly as before: the grid
formation was already faithful there, and F1386's other cause, the AI start-reaction draws
(section 4) and the car response gap, remains.

## 4. AI start draws [V]

The race_start activation `0x78A8F0` makes five `0xA683B0` draws and `0x78A740` one lane
draw, all on `[context+0xC]`. The context is built at `0x79CAA0` from the behaviour manager
at driver `+0x2AA0`; context `+0xC = *(manager+4)`, which the manager ctor `0x79C750` stores
from its third argument. The driver ctor `0x79EA20` passes driver `+8`, an Mt seeded at
`0x79EA45` with `0xA6BBF0()` (the performance counter) × 10000. The original's start
reactions, including the race_start end speed uniform in rsEndSpeed1/2 that F1386 found
with an "unidentified generator", therefore differ on every run and cannot be reproduced.

The port draws from a per-driver Mt with the original's seeding and `float(lo, hi)` (`ai_driver.rs`;
row 356 c), seeded with `mix_seed` of an authored seed. Owner decision (2026-12-12): the starts differ from race to race, as in the
original, but the timer seed is not ported (F320). `crates/grid-app/src/ai_seed.rs` draws a fresh base for every race and
every Restart Race. Opponent i gets base + i + 1, the race manager (conveyor cars, scripted mistakes)
gets the base itself (F1721; it used `0x5eed` in every race before), and the game logs
`ai_seed base=0x... source=race event=race|restart`. `[diagnostics] ai_seed` (`GRID_AI_SEED`, hex or
decimal) fixes the base, `source=override`, to re-run a race. Scripted runs (`--drive-ticks`)
use `0x5eed`, `source=pinned`, the seeds every race had before. grid-tools (soak,
grid-opponent-race and the `tools/identity.tsv` digests) seeds its drivers from `0x5eed` as
before, so those runs are unchanged. Backlog: the intentional-differences table and row 278.

## 5. Rolling starts [V]

`0x914560` select_race_grid_group(kind, subroute, speed, flag) writes the group (`+0x240`)
and the speed pair (`+0x244`, `+0x248`). The race caller `0x6333C0` passes kind 2
(start_rolling) with speed 0.95 (`0xCB0DB0`) and flag 0 only when the game mode
(`[game+0x23D0]+0x50`) is 4, test drive; every race passes kind 1 (standing), 0.0, flag 1.
Other callers: kind 1 at `0x57D6B5`, kind 5 at `0x583E56` and `0x5C57AA` (Drift GP pair),
kind 1 + subroute at `0x5BF96A`. Races are always standing starts. The port has no rolling
start; a test-drive mode would need it (start speed 0.95 × route speed, rolling slot).

## 6. Validation

- Unit tests: `spawn::tests::lateral_slack_is_half_the_slot_width_less_the_car`,
  `source_vehicle::tests::formation_draws_only_where_the_slot_is_wider_than_the_car`
  (draw order, bounds, no draw without room).
- Game-data test (ignored, GRID_GAME_ROOT):
  `formation_offsets_follow_each_routes_slot_widths` over Milan, Donington, Shibuya and the
  Detroit stadium with the Lacetti, and Milan with fmj.
- Isolated original: `tools/probe_grid_formation.c` (built by
  `tools/build_grid_formation_probe.cmd`) maps the pinned image, seeds an Mt with the
  original `0xA68440`, and runs `0x915270` mode 1 with its random branch, `0xA683B0` and
  Mt_next `0xA682A0`. `grid-probes --bin grid-formation GAME_ROOT local/formation/run`
  writes the same slots and the port's centres; `py -I tools/validate_grid_formation.py
  IMAGE local/formation/run` compares the X/Z words. Results: section 7.

## 7. Results [V]

`grid-formation` + `validate_grid_formation.py` on 2026-12-12 (pinned image, seed per group
re-applied when the group changes, place_field order = slot order): **116 slots, 76 random
draws, 0 differing X/Z words** (`isolated_formation_cases=116 seeds=7 error=0`; evidence
`local/formation/run1/`).

| Group | Slots | Draws | Max slack m | Max lateral m |
|---|---|---|---|---|
| Milan route 0, Lacetti | 16 | 0 | 0 | 0.001 (slot centre rounding) |
| Milan route 0, fmj | 16 | 16 | 0.229 | 0.209 |
| Donington, Lacetti | 20 | 0 | 0 | 0 |
| Shibuya route 0, Lacetti | 12 | 12 | 0.087 | 0.075 |
| Detroit route 8 (stadium), Lacetti | 20 | 20 | 0.087 | 0.079 |
| Detroit route 8, fmj | 20 | 20 | 0.423 | 0.386 |
| Shibuya route 0, Lacetti/stk/fmj alternating | 12 | 8 | 0.423 | 0.364 |

The mixed group checks that a car without room (stk, half width 1.062) takes no draw, so the
next car takes the following one; the x87 versus f64 evaluation of `0xA683B0` rounded to the
same f32 in every case.

## 8. Restart Race continues the stream [D] (F1427)

Static trace (row 279):
- StateRestartRace `0x59B1B0` posts a race reset. Its handler `0x65B2C0` is registered by the
  race-world setup `0x6791F0` (update_task_init) and also called from `0x669700`. It calls
  `0x6333C0`, then place_field `0x916F20`, then `0x5BF7E0(0)`, all on the race's existing
  grid manager.
- The manager's Mt at `+0x24C` is seeded only by its ctor `0x916DB0`, called from `0x6791F0`
  (section 2). A restart does not run `0x6791F0`, so it builds no new manager.
- So each restart places the field again with the **next** draws of the same stream: on a grid
  with room, every Restart Race gives new lateral offsets. The port's restart restored the
  initial world and repeated the first race's offsets.

Port: the runtimes keep their grid slot and the formation stream after the load
(`Runtime::grid_slot`/`formation`, `MultiRuntime::formation`). `MultiRuntime::regrid` (the
field, player included, in load order) and `Runtime::regrid` (a car alone) draw the next
offsets after the reset and move each car with room to its new grounded grid pose; a car
without room takes no draw and keeps its pose, as in the original. The app's Restart Race
(`drive_tick::restart`) and the soak's reset call them, so every track, car and discipline
takes the same path. On grids without room (Donington, Milan with saloons) a restart stays
bit-identical to the first start.

Test: `multi::tests::restart_places_the_field_again_continuing_the_formation_stream` (Shibuya
with room: each restart moves each car by exactly the difference of consecutive draws;
Donington: no draw, the same poses; the field then ticks).

## 9. How often a field is placed [D] ([F2137](../log/F2137.md), rows 300 and 301)

Place_field `0x916F20` has four callers, and one of them, `0x60DB40`, is a debug key handler.

- **First race: twice.** The loading task `0x615850` places the field when the last car is in (state 8,
  `0x600520`). The race set-up `0x669700` then ends in the reset handler `0x65B2C0` (call at `0x669FD4`,
  no condition), which places it again. The cars stand at the draws n + 1 to 2n.
- **Restart: once more**, by the reset handler.
- **Drift GP: once more each time.** `0x5BF7E0(0)` at the end of the reset handler selects the standing
  group and calls place_field again when the event's format is 3. The intro stages its pair
  (`0x5C54D0`: group 5, one draw per car with room), and its end (`0x5BF7E0(1)`, `0x598180`) places the
  field again.

**Recorded** ([F2139](../log/F2139.md)) [V]: Shibuya, 12 cars, three restarts of one race. Eight cars have room (slots 2 to 7, 9
and 10). Their side offsets are the draws 17 to 24, 25 to 32 and 33 to 40 of `Mt(0x12345678)`, 1.9 mm rms; the next best
assignment is 29 mm off. So the first field took 16 draws, two placements, and each restart took one. The Drift GP was not
recorded.

The port loads the field with the draws 1 to n and places it once per restart. It is left so: the offset is
another draw from the same range, at most 0.42 m on the 2 m slots of Shibuya and Detroit's stadium, and
nothing on the other grids. Nobody can see the difference.

Modes 2 and 3 of `0x915270` belong to groups of other types than 1 to 5. The game selects types 1, 2 and 5
only (section 5), so no car is placed by them.

## Open

- Rolling start for a future test-drive mode (section 5, row 277).
