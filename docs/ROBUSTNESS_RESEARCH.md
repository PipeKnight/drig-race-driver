# Open robustness failures: Jarama, Long Beach and the first-corner pile-up

18 October 2026, Claude Code. This follows up the soak failures left open by F354, F357 and F361:
Jarama quick seeds 22 and 24, forced Long Beach seed 59, and the 12-car Jarama first-corner pile-up.

Static evidence comes from the hash-pinned analysis image (`aac46a64…4514`), read-only:
- Ghidra 12.1.4 headless (`-readOnly -noanalysis`) on the dynamic-props project;
- Capstone 5.0.6 through the private `pe.py`.

Pseudocode, scripts, traces and runs are in this worktree's private `local/robust/`.

Grades:
- [V] verified by running;
- [D] read from the disassembly or decompilation;
- [I] inferred.

## 1. Jarama seed 24: tyre stacks authored into the verge

[V] The seed-24 replay still fails on main 2355c47 (`local/robust/base-21-24/`).
- Body 90 is piece 14 of `tyrestack_yell_double` entity 1297, the bottom tyre of the stack's
  fifth column (cylinder r 0.280 m, h 0.453 m).
- It spawns at y −6.219. The road under its centre is at −6.186.
- At its spawn pose the road gives three contacts with the normal pointing down, 0.21–0.29 m deep
  (probe `local/robust/probe-sunk-jarama.txt`).

[V] Most of the stacks involved are authored below the ground. Ground under each breakable's
placement origin minus the origin height (`local/robust/probe-sink-all.txt`):

| Circuit | Placements | Sunk > 0.15 m | 0.05–0.15 m | Within ±0.05 m |
|---|---|---|---|---|
| Donington | 190 | 0 | 24 | 166 |
| Nürburgring | 930 | 10 (up to 0.31 m) | 13 | 885 |
| Istanbul Park | 239 | 6 (tyre walls) | 41 | 192 |
| Long Beach | 124 | 0 | 1 | 123 |
| Jarama route 1 | 665 | 15 (up to 0.39 m) | 67 | 576 |

- Every Jarama stack in the table's top rows is a `tyrestack_*_double`. Its bottom pieces are
  0.45–0.46 m cylinders resting on the placement origin.
- Where the verge rises across a sunk stack, a bottom piece's centre ends up below the road
  surface. Seventeen Jarama breakables have such a piece.

[D] The original spawns a piece at the raw placement. No ground snap exists in that path:
- 0x7D3C40 reads the entity world matrix at +0x40 and passes it unnormalised to 0x7CE490 →
  0x7CDCD0 (DYNAMIC_PROPS_RESEARCH.md, F317).
- No call from the entity code (0x7B0000–0x7E0000) reaches a world ray query on that path.
  The callers into the physics query range are:
  - 0x7C98D0, a four-ray ground probe (centre plus three offsets) that stores a height offset
    and a ground normal. It is called only from 0x7CA070. That function is called from 0x7CA240
    (activate pooled objects inside a box) and from the replay code 0x9335F0. It is not a prop
    break.
  - 0x96B7E0, called twice in the runtime shape builder 0x7C6350: an empty function (`ret`).
  - 0x9AD030: a vector-size getter.

[D] The road contact is the original's. AEA1F0 treats a non-sheet road triangle as a thin plate:
- The normal is the witness difference.
- AEE640 orients that normal by the moving shape's transform origin.
- A piece whose centre starts below a triangle's plane therefore gets a downward normal. This is
  the minimum separation of a thin plate from a cylinder centred below it.

The port's packed generator matches the original over 2,642 cases (PACKED_GENERATOR_COMPLETE.md).
Only SHTC (the boundary sheet) is a sheet material, so the road triangles here are not sheets.

[I] So the original loses these tyres too when the stack breaks. This is an authored-data
property of the five or so sunk Jarama and Nürburgring stacks, not a port gap.

Two port differences remain and are not the cause:
- The original's cylinder is a kind-5 primitive (B47A70), the port's a twelve-sided prism. The
  original's world config also has `cylinderFacets` = 10 (config +0x84; default set by 0x6195F0,
  read by 0xA74F00). Its consumer was not traced.
- The original steps at the frame rate (F320 open question).

## 2. Jarama seed 22: a wheel spawned inside an armco rail

[V] It still fails at tick 1296. Car 3 hits the first-corner armco at 54 m/s and loses a wheel
(F355). The wheel spawns at the hub, inside armco box 58, whose bottom edge is 0.32–0.55 m above
the road. The minimum-overlap exit from the box is downward.

The original's box query (AE8AD0, ported in F351) behaves the same way [I]. The deeper overlap
comes from the port's 16 ms step: the car is 0.86 m further into the rail per tick than with the
original's per-frame step.

## 3. Long Beach forced seed 59: a thin tyre landing through the road

[V] It still fails, at tick 4053 (`local/robust/lb59/`).
- The tyre is 0.15 m thick.
- It lands at about 10 m/s while tumbling, so it moves about 0.16 m per 16 ms step.
- Its centre crosses the triangle plane within one step. The next step's road contacts point down.

This is the step-size family. The original's world config has `maxContinuousCollisions` (config
+0x3C, default 1000), so the original world has a continuous-collision stage. The port has not
researched it. Next: trace the consumer of world config +0x3C in the world constructor (0xA75530).

## 4. First-corner pile-up (12 cars, Jarama route 1)

[V] Reproduced on main (`local/robust/pileup/`): cars 5, 6, 7 and 10 retire with terminal damage at
ticks 790–919, against the outside armco of the fast left-hander at (172, −327).

[V] Per-car trace (temporary instrumentation, removed):
- The grid rows run side by side in the Alongside behaviour from about tick 680. Pairs (3,4),
  (5,6) and (7,8) are then in continuous contact from tick 700–730 on.
- The left car of a row is pinned at the left racing limit. That limit narrows from −7.9 m to
  −0.5 m on the run to the corner. The car is physically 2.5 m outside it, so its lateral
  controller pulls it right into its neighbour.
- The right car merges right at the alongside rate of 4 m/s.
- Once in contact, both cars hold full steering lock from tick 720 at about 48 m/s (car 1, alone
  on the line, needs 0.2–0.6). They run 15–18 m wide into the armco.
- The leader takes the corner flat at 51–52 m/s, so the corner itself is not the problem.

[D] Three parts of the original's alongside code are missing in the port. All three were ported
and measured; the change is **not adopted** (section 6). The patch is kept in the private
`local/robust/alongside-port.patch`.
1. 0x795C00 tail. An empty side slot gets gap 0 when the own side edge (centre ± right row ×
   half width, +0x110) lies beyond that side's racing limit segment. The test is the sign of the
   cross product with the limit segment between the view's two links, from points 0x793790
   types 1/2. The port tests the edge's lateral position against the racing limit at the car [I].
   The gap feeds the yield's "other side tight" test and the avoid side choice.
2. 0x799630 squeeze, one side only, gap ≥ min space. If
   `room_at_car − ((room_at_look_ahead + asTargetBuffer) − gap) < min space`, the offset moves
   away by the whole min space and the squeezed flag +0x30 is set (its consumer is not traced).
3. 0x799630 with cars on both sides, or with equal strict flags: the desired offset is the mean of
   the two cars' racing-line offsets (0x798C00/0x798D00), and 0 when a car record is missing.

In the patch, the side flags also follow the original's order: the strict-overlap flags first,
then the slot cars.

[V] Effect on the Jarama 12-car race (1,400 ticks): retirements go from 4 (cars 5, 6, 7, 10) to 3
(cars 5, 7, 6), and car-contact records from 526 to 420. Items 2 and 3 do not fire in this race.
The pile-up is therefore not explained by a missing alongside branch.

Whether the original's field gets through this corner needs a live 12-car trace (not allowed in
this task).

## 5. grid-soak: expected losses (option A, coordinator's decision)

Physics is unchanged. Option B, an authored deviation that would keep such pieces on the ground,
needs the owner's approval and was not done.

- `dynamic_props::PropWorld::pressed_down_at_spawn(body, …)` returns whether a piece or lost
  wheel gets a contact with a downward normal (y < −0.5) at its spawn pose, and from what:
  - `Pressed::Road`: a road chunk or the boundary sheet;
  - `Pressed::EntityBox`: a route entity box other than the piece's own intact boxes.
- Authored ornament stand-ins (boxes without an entity, F284/F357) do not count, because they are
  not the original's geometry. Without that exclusion the rule would have hidden the F357 stand-in
  bug.
- `soak::Session::check` calls it only for a prop body that is about to fail as out of bounds or
  falling through the world. Such a body is recorded in `expected_losses` (segment, tick, body,
  position, `pressed`) and is not a failure.
- grid-soak prints one `soak_expected_loss … pressed_by=Road|EntityBox` line per loss. The result
  and `soak_done` lines gain `expected_losses=N`. `summary.md` lists the seeds that have expected
  losses.
- Asset test `dynamic_props::tests::only_sunk_tyre_stacks_spawn_pieces_pressed_down_by_the_road`
  [V]: Jarama 45 pieces (all `tyrestack_*`, including entity 1297 piece 14), Nürburgring 28, and
  none on Donington, Istanbul Park, Long Beach or Yokohama. These match the F361 survey.

[V] Results:
- Jarama `--seeds 21..24`: 4/4 pass (was 2/4).
  - Seed 22: 1 expected loss, the wheel (`EntityBox`, armco box 58).
  - Seed 24: 14 expected losses, all `Road`, all bottom tyres of the sunk stacks along the verge at
    x 148–157, z −65.
- `QUICK_SEEDS` is now 1..24.
- Long Beach forced seed 59 still fails, as it should: the piece was not pressed down at spawn
  (section 3).

## 6. Alongside port across circuits: not adopted

[V] 12-car races, 12,000 ticks, DF01 and the characteristics; main 2355c47 against main plus the
patch (`local/robust/race12/`, binaries `local/robust/bin/`):

| Circuit | Retirements (base / patch) | Car-contact records | Cars with 2 valid laps |
|---|---|---|---|
| Donington | 0 / 0 | 1,211 / 1,615 | 12 / 11 |
| Nürburgring | 0 / 0 | 8,517 / 2,361 | 0 / 0 (budget) |
| Istanbul Park | 0 / 0 | 4,367 / 3,380 | 0 / 0 (budget) |
| Long Beach | 1 / 1 | 3,214 / 2,592 | 11 / 11 |
| Jarama | 4 / 4 | 24,245 / 84,363 | 6 / 2 |

Every 12-car result changes:
- Jarama gets worse: one more car loses a wheel at tick 6,943, and cars stay in contact far longer.
- Nürburgring and Istanbul get fewer contacts.

The edge test is an approximation [I] (lateral against the racing limit at the car, not the
original's segment between the view's two links). The field is not clearly better. Under the rule
to keep race baselines unless a change is a proven 1:1 fix, the patch stays out.

Next for the pile-up:
- recover the view links +0x20/+0x24 that 0x795C00 uses, and port the exact segment test;
- a live 12-car trace of the original at Jarama, if the owner allows it.

## 7. The original's continuous collision (F411)

18 October 2026, Claude Code, the follow-up to section 3. Static, read-only. Pseudocode and
dumps are in this worktree's private `local/robust/decomp/d1..d13`. Nothing was run in the
original game.

### Where the setting goes [D]

- `maxContinuousCollisions` is config index 0xF (+0x3C, default 1000).
  - 0xA749A0 puts it at world-struct +0x54.
  - The collision world B18E70 takes its config at world-struct +0x3C, so the value lands in its
    +0x958.
- 0xB18A00 divides it by the worker count and passes it to each narrow-phase worker (0xB3AC80).
  The worker allocates that many 0x30-byte records at +0x18 (count +0x20, capacity +0x24).
- The world step 0xAD8A40 runs in phases:
  1. AD8070;
  2. **B18E20**;
  3. B18300, the ordinary narrow phase;
  4. B184F0;
  5. AD7110;
  6. AD8130.
- B18E20 refreshes the broadphase for the moved bodies and calls **B15B70** when world byte +0x84
  is set. The constructor AD8BA0 sets it to 1, and the existing read-only capture
  `local/world-settings/paused01.json` shows +0x84 = 1 in the running original [V].

### Which bodies [D]

B15B70 works per body (list +0x300):
- d = predicted centre (+0x334 → +0x1C0) − step start (+0x2A0).
- The body is swept when, for one of its shapes, (r · 0.75)² < |d|² (0xCAFE64 = 0.75, x87).
- r is the shape's vtable +0x18. For a mesh shape, B41F50 returns mesh data +0x5C: the least
  absolute coordinate among the six extrema, which the port already writes (B42540).
- Pairs with another body qualify. So do pairs with static geometry, such as the road, if body
  byte +0x416 is set; B11F40 sets it to 1 for every body.
- Joined or same-body pairs (B38D80) and the layer mask (B15540) are excluded, as in the ordinary
  narrow phase.

### The swept test [D]

B3A700 calls the pair matrix's third entry (+8):
- AE4700 for a convex shape against a packed road chunk;
- AE34B0 for convex pairs;
- AE3910, AE3F20 and ADDFD0 for the other kinds.

Each call gets the shape's end pose and its start pose, which is the end pose with the
displacement subtracted (end rotation, translation only).

AE4700, per candidate triangle (B212D0 with the motion):
- **The mesh already touches the triangle at the start pose.** B7F740 finds witnesses, and the
  record is kept only if their distance exceeds 1e-3 (CB2294):
  - normal: the witness difference, or the face normal on a sheet;
  - AEE640 orientation;
  - time 0.
- **Otherwise, B80CE0 → B801C0, a GJK ray cast:**
  - shape 1 is the triangle (first-maximum support), shape 2 the mesh rotated about the origin;
  - both margins are 0;
  - the ray runs from the start translation to the end translation;
  - the simplex is B81620/B81700/B81E30/B817C0, using the port's existing B7D570/B7DE90 features;
  - it stops at |v|² ≤ 1e-6 × the simplex's largest |w|², or after 100 iterations (scratch
    +0x200, B7E440);
  - a hit at λ > 0 gives a record with the ray normal (a sheet's face normal is turned to agree
    with it).

### The response [D]

B3A700, for each record:
- k = −(d_rel · n) / ((w_A + w_B) |n|²), with w the inverse mass (+0x3F4).
- If k ≤ 0 the record is dropped.
- Otherwise the body moves to prev + t′·d + (1 − t′)(d + k w n), with t′ = min(1.01 t, 1). After
  the time of impact, the approach along n is removed.

B18220 then applies the records:
- B10680 sums each body's records.
- B14550:
  - averages them (sum × refined RCPPS of the count);
  - stores the correction in +0x360;
  - sets the centre;
  - republishes the pose from the unchanged rotation (B0F730).

Velocity is unchanged. Phase 3 then generates the ordinary contacts from the corrected pose.

### Port [V]

- `grid_world::continuous`:
  - `radius`, `is_fast`, `step`;
  - the ray simplex and `ray_cast`;
  - `sweep_packed` (AE4700);
  - `response` (B3A700), `mean` and `apply` (B14550).
- `Track::sweep_road`: every road chunk the swept bounds reach.
- `PropWorld::continuous` for the pieces and the lost wheels, called at the start of the geometry
  provider (between prediction and contacts, as phase 2 precedes phase 3). The provider now gets
  `&mut [Body]`.

Not ported at first, recorded: the boundary sheet (AE95B0) and piece and car pairs (AE34B0
between bodies). Both followed with row 10 (below, "Boundary sheet and body pairs").

Route boxes and round primitives followed with AE34B0 (F691, below). Cars followed with row 83
(section "Cars", below).

Inferences [I]:
- candidate gathering uses the union of the start and end bounds;
- each query starts from direction +x;
- records are applied in body and chunk order;
- the live `maxContinuousCollisions` was not read (default 1000).

Native byte-exact proof is not done.

### Results [V], release

First on main 78b1837 (F401), before F406 (`local/robust/ccd/`, binaries `soak-base`/`soak-ccd`):

| Run | main 78b1837 | with continuous collision |
|---|---|---|
| solo identity | aad9a07a…e41b | same |
| 12-car Donington, 12,000 ticks | 1c66a317… | same |
| grid-soak quick 1..24 | 24/24 | 24/24 |
| Long Beach forced 21..80 | 59/60 (seed 59) | **60/60** |
| Long Beach `--cars 1 --chaos prop --ticks 8000 --seeds 1..19` | 1 fail (13) | 2 fail (2, 13) |
| Donington `--cars 1 --chaos prop --ticks 8000 --seeds 1..80` | 3 fail (car falls 50 and 66, piece 54) | 1 fail (54, same tick) |

Then on main 9050690 (F408, with F406's collision-floor lift; `local/robust/ccd/checks3/`, binaries
`soak-main408`/`soak-ccd408`, `race-main408`):

| Run | main 9050690 | with continuous collision |
|---|---|---|
| solo identity | aad9a07a…e41b | same |
| 12-car Donington, 12,000 ticks (DF01, characteristics) | 85363097… | **e42ba1dd…** |
| grid-soak quick 1..24 | 23/24 (seed 14, tick 1531) | **24/24** |
| Long Beach forced 21..80 | 57/60 (37, 41, 48) | 57/60 (37, 61, 74) |

- **Seed 59** (the 0.15 m tyre landing at 10 m/s) no longer tunnels.
- **Seed 14** (F406's residual, a prop piece at Istanbul nudged and sinking through the ground)
  passes. It fails on main at tick 1531; both runs have 2 breaks.
- **The 12-car race change is the 1:1 port.** Since F406, car 6 loses wheels 2 and 3 at tick 6,640.
  The lost wheel is a body of the shared world, so it is swept:
  - wheel 3 ends at (−526.43, −173.43) instead of (−526.52, −173.56);
  - cars 9–11 then differ in late contacts;
  - finishing order, lap counts and retirements are unchanged.
  - A race without a lost wheel or broken prop is unchanged, because cars are not swept.
- **Long Beach chaos seed 2** is a different trajectory from main's: 22 breaks against 15, and
  main never creates body 231.
  - At tick 2121 a car hit drives body 231 down 0.38 m in the ordinary contact solve. The swept
    stage found no hit at that step.
  - From then on the piece starts its steps below the road, and the swept stage correctly adds
    nothing.
  - This is the known family of thin pieces driven down in one 16 ms step by a hard hit (F351).
- **Long Beach forced 61 and 74** (new on the F408 base, while 41 and 48 pass) are trajectory changes:
  - Seed 74's piece gets small upward corrections at ticks 3302–3303 (+1 to +13 mm, the approach
    along up-pointing road normals removed).
  - At tick 3304 it drops 0.1 m in the ordinary solve with no swept hit, then sinks: the
    thin-piece family of section 3.
- **Seed 22** is not settled by this. Its wheel spawns inside the armco box, and the sweep only
  shortens motion toward the obstacle; it is still an expected loss (EntityBox).
- **The F406 GT2 residual** (a car on its nose sinking through the road) is not covered: cars are
  not swept yet.

### Route boxes and round primitives: AE34B0 (the step-size question, 2 November 2026)

The coordinator asked what the original does when a fast piece would end a step deep inside a box
(quick seeds 17 and 18: the box's minimum-overlap exit is its bottom face, row 88). Does it use
substeps, a swept test or a different exit face? Answered from the master project
(`grid_re.py decompile`, private cache). Nothing was run in the original.

- **Substeps [D]: none for rigid bodies.**
  - The world takes one step of the frame time (FRAME_STEPPING.md §1). At 60 Hz with vsync that
    is 16.67 ms, about the port's tick.
  - Only the wheel and tyre job substeps, in pieces of about 1 ms.
  - So at 60 Hz the step length alone is not a difference from the original.
- **Exit face [D]: the same.** AE8AD0 takes B7ED10's minimum-overlap axis in both. F680 replaced
  only inconsistent distance results.
- **Swept test [D]: yes, against static shapes too.** The port lacked this part.
  - B15B70 pairs a fast body's shapes with other bodies' shapes. It also pairs them with static
    shapes (shape `+0xD8` = 0) when body byte +0x416 is set, and B11F40 sets it for every body.
    Route boxes, cylinders and spheres are static shapes of kinds 0, 5 and 3.
  - B3A700 calls matrix entry +8 for each pair. For two convex kinds that entry is AE34B0.
  - AE34B0 works like AE4700 does per triangle, for one convex pair:
    - **Start pose:** B7F740 runs with the pair's cached direction and both shapes' margins.
      Witnesses more than 1e-3 apart give a time-0 record with the witness normal (AEE640
      orientation). Witnesses within 1e-3 give neither a record nor a ray cast.
    - **Otherwise:** B80CE0 → B801C0 runs with zero margins in shape 1's start frame. A hit at
      λ > 0 gives a record with the normalised ray normal, negated so that it pushes shape 1.
  - Same precondition as AE4700: both shapes' `+0xC8` → `+0x18`/`+0x1C` are zero.
- **Port [V]:**
  - `continuous::sweep_fixed` holds the AE34B0 logic, with `continuous::Fixed` for a box or
    round shape.
  - The start-pose half is `box_contacts::witness` / `round_contacts::witness`, the B7F740 half
    that AE8AD0 shares, now one function each.
  - The ray cast takes shape 1's support. A box's support is its corners, first maximum, as the
    distance query takes them.
  - `Props::sweep` and `Track::sweep_props` cover the enabled route props whose bounds overlap
    the union of the start and end bounds [I, as the road].
  - `PropWorld::continuous` adds those records to the road's before B14550's mean.
  - Inferences [I]:
    - which of the two shapes is shape 1 (the port takes the static one, as in AE4700); only
      the f32 frame of the cast depends on it;
    - each pair starts cold (+x), as the pieces' ordinary queries do (row 12).
- **Checks [V], release, `local/sweep/` and `local/soak18/`:**
  - **Quick seed 18 replay:** box losses 1 → 0.
    - At the fence (x −181, z 227) the piece starts each step touching it. AE34B0's time-0
      record (normal about −z) removes the approach every step, so the piece never gets deep
      enough for the bottom-face exit.
    - All 50 box records in that replay are time-0 records.
  - **Quick 1..56:**
    - base: 55 pass; seed 25 (Yokohama) fails, a prop piece falling through the world; box
      losses 1 (seed 18); expected losses on seeds 15, 18, 47, 48, 50 and 55;
    - sweep: 56 pass; box losses 1 (seed 7); expected losses only on seeds 15, 18 and 55.
  - **Seed 7 (Nürburgring) is a new trajectory:** 12 breaks against base's 7.
    - Body 31 spawns from a break at about tick 1924. One step later it has a deep road
      contact and a box contact that points down.
    - It never gets a box record of its own (road records only): its start pose does not touch
      a box, and the ray cast finds none.
    - F697 trace [V]:
      - The box is intact `tyrewall_black_yok` box 1855, not a damaged-state shape.
      - The piece starts the step at y 607.17, clear of the wall.
      - The ordinary contact solve of that step moves it to y 606.76 (0.42 m down), 0.52 m under
        the wall's bottom face.
      - The sweep runs before the solve, so this is the family of pieces driven down in one step
        by a hit (F351). Piece/car pairs are not swept (row 10).
      - It is counted, not passed (row 88).
  - **Identities:** solo, 12-car and 12-car-df unchanged.
    - derby-df changes: 5347e4a3 → 11dd8743.
    - With the box sweep switched off (temporary switch) it hashes as main, so the refactor is
      neutral. The lost wheels (bodies 16 and up) are swept against Detroit's route boxes.
    - No retirements in either run; standings and lap times differ.
  - **The §7 sets** (`local/sweep/chaos.sh`; base → sweep):
    - **Long Beach forced 21..80:** 56/60 → 59/60.
      - Base fails 28, 55, 60 and 62, each a prop piece falling through the world.
      - The sweep fails 57: a new trajectory (7 breaks against 3). Body 22 never gets a box
        record; at tick 2541 its road contact points down while it sinks at 0.8 m/s, the
        thin-piece family of section 3.
      - Box losses 0 → 1 (seed 35, a new trajectory with 4 breaks against 3).
        - Body 9 spawns from a break overlapping three route boxes. On that step it gets three
          time-0 records (normals −z, +z, +x).
        - The next step it has a deep road contact and a box contact that points down, and it
          sinks.
        - This is row 19's "spawned inside a neighbour's box" class.
    - **Long Beach chaos prop 1..19:** 19/19 both.
    - **Donington chaos prop 1..80:** 67/80 → 68/80.
      - Every failure in both builds is the same world error, `unsupported body event pool or
        query ownership`, most at tick 1059 in the same seeds.
      - So it predates this change and is not about collision (seed 29 passes with the sweep,
        41 fails).
- Still not swept then: cars, the boundary sheet (AE95B0) and piece/car pairs (AE34B0 between
  two bodies). Cars followed with row 83, the rest with row 10 (below).

### The player's car: nine slabs (30 December 2026)

B15B70 walks every shape of the body [D]. One shape with 0.75 · r below the step is enough; then the pairs of all shapes are swept, each with its own margin. The player's car, alone on the road, is nine slabs with margin 0.125 m ([CAR_COLLISION.md](CAR_COLLISION.md)). The ray cast has no margins, so the slabs' cores meet the road 0.1 m later than one hull with the same surface. The port swept the one hull for every car and therefore lifted the player's car out of landings that the original leaves to the ordinary contacts.

Checked [V] with a recording of the original (San Francisco, BMW 320si, 100 s of driving, every physics step with the correction in body +0x360) against the port's stage alone, from the same 5,979 steps:

| | Steps moved | Also moved by the original | Missed | Extra |
| --- | --- | --- | --- | --- |
| Original | 8 (1.8 to 55.6 mm) | | | |
| Port, nine slabs | 8, each within 0.1 mm of the original | 8 | 0 | 0 |
| Port, one hull (before) | 9 | 4 | 4 | 5 (1.1 to 38.2 mm) |

- A car with other cars within 8 m, and every opponent, keeps the one hull, as its ordinary contacts do. The original guards these cars too [D]: the stage has no test for the owner of a body. A rival has one piece with margin 0.02 there, which the one hull stands for. The player's car near others has nine pieces with margin 0.02, which is not ported (row 1093).
- From which speed [V]: before any contact the recorded car is swept from a step between 0.1993 and 0.2095 m; the port's slabs of the BMW give 0.2015 m (12 m/s). After it had hit a wall the limit was 0.166 to 0.178 m: a dented slab is thinner. The one hull of an opponent is much thicker, so its limit is higher (over 0.43 m a step for the Lacetti at Donington, about 28 m/s).
- Open-wheel cars have boxes round their wheels ([CAR_COLLISION.md](CAR_COLLISION.md)). They are shapes of the body like the others: one fast box is enough, and the boxes are swept against the standing props, the only fixed shapes they meet.

### Cars (row 83, 12 December 2026) [V]

The port swept only pieces and lost wheels. B11F40 sets byte +0x416 on every body, cars
included, so the original sweeps a fast car against the road and the route boxes in the same
continuous stage (B15B70) as the pieces.

The case: Yokohama Docks route_1, `drift_battle`, Lacetti field, seed 0, car 3, on 068b4535.
Read from the per-tick contact trace (`GRID_SINK_TRACE`, which now also prints the hull pose):
- Tick 857: the car meets the thin end plate of a `trailer_c` (read_route box 3492, half
  extents 1.36 × 0.345 × 0.089 m) at 27 m/s. One 16 ms step moves it 0.43 m, more than twice
  the plate's thickness, so the hull ends that step deep inside the plate.
- Tick 858 on: the plate's shortest exit points down (ny −0.91, then −1.00 with 0.65 m
  penetration at tick 863). The static box pushes the car under the road surface, the road
  contacts turn over (AEE640 picks the side the hull is on), and the car falls: y −14.3 m at
  tick 960, 329 spins, scored p90 7.75 million for the seed.

This is the mechanism of the seed 3 car 6 fence case (F804, F806): a thin plate, a deep
single-step entry, a downward exit. That seed no longer reproduces on 068b4535; seed 0 car 3
shows the same mechanism.

Port:
- `BodyGeometry::continuous_sweep`: the B15B70 test for the car's shapes (the byte +0x416, the
  0.75 · r radius, `step`; the player's slabs since 30 December, above), then `Track::sweep_road` and `Track::sweep_props` against the
  road and the route boxes.
- `continuous_cars`: the sweeps run in parallel; a pass in body order then keeps the shared
  record budget (MAX_RECORDS 1000), re-sweeps a car whose records would overflow it with the
  room left, and applies the response (B3A700, B14550).
- The cars run first, the pieces and lost wheels next (`PropWorld::continuous` takes the
  records already used). The same call sits in the multi-car provider and the single-car
  Deforming provider, so every track, car and mode gets it.

Inference [I]: cars before pieces. The original walks one body list (+0x300) that holds both;
this order was not read.

Results (release, `local/row83/`):
- Seed 0 car 3: the sweep stops the car at the plate (27 → 17 → 9 m/s over ticks 857–859). It
  rests on the road (road normals up under the hull, up vector vertical) at y −0.30 at tick 960
  instead of falling.
- 8 seeds each, Lacetti field and the default pool, Yokohama Docks route_1 `drift_battle`
  (`scan.sh`, against `scan-before/`): no fall in either set. The Lacetti seed 0 p90 goes from
  7752517 to 307; the other seeds' medians stay at the same level (69–180 against 74–191); the
  pool's medians are 41523–79693 against 47575–82394. Wrecks and retirements: 21 against 18 on
  the Lacetti seeds, none on the pool, within the spread of these chaotic races.
- Unit test `car_body_is_swept_against_the_road` (ignored, game files): a slow body gives no
  sweep; a body moved 1.5 m down in one step hits the road and ends at most 0.5 m below its
  start.

Rejected on the way: the ground correction AEA1F0 (BOX_CONTACTS.md). Its gate (B1AB30) never
fires in the original, and a port without the gate did not keep the car on the road, because
the car's midpoint stays above the road while the plate pushes it down. The patch is kept at
`local/row83/ground-correction-rejected.patch`.


### Boundary sheet and body pairs (row 10, 13 December 2026)

The port swept every fast body against the road chunks and the route boxes, but not against the
boundary sheet, and never one body against another.

Read [D] (private pseudocode in the main checkout's `local/re-cache/`):
- **The boundary sheet.** B18E70 entry (0, 10) holds AE95B0 (the sheet's ordinary contact
  generator, phase 3), ADE2D0 and the swept callback **AE3F20**. AE3F20 runs the AE4700 scheme
  per candidate triangle: a witness distance above 1e-3 at the start pose gives time 0, with the
  face normal when the material's sheet byte is set; otherwise the B80CE0 ray. Unlike AE4700, a
  ray hit keeps the cast normal (no face substitution).
- **Which pairs.** B15B70 takes a fast body (any shape with (0.75 r)² < |d|²) with every other
  body, slow or fast, once per pair, when both shapes are enabled, the bodies differ and the
  joint and layer filters pass (the same B38D80/B15540 as the ordinary narrow phase). The
  pair's swept test is the convex entry of the matrix: AE34B0 for two convex shapes.
- **AE34B0 between bodies.** The second body stands at its start pose; the first moves by the
  relative displacement d = d_A − d_B. A witness above 1e-3 at the start gives time 0; otherwise
  the B80CE0 ray with both margins 0.
- **The response, B3A700, two bodies.**
  k = −(d·n) / ((w_A + w_B) |n|²), no record if k ≤ 0, t′ = min(1.01 t, 1):
  - A: start_A + t′ d_A + (1 − t′)(d_A + k w_A n);
  - B: start_B + t′ d_B + (1 − t′)(d_B − k w_B n).
  An asleep body (+0x400 = −1) gets zero displacement and keeps its current pose.
- **Applying.** B18220 → B10680 adds every record's position to its body's sum, the static and
  the pair records alike; B14550 moves each body to the mean. Every sweep reads the poses from
  before the stage, so the order of the sweeps does not change the result.

Port:
- `grid_world::continuous::sweep_sheet` (AE3F20) and `Track::sweep_boundary`: the boundary
  sheet, in `BodyGeometry::continuous_sweep` (cars) and `PropWorld::continuous` (pieces, lost
  wheels), after the road and the route boxes.
- `grid_world::continuous::sweep_pair` (AE34B0 between bodies; `HullShape` carries a body's
  hull points in its pose), `response_pair` (B3A700) and `Responses` (B10680 sums, B14550 mean).
- `dynamic_props::continuous_pairs`: every pair of cars, pieces and lost wheels with at least one
  fast body; joined pieces are excluded as in the contact pass; a ghost car pairs with no other
  car (it still meets pieces). The static sweeps and the pairs now feed one `Responses`, applied
  once, in the multi-car and the single-car provider.

Inferences [I]:
- candidates come from the union of the start and end bounds of both bodies (the original's
  broadphase was not read for this stage);
- the lower body index is the moving side of a pair (B15B70 takes the fast body first; with two
  fast bodies the response is symmetric);
- each pair sweep starts from a cold direction;
- the boundary sweep's place among the static sweeps (the result does not depend on it);
- a car that is not driven this tick (still, asleep) counts as at rest.

Checks [V] (release build of this change against the row 12 base build, the same runs):

| Set | Base | Row 10 |
|---|---|---|
| Donington route_0, `--chaos prop`, seeds 1–80 | 1 failed (seed 51, row 293), 372 breaks | 0 failed, 275 breaks |
| Nürburgring route_1, `--chaos prop`, seeds 1–40 | 1 failed (seed 27, row 294), 327 breaks | 0 failed, 145 breaks |
| Long Beach route_0, `--chaos prop`, seeds 1–40 | 0 failed, 212 breaks, 2 box losses | 3 failed (seeds 3, 30, 37), 141 breaks, 1 box loss |
| Row 31 matrix, seeds 0–5 (234 runs) | 76 lost cars (12-car 29), 0 sunk | 59 lost (12-car 24), 0 sunk |
| Derby seeds 0–3 | 8 lost | 6 lost |
| Wide matrix, seeds 6–17 (468 runs) | 152 lost (12-car 62), 0 sunk | 146 lost (12-car 61), 0 sunk |
| Derby seeds 4–19 | 22 lost | 20 lost |

No run in the matrices fails; no body sinks there. Seeds 51 and 27 of rows 293 and 294 now pass.
Long Beach seeds 41–120 on the row 10 build: 5 failures (61, 67, 78, 94, 104), all the event of
seed 3 (piece 43, tick 1331); these seeds share the opening, so 120 seeds hold 2 distinct events.

**The three Long Beach failures [V]** (traced with a temporary `GRID_CCD_TRACE` print, kept as
`local/row10/with-trace-diagnostics.patch`). All three lose a 17 kg break piece at the same tyre
field by the wall at about (−113, 1.9, 137–140); seeds 3 and 37 are the same run up to there.
In seed 3 the car hits the tyre stack at 30 m/s at tick 1141; piece 43 appears at tick 1142
already 0.43–0.50 m inside the wall (static contacts). At tick 1143 a 500 kg tyre (body 1) is
0.75 m into it from the other side, and the wall 0.67 m. The position-correction pass of the
impact frame (B7B5E0, a verified port; ERP 1.0, threshold 0.02, 3 iterations: the purchased solver values) removes both
overlaps in one tick, and the only free direction is down: the piece moves 0.89 m down through
the road, which has no contact with it yet. From below, the one-sided road pushes it further
down. No continuous record touches the piece in these ticks, so the drop is not a row 10
response. Seed 30 (piece 22, tick 4831) is the same pattern: the piece is wedged between the car
(0.33 m), a tyre (0.38 m) and static faces whose normal points straight down (0.65–0.68 m deep,
contact points at y 2.15–2.18 above the road at y 1.52); the correction moves it 0.65 m down in
one tick, below the road. This is the row 19 family
(a piece spawned inside a neighbour); it has its own row (317), with the trace.

**After row 13 (22 December 2026) [V]** (F1690). With the hull and boundary-sheet margins
of row 13 the Long Beach seeds 1–120 (`--chaos prop --ticks 8000`) lose 3 runs, seeds 3, 37 and
67, all one event: the wall events above no longer occur because the runs diverge, which is not
proof that they are fixed. Piece 433 rests among its neighbours at (−368.0, 1.66, 43.1) from
tick 7504 (neighbours at y 1.61–1.82). The car rolls onto it (153 contacts, up vector tilted to
(−0.27, 0.96, −0.09)), and at tick 7515 the piece moves 0.25 m down at only −1.08 m/s: a
position-correction step, not velocity. It then has no contact and falls freely (the velocity
grows by 0.141 m/s a tick) until the out-of-bounds check at tick 7685, y −34. Same mechanism as
the wall events, with the car as the presser. The open question is the original's depth, not the
chain; it needs a capture (CAPTURE_BACKLOG row 43). Trace: `GRID_SOAK_TRACE_BODY=0,433:7440`.

## 9. Quick seeds 17 and 23 after F444

F444 (AI traction control and ABS cap) changed the AI's trajectories, so different props are hit.
`grid-soak quick` went to 22/24. Evidence: worktree fervent-napier-50814b
`local/firstcorner/checks2/quick/seed-{17,23}.*`, traces `local/firstcorner/checks/seed{17,23}-body*.txt`,
`local/firstcorner/props/s17-tmp.txt` (per-tick road contacts of the piece, temporary
instrumentation, removed).

- **Seed 23, Jarama** [V]:
  - Piece 22 rests on GRAS at (211, −0.9, −312). A car hits it at 29 m/s, and it flies about
    80 m to (246, −33, −396).
  - A vertical segment query (`Track::query`) finds no road chunk from about x 221, z −337 on:
    the piece has left the collision ground.
  - The original uses the same chunks [I: so it would lose the piece too, unless it culls pieces
    in a way not found].
- **Seed 17, Long Beach** [V]:
  - Piece 15 of a tyre stack rests on GRAS (y 1.10, shape 50 `qt_01_11_01_01`). A car hits it at
    21 m/s into the neighbouring intact stack, entity box 144 (`tyrestack_white`).
  - The box contact's minimum-penetration exit is the box's bottom face: normal y −1.0, depth
    0.38 m. In the next steps the piece is driven to y 0.80, the grass contacts come back with
    downward normals (−0.42, then −1.0), and it falls.
  - Original geometry and the ported contact code. The only candidate difference is the 16 ms
    step against the original's per-frame step (F320; the F351 thin-piece family).
- Neither has a 1:1 physics fix. The coordinator approved two rules in the manner of section 5
  (F448; harness only, physics unchanged), checked in this order after the spawn rule:
  - **(i) Left the ground** (`Pressed::NoGround`, an expected loss):
    - a vertical segment (±5000 m) at the lost body's xz finds no road chunk;
    - [I] the original has the same chunks; a culling of such bodies in the original was not
      looked for.
  - **(ii) Driven in by an entity box** (`Pressed::EntityBoxInRun`):
    - a separate counter `box_losses`, not an expected loss in the counts, and debt in
      FIDELITY_BACKLOG row 88;
    - `soak::Session` records, each tick, for every prop body moving faster than 0.5 m/s,
      `PropWorld::pressing_now` at its current pose: a downward route entity box contact
      (normal y < −0.5, not its own boxes, not a stand-in) and the first road contact deeper
      than 0.1 m (AUTHORED threshold; resting pieces show about 0.03 m);
    - the body counts only when that first deep contact comes in the same step as a box
      contact or the step after one.
    - Since F680: any deep road contact, not only the first. Quick seed 18 (Long Beach 0, solo,
      after F680 changed the trajectories): a prop piece sliding at 24 m/s presses a road
      triangle 0.1 m deep (upward normal) at tick 3304; at 3305 it enters basic-entity box 1011
      (`concrete_fence_white_vara`, 0.38 m thick, bottom 1.13 m) 0.57 m sideways, whose
      minimum-overlap exit is its bottom face (normal y -1.0, the seed 17 mechanism); it is
      driven under the road and falls. The first deep contact came before the box, so the old
      rule missed it. Quick 1..24 with the change: 24 pass, box losses 1 (seed 18). Coordinator
      approval 2026-11-02; classification, not a fix: the step debt stays open (row 88).
    - Since F1708: the box contact may also come from the world's solved
      contacts of the tick (a static `objects.ens` contact within 2 m whose normal pushes the
      body down), and then a downward road contact (the body is under a road triangle) counts
      like a deep one. Quick seed 19 (Long Beach 0, 12 cars, after row 289 changed the
      trajectories) [V]: prop piece body 12 spawns at tick 1239; in the next step an entity
      box pushes it down with four contacts 0.46 m deep (normal y -1.0) to 0.5 m under the
      road, and it falls at tick 1432. The query at the end pose no longer finds the box (the
      push carried the piece out of it) and finds only downward road contacts, never a deep
      one, so the old rule missed it. Harness only, physics unchanged; the step debt stays
      open (row 88). The query at the piece's pose before that step finds no box either;
      row 579 tracks that disagreement.
  - Counts [V], on 8f02760 + F444 + this rule: quick 1..56: (i) 3 bodies (seed 23), (ii) 1 body
    (seed 17); long 1001..1100 (100 scenarios): (i) 3 bodies (seeds 1023, 1089 Le Mans, 1092 Spa), (ii) none,
    and 37 option A losses (Jarama 1010, 1013). Quick 1..24 passes 24/24 again; Haruna seeds 29 (known since
    F412) and 32 (a car off an unwalled edge, new with F444's trajectories) fail outside the default set.

- **(i) at the fall start** (F585's follow-up, coordinator's approval of 26 October 2026,
  harness only): `Pressed::NoGroundAtFall`, an expected loss, when there is no road chunk
  under the body's xz at its last supported tick (a contact within 2 m pushing it up). It
  catches quick seed 15's lost wheel, which rolls off Istanbul Park's packed road and
  drifts 14 m over road while falling, and nothing else in quick 1..56 (SOAK_TESTING.md).
- **(i) on the flight path** (F606, coordinator's approval of 27 October 2026, harness only):
  `Pressed::NoGroundOnPath`, an expected loss, for a prop or detached piece (never a car) when
  the straight xz segment of its flight crosses a point with **no packed triangle at all**
  (`grid-road-hole`'s brute-force test, `Track::triangles_under`, sampled every 1 m). The flight
  starts at its last contact of any kind after its last support and ends at its first contact
  after a tick with none (or at the failure point). A touch from another piece at takeoff does
  not count as support. Justification [V], quick seed 15 on F606
  (Istanbul Park): at tick 1687 prop piece 19 rests on the road (shape 182) as the player's car
  hits it; at 1688 it touches piece 24 side-on at (569.18, 16.42); ticks 1689–1947 it has no
  contact at all while it flies at about 27 m/s over a pocket with 0 triangles (586.7, −0.1 to
  620.7, −31.5); at 1948 it hits the boundary sheet at (628.9, −38.8), 42 m below the road, and
  fails at (625, −42, −44), where grass lies above it. Quick 1..56: it catches only that body;
  every other expected loss (seeds 18, 37, 47 ×2, 48 ×2, 53) stays `NoGround`.
- **(i) at the edge** (row 445, F1536, coordinator's approval of 17 December 2026,
  harness only): `Pressed::NoGroundOffEdge`, an expected loss, for a prop or detached piece
  (never a car) whose centre stood over **no road chunk** (the vertical ±5000 m query finds
  nothing) at a tick since its last support or since it appeared, **without having been below
  the road surface over it before**. `PieceHistory::observe_ground` checks it every tick for
  every unparked prop body (`road_top`, one track query; quick seed 15 replay 10.9 s against
  10.4 s, same digest). A body that went below the road over road triangles first (spawned or
  wedged under it, pushed through it) is never counted, wherever it drifts afterwards; a
  support above the road starts the record again, a support below it does not.
  Justification [V], quick seed 15 after the AI rules port (Istanbul Park route 0, 9 cars,
  chaos mix; it passed on the merge base only because the trajectories differ): break piece
  160 appears at tick 4675 at (721.89, 15.80, −173.74), about 1 m above the road (14.77); it
  is held at spawn, flies, touches something at (722.04, −174.28) over road, which ends the
  `NoGroundOnPath` flight segment, and crosses the mesh edge (near z −175.15; no triangle for
  x 716–728 beyond it) at (722.37, −175.19) at y ≈ 15.2. It falls 34 m while its xz drifts
  back to (722.32, −175.12), 2 cm inside the edge, so the vertical query at the failure point
  hits road and `NoGround` missed it (failure `out-of-bounds` at tick 4866). With the rule it
  is `NoGroundOffEdge`; piece 155 in the same hole stays `NoGround`. Tests:
  `piece_history_counts_leaving_over_the_edge_not_going_through_the_road` (including a piece
  that spawns with road beneath, goes below it and drifts off the edge: not counted) and the
  ignored `road_top_sees_the_edge_piece_160_crossed` on the shipped track.

## 10. Sarthe: "invalid contact material inputs" (F458)

le-mans saw it once on 592430d: the 9-car Sarthe quick scenario of the then seed 39 (stock cars)
retired car 5 at tick 2419. Replay: main checkout `local/lemans/soak/quick-37-40/seed-39.inputs.tsv`.

- [V] It does not reproduce on current main: F444 and F447 changed the trajectories.
- [V] Reproduced on 592430d in a temporary worktree, with a print of the rejected input:
  - car 5 lies upside down (body up y −0.98);
  - wheel 2's ray hits the road at fraction −8.5e−8, a hit at the ray start;
  - `contact_material::resolve` rejects any fraction outside 0..1, and the car retires.
- [V] The port's ray test `triangle::query` keeps the original's f32 tolerances. It accepts
  fractions from −1e−6 to just above 1 and keeps them, not clamped. The leaf query's running
  fraction is the product of such hits.
- So the original passes −8.5e−8 on to the wheel contact. Only the port's guard was stricter.
- Fix: the guard accepts the ray test's own range (`triangle::FRACTION_LOW..=FRACTION_HIGH`);
  anything outside it still fails.
  - [V] With that guard the same replay on 592430d passes 2419/2419 ticks.
  - Unit test in `contact_material::tests`.

## 8. Open

- The 16 ms step against the original's per-frame step (F320; seeds 22 and 59, the pile-up depth).
- Continuous collision (section 7): all four kinds are swept since row 10 (route props since the
  AE34B0 port, cars since row 83, the boundary sheet and body pairs since row 10). Left: pieces
  that spawn deep inside a neighbour, or that the car presses down, and leave through the road in
  one correction pass (backlog row 317 family, section 7 "Boundary sheet and body pairs"; needs
  CAPTURE_BACKLOG row 43).
- Kind-5 cylinders and `cylinderFacets` (10) against the port's 12-sided prisms.
  F462: static route cylinders use the round kind-5 support and features; the
  contact path never reads `cylinderFacets` (BOX_CONTACTS.md "Cylinders and
  spheres"). Pieces keep the prisms.
- First-corner pile-up: the exact 0x795C00 segment test. The live comparison on Donington
  (F433, [FIRST_CORNER_LIVE.md](FIRST_CORNER_LIVE.md)): the original's field also gets through
  Redgate; the main difference is its much harder launch, not the alongside logic.
  F444 ported the AI traction control and ABS cap (the launch); the Jarama route 1 12-car race
  now has no retirement.

## 11. GPU device loss (backlog row 168)

10 December 2026, Claude Code.

**Failure [V].** In the L03 night gate (F1146) an NVIDIA driver fault lost the device of two
grid-app processes at once. Bevy 0.19.1 logged "Caught DeviceLost", but the frame already running
went on. The swap-chain texture failed, and the frame-split readback (`frame_split.rs`, `collect`)
mapped a buffer that wgpu 29 had invalidated together with the device. `Buffer::get_mapped_range`
then panicked in the compute task pool, and the process ended with a panic report.

Bevy's own reaction to a loss is `RenderErrorHandler`, whose default returns `AppExit::error()`
and `StopRendering`. It runs only at the next extract, after the frame that panicked.

**Original [D].** GRID's D3D9 renderer recovers:

| Address | Role |
|---|---|
| 0x00A9DE2E | Inside the frame function. When `Present` returns `D3DERR_DEVICELOST` or `D3DERR_DRIVERINTERNALERROR`, it calls the "lost" helper and sets the lost flag. |
| 0x00A9DB40 | The "lost" helper. It logs "[D3D] Device lost" (string 0xD34F08) and releases the default-pool resources. |
| 0x00A9DC70 | The frame function. While the flag is set, it calls `TestCooperativeLevel` and skips rendering until the result is `D3DERR_DEVICENOTRESET`. |
| 0x00A9DB60 | The reset. It logs "[D3D] Device reset" (string 0xD34F1C), calls `IDirect3DDevice9::Reset` and rebuilds the released resources. |

**Port [V], exit instead of recovery.** Bevy's `RenderErrorPolicy::Recover` rebuilds most of
Bevy's own render state, but not all of it, and not the port's (see "What a reset would need"
below). A recovered device would draw some meshes and images blank or missing and use dead
buffers held in caches. Until a reset covers all of them, `crates/grid-app/src/gpu_loss.rs` ends the process:

- **Exit code.** The code is 30 (`DEVICE_LOST`), with one line: "GPU device lost (…): the game
  cannot continue without it; restart it."
- **Detection.** A device-lost callback is installed after Bevy's on every device (`RenderStartup`).
  It records the loss.
- **The frame that is running.** The frame-split readback skips mapping once the loss is known.
  A panic after the loss, on any thread, ends the process with the same line, not a crash report.
- **Ending the process.** A `First` system ends the process on the next frame. A 10 s watchdog
  covers a main thread that is stuck on the dead device.
- **Error handler.** It is replaced. It exits with 30 on `DeviceLost` or after a recorded loss.
  For any other render error it keeps Bevy's behaviour (error log, `AppExit::error()`,
  `StopRendering`).

**Test.**
- `gpu_loss::tests::a_destroyed_device_reports_the_loss` destroys a real device in its own process.
  `wgpu::Device::destroy` is the closest a test can get to a driver fault: wgpu invalidates every
  resource and calls the callback.
- `GRID_SIMULATE_DEVICE_LOST=FRAMES` (developer builds) destroys the running game's device after
  that many frames, for a smoke run of the whole path. The simulation records the loss itself just
  before `destroy`. The vendored wgpu-core calls the callback of a real loss (`Device::lose`,
  `device/resource.rs`) at once, before any call can fail. It delays the callback of `destroy` to
  the next device maintain, though, and the first smoke run showed what that does: the
  frame-split mapping panicked first, the hook did not know of the loss yet, and Bevy exited with 1.

### Diagnostics, report and safer next start (row 198, 13 December 2026)

Issue #103 (Radeon RX 9070, DX12) ends in a `Present` error 0x887A0005, and nothing in its log
says why. Row 198 adds three things to the exit above, for every GPU and backend.

- **Reason and DRED [V on NVIDIA DX12 for the reason and DRED being on; a `RemoveDevice` loss
  records no breadcrumbs, so their content needs a real fault; see the log entry].** `gpu_dred::enable` switches on DRED
  (auto-breadcrumbs and page-fault data, FORCED_ON) before the renderer creates any D3D12 device,
  when the backends include DX12. On a loss the callback reads the raw device through
  `Device::as_hal::<Dx12>` and logs `gpu_removed_reason` (`GetDeviceRemovedReason`), the DRED
  device state, the operations around the first one each unfinished command list did not complete,
  and the page fault with its allocations. The first line of every report names the adapter,
  driver and backend. On Vulkan the driver's `VK_EXT_device_fault` report follows (row 341, a
  wgpu-hal patch; not on Android). The report is computed inside the device-lost callback, before the exit.
  With the D3D12 debug layer on (`WGPU_VALIDATION=1`), the report also lists the layer's last 16
  stored messages (`gpu_debug_layer`, from `ID3D12InfoQueue`), which the wgpu-hal hook does not
  forward to the log (row 344).
- **Every device.** `texture_upload::device_policy` gives the race's device and the screens'
  device (menu, loading screen) the same recovery backends and DRED, so a loss on the loading
  screen is reported as fully as one in the race.
- **Report and message.** `gpu_recovery::write_report` writes `DATA_DIR/gpu-device-lost.txt`;
  a start without a terminal also shows a message box naming the report and the run log.
  Only the first caller of `end` exits; the watchdog and panics that follow park.
- **Next start.** `gpu_recovery::recovery` reads the report of the same revision and either
  limits the backends to one that was not lost and has a GPU adapter, or applies safe settings
  (shadows off, detail low). Player builds always do this; developer builds only with
  `GRID_GPU_RECOVERY=on` ([SETTINGS.md](SETTINGS.md) "GPU device loss report").
- **Smoke switch.** `GRID_SIMULATE_DEVICE_LOST=remove:FRAMES` calls `ID3D12Device5::RemoveDevice`
  on a DX12 device, which makes the driver remove it as a real fault would: `Present` or the next
  submit fails, wgpu-core calls `Device::lose`, and the callback reads the reason. On another
  backend it falls back to `destroy`.

### Second loss (F1372, row 189, checked 12 December 2026)

**Observed [V].** One of twelve Enhanced Le Mans memory runs of F1372 (11 December 2026) lost its
device at t 150 s while another session's grid-app shared the GPU. The log has the L03 signature:
"Caught DeviceLost", a Compute Task Pool panic at wgpu-29.0.4 `wgpu_core.rs:2253` ("Buffer with
'' label is invalid") and exit code 1. That binary was built from 679dc3b05, before the
`gpu_loss.rs` commit 068b4535e, so it had no exit path.

**Current code [V].** `GRID_SIMULATE_DEVICE_LOST=1500` on Enhanced Le Mans 24 with a build that
contains 068b4535e prints `gpu_device_lost reason=Unknown … exit_code=30`, then the same panic,
which the hook ends with the one line and code 30. A real loss reaches the callback even earlier:
wgpu-core's `handle_hal_error` calls `Device::lose`, which calls it at once [D].

**Left open.** Something still maps a buffer after the loss is recorded (backlog row 191). The
exit is clean, but the reset below needs every mapping to stop after a loss.

### Race Day Vulkan losses (18 December 2026, rows 191 and 198)

Two real losses on the RTX 4070, NVIDIA 621.47, both at Donington with 11 opponents.
Evidence under `local/integration/raceday-58e303cf9/`, `window.log` and `gpu-device-lost.txt` in each:

- `window-control-20261218-145936` (earlier `4cfa1b857006-raceday-dx12-shader-stages-f99a9286cadf`):
  during Plain warm-up, before the start. The subsequent panic was on the main thread.
- `rewind-keys-9e67bcf38-20261218-222637` (`9e67bcf38`): after a successful keyboard Flashback,
  retirement and exit from the Results replay, before Continue. The last screenshot was saved
  at 20:34:02.175 UTC, about 3.9 s before the loss, with no pending screenshot request in the log.
  Windows System and Application had no entries between 20:32:06 and 20:34:41 UTC.

Both reports have `lost_backends=Vulkan`, reason `Unknown`, the wgpu 29.0.4 `wgpu_core.rs:2253`
mapping panic and exit 30. In the second log the first loss message precedes both the swap-chain
validation error and the panic on Compute Task Pool (4). The mapping site does not identify the
original GPU failure. The two traces do not establish a shared trigger or implicate Flashback.

**Validation control.** `rewind-validation-9e67bcf38-20261218-223731/window.log` confirmed
`VK_LAYER_KHRONOS_validation` (Vulkan SDK 1.4.363.1, `WGPU_DEBUG=1 WGPU_VALIDATION=1`).
There were 16 `VUID-VkPresentInfoKHR-pImageIndices-01430` errors (presenting an image still
in `VK_IMAGE_LAYOUT_UNDEFINED`) and 20 `VUID-vkAcquireNextImageKHR-semaphore-01286` errors
(reusing a signalled semaphore). Each of the six screen attachments hit its first error before
the first timed screenshot. In Main, Menu and Race they were all before warm-up Done.
Separately, the loader reported a missing Epic overlay manifest. The test timed out in Instant
Replay awaiting a jump; no loss occurred. A validation error is a failure even when the game
remains playable.

**Code path.** Bevy 0.19.1 `OutputColorAttachment::get_attachment` marks a target as needing
presentation before a render pass actually consumes it. If the blit pipeline is not ready,
`bevy_core_pipeline/src/upscaling/node.rs` used to create the fallback pass only on Apple.
The existing no-camera clear in `schedule.rs` excludes windows targeted by a camera.
Screenshots redirect the camera to an intermediate texture: the copy-back pass in
`bevy_render/src/view/window/screenshot.rs` can independently miss its pipeline. In both paths,
consume the attachment with its existing load/store operations even if no draw can be encoded.
This lets wgpu wait on the acquire semaphore and transition the surface for presentation.

**DX12 control.** `dxc-first-instance-20261218-224737/gpu-device-lost.txt` and `window.log`:
same circuits and renderer build, DX12/DXC with `WGPU_VALIDATION_INDIRECT_CALL=1`. Both races
returned to the menu. Main then lost the device during Plain warm-up, `DXGI_ERROR_DEVICE_HUNG`
(`0x887A0006`), exit 30. DRED: 51 of 72 lists unfinished; `main_opaque_pass_3d` completed
9/156, first incomplete operation `ExecuteIndirect`. Device state `page_fault` but no fault
address. This locates work in flight, not necessarily the failing operation.

**Window retest, 19 December.** Release `c13a9e2a2432`, Vulkan SDK 1.4.363.1, evidence under
`local/integration/raceday-58e303cf9/render-c13a9e2a2-20261219-014317/`. The same eight screen
attachments in `vk-nav` went from 12 invalid presents and 13 signalled acquire semaphores
(`../vk-nav-before-20261218-225218/`) to zero of either. The layer was active. Navigation
completed, including restored focus; `vk-nav/before-after.png` shows all four pages. Both
`keys` and `vk` reached the first retirement board and exited its Full Replay with the
layer active. Neither reported a validation error or a device loss through that point.
Both timed out waiting for focus to move from Replay to Continue. These were incomplete
traversals. `finish` completed two races without the layer. The earlier losses are still
unexplained; this comparison tests presentation during warm-up, not long-run stability.

**Acquisition waits, 19 December.** In `render-c13a9e2a2-20261219-091428/keys` the
focus acknowledgement took 747 ms. At 07:16:37 UTC, after focus returned but before
Continue, wgpu reported `Unexpected`, then surface `Validation` and exit 30. In
`render-c13a9e2a2-20261219-091830/keys` the same keyboard jump (1190 → 571), retirement
and 253-frame Full Replay returned to the garage. Continue was focused in 642 ms and
accepted in 165 ms. The second race reached its retirement board before the same failure
at 07:24:09 UTC. Neither run logged a Khronos validation error.

`wgpu-core/src/present.rs` gives acquisition 1000 ms. In wgpu-hal 29.0.4
`vulkan/swapchain/native.rs`, the wait for the previous submission returned `Ok(false)`
on timeout, but its caller ignored the boolean and reused the semaphore. Independently,
after a successful `vkAcquireNextImageKHR`, `vkWaitForFences` could return `VK_TIMEOUT`.
The generic error conversion maps that to `DeviceError::Unexpected`, which wgpu-core
reports as device loss. This is distinct from a driver reporting `VK_ERROR_DEVICE_LOST`.
The earlier logs lack the raw result and cannot identify which operation failed.

On the first timeout, leave the slot unused. On the second, return a surface timeout
and keep the acquired image and its semaphore slot. The next frame waits on the same
fence before resetting it and passing that image to the renderer. A second acquire
would lose the first image and reuse a semaphore that has not been consumed. The
`Vulkan acquire fence timed out` and `ready for retained image` messages distinguish
this path from an ordinary timeout inside `vkAcquireNextImageKHR`.

**Controlled timeout [V], not a diagnosis of the earlier losses.** A process-local
test layer returned `VK_TIMEOUT` twice on the same image fence after acquisition 12,
then once on the pre-acquire timeline wait after acquisition 17. It did not stall the
driver. `wsi-aba516623-20261219-104408/before` on `58e303cf9` reported the same
`Unexpected` loss, exit 30, on the **first** timeout. `after` on `aba516623` completed
navigation, but the checker lacked wgpu-hal log evidence. With
`RUST_LOG=info,wgpu_hal::vulkan::instance=debug,wgpu_hal::vulkan::swapchain::native=info`,
`render-aba516623-20261219-110454/vk-timeout/window.log` confirms two timeouts for
image 0, the same fence becoming ready with the acquisition count still at 12 and a
third timeout before reuse. Bevy logged three surface `Timeout` errors. There was no
device loss or validation error. Eight screen attachments, eleven screenshots and
restored Main focus passed with the Khronos layer active. The synthetic events
demonstrate the mapping and recovery path, not how often either wait expires in play.

### What a reset would need (11 December 2026)

This is a source survey of the vendored Bevy 0.19.1 (`third_party/bevy_render`, `bevy_pbr`,
`bevy_core_pipeline`) and of grid-app. Nothing here has been run on a recovered device.
The note above (10 December) said `Recover` replaces only the device, the queue and the pipeline
cache. That is wrong: it rebuilds much more.

**How Bevy recovers [D].**
- `Recover(RenderCreation)` creates new render resources. `settings.rs` `unpack_into` installs a
  new device, queue, adapter, instance, device error handler and `PipelineCache::new`.
- `error_handler.rs` then moves the state from `Reinitializing` to `Initializing` and runs the
  whole `RenderStartup` schedule again. `lib.rs` documents that schedule as "potentially run
  multiple times, and not on a fresh render world".
- Every resource registered with `init_gpu_resource` is built again from `FromWorld`.
- Every `RenderAssetPlugin` adds `collect_render_assets_to_reextract` to `RenderStartup`.
  It drains `RenderAssets<A>` (meshes, images, materials through `ErasedRenderAssets`) and queues
  each id for extraction again from the main world.
- What is rebuilt: material bind-group allocators and pipelines, `RenderMeshInstances`, the mesh
  allocator, the morph-target allocator, the texture cache, fallback images, the default sampler,
  window surfaces, view and global uniforms, light and culling buffers, the batched instance and
  indirect buffers, the render phases and the specializers.

**Bevy state that survives with dead handles [D].** These are plain `init_resource`, `Local`
or static state, so `RenderStartup` does not touch them:

| State | Where | Effect after a reset |
|---|---|---|
| `SparseBufferUpdateBindGroups.pipeline_id` | `render_resource/sparse_buffer_vec.rs` | The id indexes the new pipeline cache, which no longer holds that pipeline. Every PBR mesh upload uses it. |
| `GpuReadbackBufferPool`, `GpuReadbacks` | `gpu_readback.rs` | Pooled buffers of the old device. |
| `GpuArrayBuffer<C>` | `gpu_component_array_buffer.rs` | Buffer of the old device. |
| `ViewEncoder` (DRIG patch, CAR_REFLECTIONS 4.7) | `lib.rs`, `renderer/render_context.rs` | Can hold an open command encoder of the old device. |
| `DRIG_RENDER_ADAPTER` (DRIG patch, row 158) | `lib.rs`, a `OnceLock` | Keeps the first adapter's info. Wrong only if the new adapter differs. |
| `MipGenerationPipelines` | `bevy_core_pipeline` `mip_generation` | Pipeline ids of the old cache. |
| OIT resolve pipeline id | `bevy_core_pipeline` `oit/resolve`, a `Local` | Same. |
| SSAO thickness buffers (DRIG patch, F905) | `bevy_pbr` `ssao`, a `Local` | Buffers of the old device. |
| `AtmosphereProbeTextures`, sprite `ImageBindGroups`/`SpriteMeta`, SMAA pipelines, auto-exposure buffers | `bevy_pbr`, `bevy_sprite_render`, `bevy_anti_alias`, `bevy_post_process` | Affected only where the port uses them. |
| Mesh shader defs chosen from device limits | `bevy_pbr` `render/mesh.rs`, set in `finish` | Wrong only if the new device has other limits. |

Bind-group caches keyed by object ids (the DRIG `BindGroupCache`, tonemapping, upscaling, FXAA
and CAS) are safe: new objects have new ids, so lookups miss and the old entries expire.

**Assets whose CPU data is gone [D].** Re-extraction needs the main-world copy:
- `MAIN_WORLD | RENDER_WORLD` assets are cloned again (`render_asset.rs`).
- A `RENDER_WORLD`-only mesh had its data taken at the first upload. Re-extraction logs
  "... with RenderAssetUsages == RENDER_WORLD cannot be extracted", and the mesh is no longer drawn.
- A `RENDER_WORLD`-only image comes back with `data: None` (`texture/gpu_image.rs`
  `take_gpu_data`: there is no previous GPU asset after the drain, so the empty upload counts as
  valid). It is uploaded blank and no error is logged.
- No public call forces re-extraction (`RenderAssetsToReExtract` is `pub(crate)`). The only lever
  is to change the main-world asset (`Assets::get_mut` sends `AssetEvent::Modified`) after
  reloading its data.

grid-app creates such assets in 64 places. Examples: the car reflection overlay, paint normals,
car reflections, the packed far geometry, the cockpit surface, the crowd billboards, the front-end
world, garage, livery carousel and loading screens, OSD scenes, results art, smoke, tyre smoke,
the water probe, ground AO, and the track-surface shader buffer. Render targets that the GPU
fills each frame need nothing. DDS images and generated meshes that carry data would come back
blank or missing.

**Port state that survives [D].**
- **Rebuilt by `RenderStartup`.** These are created by grid-app in `RenderStartup` and come back:
  - the balance pass, packed-far copy, day-mask wedge, frame split and track grade resources;
  - the pipeline-id resources of 24 files;
  - the device-lost callback (`gpu_loss.rs`).
- **Survive with dead handles.** Lazy caches in render systems, held in plain resources, `Local`s
  or `Mutex`es and rebuilt only when a size changes. About 20 sites, including:
  - `mesh_stream.rs` scratch;
  - `native_background`, `native_glazing_motion`, `native_thin_optical`, `native_thin_reduced`;
  - `crowd_pairs`, `object_samples`, `encoded_lamp_owner`, `opaque_backing`;
  - the OSD scene textures and uniforms;
  - the smoke viewport buffer;
  - `source_trees/gpu_facing`, `thin_motion`;
  - the track-grade, frame-split and coverage-probe buffers.
- **Rebuilt each frame.** About 35 bind groups, which are safe once their inputs are new.
- **No other devices.** grid-app creates no device outside Bevy. The other `request_device` calls
  are in tests.

**Upstream position [D].**
- The 0.19 release note on render recovery says `Recover` reinitializes the renderer and keeps the
  app running. It also admits flicker, to be fixed later.
- The default handler quits on purpose. Its comment calls recovery "overzealous at the moment".
- The `render_recovery` example warns that the computer may need a restart.
- None of them mentions the `RENDER_WORLD`-only limit or the state that survives.

**Verdict.** Upstream does not block a reset: a supported path exists, and it does most of the
work. On its own it is not a full reset. It needs four pieces in the port:

1. **Vendored Bevy patches.** Register every surviving Bevy resource in the table above with
   `init_gpu_resource`, or clear it in `RenderStartup`. A `Local` cache becomes a resource that
   `RenderStartup` resets. `DRIG_RENDER_ADAPTER` becomes a lock that `unpack_into` overwrites.
2. **One device generation for the port's caches.** A render-world resource with a counter that
   `RenderStartup` increments. Each lazy cache stores the generation it was built for and rebuilds
   on a mismatch. This replaces about 20 separate fixes with one shared check. A test walks the
   render systems' `Local`/`Mutex` buffer caches, as `gpu_test_process.rs` already walks the
   device calls.
3. **Reload RENDER_WORLD-only data.** A `RenderStartup` system that runs after the first device
   sends an event to the main world. There, every asset whose CPU data was dropped is either
   reloaded through `GameFs` or built again, then marked modified. The 64 creation sites need one
   registry ("asset X comes from file Y" or "from builder Z"). Keeping `MAIN_WORLD` copies instead
   would cost RAM for every texture: the desktop limit is 6 GB, and phones have less.
4. **The policy switch.** `gpu_loss.rs` returns `Recover(RenderCreation::Automatic(...))` on
   `DeviceLost` instead of exit code 30. It keeps the exit for a second loss within a short time,
   and for a failed `request_device`.

**Test plan.**
- `GRID_SIMULATE_DEVICE_LOST=FRAMES`, then capture a few frames after the recovery. Compare them
  pixel by pixel with an uninterrupted run at the same tick, on the race, the front-end and the
  results screen.
- A unit test that a cache built under generation 1 rebuilds under generation 2.

**Cost and priority.** This is several days of work in vendored and port code. In months of
nightlies, two device losses have been seen (F1146, F1372). Until the reset exists, exit code 30 with its
one line is the safe behaviour. The recovery itself has no original fixed-function equivalent to
port, so its fidelity is the D3D9 behaviour above: the game skips frames while the device is lost
and continues after the reset.

