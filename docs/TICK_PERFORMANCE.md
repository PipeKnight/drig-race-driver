# Shared-world tick performance

15 October 2026, Claude Code. Goal: a 12-car shared-world race tick fast enough for the
original's 60 fps (16.7 ms frames) with headroom, **without changing any simulation result**.
Scope: `crates/grid-world` and `crates/grid-tools` physics/world code only. AI driving,
track/route loading and the app were not changed.

## Result

The per-tick cost is now about one seventh of what it was without deformation, and under a
quarter with deformation. Results are bit-identical to the starting revision.

| Configuration (12 cars, Donington) | Before (32e747e) | After | Speed-up |
|---|---|---|---|
| Shared world, no deformation | 8.8 ms/tick | 1.3 ms/tick | ~6.9x |
| Shared world, every car deforming (windowed race) | 10.3 ms/tick | 2.2 ms/tick | ~4.6x |

Method: `grid-opponent-race ROOT CD01 BP01 12 3000 ai` with `GRID_AI_CHARACTERISTICS`
(and `GRID_DEFORMATION_PARAMETERS` for the deforming row). Process CPU time is pinned to the
P-cores (affinity 0xFFFF on the i7-12700, 8P+4E), and runs alternate before/after. The
2.1 s startup (a 1-tick run) is subtracted and the result divided by 3,000 ticks. The machine
was shared with several other sessions, so loads up to 100% made single runs vary by up to 2x.
The table uses the quiet interleaved rounds.

After the rebase onto `origin/main` cae12d9 (F305), the same harness ran with the machine at
99–100% load, so absolute values are higher but the ratios match:

| Configuration | cae12d9 | After rebase | Speed-up |
|---|---|---|---|
| Solo car, whole 2-lap race (11,018 ticks) | 0.91 ms/tick (10.3 s CPU) | 0.08 ms/tick (1.2 s CPU) | ~11x |
| 12 cars | 10.4 ms/tick | 1.7 ms/tick | ~6x |
| 12 deforming cars | 14.1 ms/tick | 3.0 ms/tick | ~4.7x |

The original's 60 fps frame budget is 16.7 ms. The shared world now uses about 8% of it
without deformation and 13% with deformation, single-threaded.

## Identity checks

Before/after binaries are built from identical `grid-opponent-race` sources, so the comparison
is like for like. The baseline is the starting revision with only the race tool patched. After each rebase it
is `origin/main` with only the race tool patched: cae12d9 (F305), then 44f1087 (F308, race
rules and visual damage) and db7dcaa (F309 driving assists, the final base). The race tool
gained two diagnostics:
- `GRID_DEFORMATION_PARAMETERS=<DF01>` runs every car with source deformation, as the windowed
  race does;
- a final `state carN hash=…` line per car: FNV-1a over all vehicle and physical words, plus
  the deformation bulk-call and record counters.

Outputs were compared byte for byte with `cmp` after each optimization step:

| Scenario | Checked values |
|---|---|
| Solo AI, Donington, 14,000 ticks | laps exactly 88.42029812185638 / 86.28228501935392 s, state hash a4a35f899a490c36 |
| 12 cars, Donington, 2 laps | 11,765 ticks, car_contacts=579, classification, pair contacts, all 12 state hashes |
| 12 deforming cars, Donington, 2 laps | 11,988 ticks, car_contacts=874, dents (bulk calls/records), all state hashes |
| 12 cars, Nürburgring `--route tracks/europe/nurburgring/route_0` (after the F304 rebase) | 14,000 ticks, car_contacts=5360, full output and all state hashes |

The full test suite passes on 3852824 (F310 tyre smoke, presentation only, over db7dcaa): 316 tests with `--include-ignored` and absolute
private paths, 0 failed. Clippy (`-D warnings`) passes too. This includes
the shared-world tests that compare the multi-car runtime word for word with the single-car
runtime, with and without deformation.

## Profiling method

No ETW profiler (samply, WPR/xperf) can run in this non-elevated session. A new
independently authored user-mode sampler, `tools/sample_profile.py` (see
[TOOLCHAIN](TOOLCHAIN.md)), does the job:
- it suspends each thread of the target about every millisecond;
- it walks the stack with the system DbgHelp `StackWalkEx` (inline frames from the PDB);
- it reports self/inclusive shares, call paths and per-source-line shares (`--lines-in`).

Builds for profiling use `CARGO_PROFILE_RELEASE_DEBUG=limited cargo build --release
--target-dir target/profile`. Reports stay in the session scratchpad and are not published.
DbgHelp labels the statically linked CRT `memcpy`/`memset` as `_NLG_Return2`.

## Profile before (12 cars, 4,000 ticks, share of the race thread)

| Inclusive | Path |
|---|---|
| 70% | `Track::body_contacts`: static track/prop/boundary contacts of each car body |
| 60% | `packed_contacts::calculate` per overlapping chunk |
| 34% | `packed_candidates::collect_decoded`, of which about 22% re-checked every chunk vertex for finiteness on every call |
| 9% | `collision_mesh::Mesh::world_bounds`, recomputed for every chunk with the same pose |
| 15% | `vehicle_manager` (suspension rays, 135 KB vehicle-state clones) |
| 8% | `Vec` clones of vehicle state |
| 1.4% | car-pair hull triangles |

A temporary counter build (since removed) found where the work was going. Per tick, the 12
cars made 2,952 candidate collections: each car's bounds overlapped about 245 track chunks,
because every chunk's root bounds span the whole circuit. They popped 23,034 tree nodes,
visited 445 leaf triangles and accepted only 6.4 triangles. They also ran 8,676 surface-sheet
lookups, each a linear key search. Nearly all of the body-contact time found nothing.

## Changes (all result-preserving)

1. **Static checks once** (`packed_candidates::mesh_valid`, `packed_contacts::check`). The
   per-call checks that depend only on immutable track data (every vertex finite and at most
   1e6, counts, root bounds, material indices below 8) run once per track chunk, the boundary
   and each prop box. Every check shares one error message, so evaluating them in a different
   order or earlier cannot change an outcome. `packed_contacts::Known` carries the body's
   `world_bounds` and the direction check across the queries of one body, which removes
   identical recomputation.
2. **Bit-set candidate stamps.** The collector deduplicates triangle IDs below 4096 with a
   512-byte bit set instead of zeroing and moving an 8 KB `[u16; 4096]` table per call. The
   public `Output::stamps` is rebuilt from the bit set and is identical. The `Known` query
   functions return only contacts.
3. **Provable chunk skip** (`Known::misses`).
   - `check` records the vertex bounds of every reachable triangle, but only when an unculled
     traversal of the chunk's tree meets no structural error (missing node, leaf, triangle or
     vertex; depth over 64; more than 1,000,000 visits). A culled traversal visits a subset
     of those nodes at the same depths, so it cannot fail either.
   - If every check passes and the body's bounds are more than 4 m beyond those triangle
     bounds on some axis, no triangle passes the collector's centred overlap test. Values are
     bounded by 1e6, where one f32 ulp is 0.0625, so 4 m covers the rounding.
   - Such a query therefore returns no contacts and no error. `Track::body_contacts` skips it,
     together with its surface-sheet lookups: `sheet` is now consulted only for shapes the body
     can reach, and the simulation's closure is pure.
   - A unit test (`known_queries_match_and_misses_are_empty`) compares the known and plain
     queries over a grid of poses and checks that every miss is empty.
4. **Prop box grid** (`entity_geometry::BoxIndex`). The 2,066 route prop boxes are bucketed in
   a 16 m x/z grid, and a query visits candidate boxes in ascending data order. A box whose
   bounds overlap the query is always a candidate; non-finite bounds cover the whole axis. The
   per-box AABB test, the capacity break and the order are unchanged. A unit test checks the
   superset property on random boxes, including NaN and infinite bounds.
5. **Wheel rays** (`packed_world::query_sequential`). These rays no longer build a ~300-entry
   shape list per ray and no longer run the O(n²) duplicate-ID check, which cannot fail for
   IDs 1..=n. Sequential IDs are looked up directly.
6. **Car pairs** (`body_geometry::WorldHull`). Each car's world hull triangles, vertex list,
   bounds, leaf tree and checks are built once per provider call, lazily at first use. The
   hull used to be rebuilt for every pair, about n²/2 times per call. Building lazily keeps
   any error at the same point.
7. **Fewer 135 KB state copies.**
   - The shared-world tick stages only the car, not each car's unused single-car world.
   - `vehicle_manager::calculate_with_world_{contacts,publication}_staged` and
     `vehicle_job::calculate_staged` take the staged copy by value, saving two clones per car
     per tick. The `&State` entry points are unchanged and still leave their input untouched
     on failure.
   - A deforming car copies its `BodyGeometry` only when a publication actually rebuilds it
     (`BodyGeometry::deformation_publication`).
   - The deformation registration's owner is swapped into the car and refilled with
     `clone_from`.
   - `deformation_world::calculate_group` clears and restores the owner's +C7F8 link in place,
     before any error returns, instead of cloning the owner.

## Profile after (12 cars)

The tick is now spread out:
- vehicle manager and suspension ray queries about 38%, still dominated by the remaining
  135 KB clones in `vehicle_handling`/`vehicle_publication`;
- the grouped physical frame about 14%;
- body contacts about 23%, mostly the prop grid and the few reachable chunks.

With deformation, `deformation_world`/`deforming_physical_frame` and their clones add about 25%.

## Many loose pieces (F1794)

After crashes into tyre walls a step carries up to about 300 loose pieces, most of them awake. Scene:
`grid-opponent-race --route tracks/europe/donington/route_0 ... 12 2000 ai` with `GRID_DYNAMIC_PROPS=1`, car 0 placed in front of
nine tyre walls in turn (`GRID_STATE_INJECT`) and kept in the race by `GRID_DAMAGE_CAR0=off`.

| part of a step | before | what changed |
|---|---|---|
| contacts of the pieces | about 34 % | a road ray checks the grid tiles and vertices it reads (`candidate_grid`, `packed_query`, `leaf_query`), not all of them; bounds before the joint walk |
| contact solver | about 20 % | `impact_step`, `contact_rows::build` and `main_contact_response::solve` work on the rows in place; `physical_response::check` replaces a trial run on a copy |
| road search of fast cars | about 20 % | `sweep_road` skips chunks by `MissTest::swept`; the surface lookup runs only when there are candidates |

Instructions of the whole run on one thread, in billions: tyre walls 87.6 to 65.1 (21.0 of it is loading), derby 39.8 to 24.8,
12-car race 48.8 to 32.7.

On an i7-12700 with all threads (2,000 ticks, eight runs per side, medians) the step falls from 1.70 to 1.27 ms at the tyre
walls (solver 0.64 to 0.43, sweep 0.26 to 0.11) and from 0.93 to 0.60 ms in the derby (sweep 0.30 to 0.09).

The test `the_road_sweep_equals_a_search_of_every_chunk` compares the shorter road search with the full one bit for bit
(12,000 random hulls on four routes). `GRID_BODY_HASH=1` prints a digest of every body of every tick on stderr.

The pair search between pieces, the joint test, the hulls and the search for road chunks were cheaper to do in blocks or once per
step ([F1902](../log/F1902.md)): 4 to 5 % fewer instructions a tick in ordinary races, 12 % at the tyre walls and in a
derby with 158 bodies.

## Loading a race (F1816)

`grid-opponent-race`, 12 cars, loading and one tick, billions of instructions over all threads:

| track | before | name tables | and one damage grid per model | and one track per field |
|---|---|---|---|---|
| Donington | 21.0 | 7.8 | 5.1 | 3.2 |
| Milan | 17.7 | 7.0 | 4.3 | 2.5 |
| Le Mans | 21.2 | 7.1 | 4.4 | 3.2 |
| Shibuya | 9.5 | 4.7 | 2.0 | 1.3 |
| Detroit | 16.2 | 7.8 | 5.0 | 2.4 |

- `pssg::Tree` finds element and attribute names by ID in a table. It searched the whole schema for every attribute of a node.
- `source_deformation::Field` reads the files of a model once per field and builds the damage grid once per set of start words.
- The first car of a field decodes `track.jpk`; the others share its geometry. Peak memory with 16 cars: 225 to 145 MB.

In the game the name tables alone cut the time from program start to the loaded race from 21.7–23.5 to 8.4–8.9 s at Milan (Linux build
on another PC with other work running, so compare only the two). Of the instructions left there, 39 % fill the livery backgrounds
(on several threads) and 14 % are SHA-256.

## Car hulls and the damage grid (F1834)

A profile of 12 cars at Donington (damage and AI, one thread) after F1794: 10.4 % in the search for a hull's farthest point,
9 % in the damage grid's validity check, 7.9 % in hull bounds, 4.3 % in preparing the other car's hull.

- `deformation_publication::calculate_owned` checks the lattice once and samples through the checked grid.
- `collision_mesh::Mesh` keeps its points in groups of eight, coordinate by coordinate: all points for `pose_bounds`, the points on
  a face for `surface_support`. The first of equal maxima wins, as before. Results that are zero (their sign depends on
  the order) and directions beyond 1e20 (products can overflow) go through the plain loops.
- `Track::body_contacts_cached` grows one set of bounds by its three margins.
- `BodyGeometry::car_contacts_hull_with` keeps a car's placement for all its pairs; `WorldHull` builds triangles, materials
  and checks at the first query that is near enough to read them.

Million instructions per tick: Donington 9.85 to 7.42, Le Mans (16 cars) 14.34 to 10.91, Shibuya 8.81 to 6.94, Detroit 8.74 to
7.06; output and body digests are the same.

## Not done / options

- **Parallel per-car stages.** Done in P12 (18 October 2026, [PERFORMANCE](PERFORMANCE.md)):
  the vehicle stage, body contacts and car pairs run on Bevy's persistent compute task pool
  with an ordered commit, bit-identical to the serial tick.
- **Remaining clones.** `vehicle_handling::calculate_owned`, `vehicle_publication`,
  `impact_frame` and the deforming frame still copy their inputs for their transactional
  "input unchanged on failure" contracts. Owned variants would need care because some read
  the original input after mutating the copy.
- **World copies.** `MultiRuntime::tick` still copies the shared world (`previous`) and its
  contact slots once per tick. That is cheap now compared with the rest of the tick.
