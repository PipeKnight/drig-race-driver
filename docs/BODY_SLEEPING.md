# Rigid-body sleeping: original and port — F541

21 October 2026. The original world puts a body island to sleep once every body in it has stayed
below its stationary thresholds for turnOffTime seconds; asleep bodies leave the active list and
cost nothing until something wakes them. Until this entry the port's grouped frame admitted only
never-sleeping bodies (RUNTIME_LIMITS_AUDIT.md A11/A12), so every broken prop piece was solved,
advanced and collided on every tick for the rest of the race. Static analysis of the unpacked image
(20 October 2026, private notes `local/handoff/sleeping-research.md`, decompiles under
`local/robust/decomp/sleep01..03/`); measurements in section 6. Labels: [D] read in disassembly or
decompile, [P] already verified by an earlier port comparison, [I] interpretation, AUTHORED port
choice.

## 1. Body fields and settings

| Body field | Meaning |
|---|---|
| +0x210 / +0x220 | angular / linear velocity [D, P `impact_frame::asleep`] |
| +0x3A0 | sleep timer in seconds [D] |
| +0x3A4 / +0x3A8 | linear / angular stationary threshold, squared [D] |
| +0x3AC / +0x3B0 | wake force / wake torque threshold, squared [D] |
| +0x3B4 | turnOffTime (plain); FLT_MAX = never sleeps [D] |
| +0x3FC | parking radius squared (FLT_MAX = never parked) [D] |
| +0x413 | parked flag (in the parked list) [D] |
| +0x308 / +0x30C | parked-list next / prev [D] |
| +0x400 | list state: 0/1 = in active list 0/1; -1 = asleep, in no list [D] |
| +0x300 / +0x304 | active-list next / prev [D] |
| +0x2C, +0x18, +0x8, +0x2FC | island byte, root, root's first body, next body in island [D] |

The body constructor B11F40 squares the descriptor's thresholds and copies turnOffTime unchanged
[D; `physical_constructor.rs` already did, P]. Prop pieces (rbDefault): stationary 0.3 / 0.3,
turnOffTime 1 s, wake thresholds 0, parking radius 50 [D values, DYNAMIC_PROPS_RESEARCH.md]. Lost
wheels: stationary 0.1 / 0.1, turnOffTime 1, never parked [P WHEEL_DETACHMENT.md]. Cars: turnOffTime
FLT_MAX and parking radius FLT_MAX, so **cars never sleep** [D+P].

## 2. Sleep test and transition

- **B0FE60** (per body, inside the island frame B7B850, before gravity): the timer resets to 0 if
  turnOffTime is FLT_MAX, if |w|² ≥ the angular or |v|² ≥ the linear threshold, or if a pending
  force or torque exceeds its wake threshold; otherwise it grows by the step and, at turnOffTime,
  clamps there and reports asleep [D]. Already ported as `impact_frame::asleep` [P].
- If every body of the island reports asleep, the frame returns **status 1** before solving;
  capacity overflows return 1 as well [D]: more than 200 bodies or 1000 constraints, or more than
  3000 rows in B7ACC0. Ported in row 15 for islands without a car (`impact_frame::over_limit`;
  RUNTIME_LIMITS_AUDIT section 2.2); an island with a car is solved over them (AUTHORED). Status 2 (every body outside its parking radius) is the
  park path (section 8); the sleep test has priority.
- **B77310** writes the status to the root (+0x30) and, for a nonzero status, clears every island
  contact's written-back normal force (+0x3C = 0, B0F0A0) [D].
- **AD8130**, after all island frames: status 1 → **B24D70** sleeps the island: per body unlink from
  the active list (+0x400 = -1), zero linear and angular velocity, clear force, torque and impulse
  accumulators. The timer stays at turnOffTime and the island links are kept [D].

## 3. What an asleep body skips

Everything that walks the active list [D]: the pose advance (AD7040), the broad phase B18300 (pairs
come only from active bodies; asleep–asleep and asleep–static pairs are never made), grouping
AD6C40 and therefore the island frame (no sleep test, gravity, solve or damping). The narrow phase
uses an asleep body's current pose when an awake body touches it.

## 4. Wake paths

| Path | Original | Port |
|---|---|---|
| Contact with an awake body | B184F0 collects the islands of asleep bodies in pairs with contacts; their pairs are collected again; AD7110 wakes them with B24E70 (zero velocities, link into the current list, timer 0) before grouping, so they are solved this tick [D] | `grouped_physical_frame::tick`: after the provider, contacted sleepers' islands wake (`wake_island`) and the provider is called a second time; the continuous stage runs only in the first call |
| External contact pool | AD6C40 wakes the island of a referenced asleep body [D] | the external prefix wakes its islands before grouping |
| Joint partner | AD6C40 pulls an asleep A through B's joint list; jointed bodies share an island [D] | `contact_groups` AD6C40 port pushes B-side joints when A is asleep and links the pulled bodies |
| Joint created | B825E0 wakes the asleep side into the awake side's list [D] | `dynamic_props::make_joint` |
| Joint removed | B82430: asleep A wakes its island, else A's timer restarts; an awake dynamic B's timer restarts [D] | `dynamic_props::remove_joint` |
| Forces | B0FB10 / B0FA20: a force above the wake threshold wakes (pieces: any force) [D] | pieces receive no external forces in the port; not needed |
| Unpark | AD6480 wakes parked bodies back in range [D] | `grouped_physical_frame::unpark` at the start of the tick (section 8) |

Between ticks `grouped_physical_frame::wake` links a woken island into the carried world's heads
(world[7 + selector], world[9 + selector]).

**Contacts after a wake (F697).** When a contact wakes a sleeper, the tick has two collections. The
second replaces the first, and its pairs with bodies still asleep are dropped. So the solved pool is
the external prefix plus the second collection, and the original's body events see only those
contacts [D, from the B184F0/AD7110 order above].

- Until F697, `vehicle_world` (the solo car with prop pieces) added up the provider's call lengths.
  After a wake its count therefore also included the first collection.
- `physical_world` returns the pool at full capacity, and the slots after the solved prefix hold
  earlier ticks' bytes. The over-count reached into those slots:
  - **When the count was larger than the pool:** the body-event check stopped the run with
    `unsupported body event pool or query ownership` (Donington chaos-prop seeds, F697);
  - **otherwise:** the car's body events and `last_active_contacts` (the soak's contact readers)
    read stale contacts as current ones.
- Since F697, `advance_with_geometry_provider_counted` / `advance_with_deformation_counted` return
  the length of the solved prefix, and `vehicle_world` uses it.
- `multi` and `source_vehicle` already kept only the last call's records (`recorded.clear()`, an
  assigned count).

## 5. Port (F541)

- `dynamic_props::body_settings` passes the piece's turnOffTime (was FLT_MAX); the grouped frame no
  longer rejects it (A11). Status 1 without a car clears the island's contact +0x3C and, after the
  root loop, sleeps every body (`sleep_body`, B24D70). Status 1 for an island that holds a car (a
  capacity overflow; cars cannot pass the sleep test) still pauses (A12, narrowed); status 2 parks
  since F546 (section 8).
- `contact_groups`: `ASLEEP` (+0x400 = u32::MAX); validation accepts asleep bodies outside the active
  chain and refuses contacts that name them; `physical_world::advance_owned` accepts
  `active + asleep = bodies`.
- `PropWorld::contacts`: an asleep piece makes no static-geometry contact and no pair with another
  asleep piece (B18300). Car–piece and awake–asleep pairs are still made, which is what wakes them.
- Parking (status 2, B24DF0 / AD6480) followed in F546 (section 8).
- Identities: unchanged (`tools/identity.tsv`). The identity runs have no dynamic props, and cars
  never sleep, so their worlds never take a sleep path.
- Tests: `pieces_at_rest_sleep_and_a_car_wakes_them` (Le Mans tyre wall 969: 24 of 44 pieces asleep
  after 600 ticks at rest, a car driving at the pile wakes some), and the cost probe
  `sleeping_cost_on_a_broken_nurburgring_field` (section 6).

## 6. Measurements

All release builds of d186946d (before) and the sleeping commit, on the shared PC (other sessions
building; wall times vary up to 4× between runs, so only paired or same-run figures are compared).
Evidence: `local/r27/measure/`, `local/r27/ab/`.

**Paired, same pile, same process** (`sleeping_cost_on_a_broken_nurburgring_field`): Nürburgring
drift circuit (route_1), 2 cars at rest, breakables broken at rest with `queue_break`, settled, then
cloned; one copy keeps sleeping, the other has every piece woken with turnOffTime FLT_MAX; the
copies tick alternately (env `GRID_SLEEP_AB_KINDS`, `_PIECES`, `_SETTLE`, `_TICKS`).

| Pile | Settle ticks | Pieces | Asleep (mean) | Sleeping ms/tick | All awake ms/tick | Ratio |
|---|---:|---:|---:|---:|---:|---:|
| tyre stacks | 3000 | 228 | 161 | 2.87 | 5.53 | 1.92 |
| tyre stacks | 300 | 228 | 33 | 5.36 | 5.73 | 1.07 |
| tyre stacks and armco | 300 | 755 | 746 | 7.58 | 18.00 | 2.38 |
| tyre stacks and armco | 300 | 987 | 856 | 12.18 | 24.85 | 2.04 |

An armco break takes its linked run with it (hundreds of pieces in one break), so the armco piles
start at 755. Armco sections settle within seconds; tyres roll and take 30–50 s (39 of 228 asleep
after 600 ticks, 157 after 3000). Most of that was not rolling: tyres on box blocks and on other
tyres rocked on the AUTHORED prism pair contacts and held their islands awake. With the original's
cylinder pairs and shell masses (F549, BOX_CONTACTS.md "Cylinder pairs and piece mass") a
330-piece tyrewall_black_yok pile broken at rest sleeps whole in 4.9 s.

**What an asleep piece still costs.** A sample profile of the sleeping copy alone (987 pieces, 897
asleep; `tools/sample_profile.py`, `GRID_THREADS=1`) puts about half of the tick in memory copies
and frees of whole-world buffers: the 0x424-byte body array and the contact pool are cloned
several times per tick (`physical_world::advance_owned`, `contact_groups` build, the frame's output),
so every body, asleep or not, costs bandwidth. `PropWorld::contacts` still builds every piece's world
hull and tests every piece pair's distance (O(n²)) and every car against every piece. Removing
those copies is a separate grid-world change.

**Sessions** (before / after; the races diverge once the first piece sleeps):

- Milan seed 41, 12 cars, grid-soak 3000 ticks, 72 pieces: piece contacts 349 → 12; world tick
  6.87 → 6.26 ms (same run conditions; an earlier run on a quieter PC measured 16.5 → 5.4 ms).
- Le Mans career repro, headless, first 3000 ticks: identical breaks before tick 2494; at 26 pieces
  piece contacts 115 → 53 per tick.
- Le Mans full race: at about 400 pieces the main build had 2,100 piece contacts per tick, the
  sleeping build 300–500 at 500 pieces; the world advance per piece stayed about 45 µs (the copies
  above). The main build's player car was wrecked at tick 12,221; the sleeping build raced on to
  tick 45,313 with 641 pieces.
- Nürburgring drift battle (route_1, 8 BMWs, autopilot, headless, 20,000 ticks): main 126 breaks
  and 813 pieces at the end, sleeping 32 breaks and 345 pieces; tick costs not comparable (the
  runs had 4× different load at 0 pieces).
- grid-soak `--chaos prop` on Nürburgring route_1, 8 BMWs, seeds 1–3, 10,000 ticks (22–46 bodies):
  seeds 1 and 2 diverge (pieces slept), seed 3 keeps its digest (no piece slept); wall time per
  tick 0.997 → 0.825, 0.932 → 0.751 and 1.366 → 1.269 ms. Seed 3's 7 % is load noise, since its
  work is unchanged, so the small-pile gain is within noise.

## 7. Does the original cap ticks per frame?

There is no catch-up loop in the original's physics: the world scheduler A72930 takes **one step of
the real frame delta per rendered frame** (live maxfps 10000, minfps 0, maxTimesToRun 1;
WORLD_STEPPING_RESEARCH.md, F285). A slow frame makes a longer step rather than more steps. Whether
anything clamps the frame delta itself was not read.

## 8. Parking (F546)

Static analysis of the unpacked image through `grid_re.py decompile` (21 October 2026; no live run).
A settled island that is far from the player is **parked**: it sleeps as in status 1 and also joins a
separate parked list, from which it wakes only when the player comes back within its radius (or
when something touches it, as any asleep body).

**Park reference** [D unless marked]:

- **5C6B90** runs once per frame (entity and physics update, argument the frame delta). Unless
  +0x710 is set and when +0x640 is nonzero, it takes car 9EE380(0), then walks the cars with 9EE360
  and takes the first whose byte +0x28 is set. That flag is the player (human) car [I]; the port
  uses car 0, the player in every port session.
- 5C6B90 is slot 1 of the EntityManager service (vtable CDFA28; constructor **5B4C10** names it
  "EntityManager" and zeroes both fields). +0x710 is never set elsewhere (whole-image scan, F548);
  +0x640 is the entity buffer its load method **5CFB30** (slot 4) allocates. So parking runs in
  races once a level is loaded; the race frame 5F0EE0 runs the entity update 7D64B0 itself [D].
- From that car, the physical body [car+0x24]+0xDB0 (5C6D2B); **A69630** copies the body's current
  matrix (+0x1D0), and the point is its translation row (+0x200, the published position). The
  **scale is the constant 1.0** (0x3F800000) [D]. Distances are therefore plain world metres.
- **A725D0**(1, scale, &point) → **AD7D60**: world +0x7D4 = enable, +0x7E0 = point, +0x7F0 =
  scale, forwarded to every frame receiver (+0x11C enable, +0x120 point, +0x130 scale); **AD8480**
  passes the stored values once to the managers it creates (section 9).
- Ordering: the port samples the player body from the committed world before each tick (the
  original's 5C6B90 runs in the per-frame update; its position relative to the physics step was not
  pinned down [I]).

**Out-of-range test B106E0** [D]: d = point − *(body+0x334) (the body position +0x1C0) over four
lanes, squared length summed in the same shuffle order as `impact_frame::dot`; out of range iff
(scale·scale)·|d|² > +0x3FC (comiss/jbe: equal or NaN counts as in range). Prop pieces have
radius 50 → +0x3FC = 2500 (descriptor +0xEC squared by B11F40, already ported).
An entity template with indexed rope ends [overrides the radius to 100](TRACK_READERS.md#finite-initial-bodies);
cars and lost wheels have FLT_MAX and never park.

**Status 2 in B7B850** [D]: with parking enabled, the test runs only when the island has an item
whose byte +0xC is set or whose second body (+8) is 0. This precedes the contact/joint split:
a pile resting on the road and an island tethered to the world both qualify.
Per body, in island order: B0FE60 (asleep count), then B106E0 (outside
count). After the loop: all asleep → status 1; else all outside → status 2; else solve. Over-capacity
islands take a second branch (skipping contacts with +0xD and bodies with +0x414, marked by the
focus freeze B24EF0, section 9) that the port does not have: it pauses beyond island capacity as
before.

**AD8130, status 2 → B24DF0** [D]: per island body B0F2F0(−2): unlink from the active list, +0x400 =
−1, +0x413 = 1, push at the head of the manager's parked list (+0x4C; links +0x308 next, +0x30C
prev); zero linear and angular velocity, clear the accumulators (as B24D70).
B0F2F0 into an active list (any wake) first unlinks a parked body and clears +0x413.

**Unpark AD6480** [D], at the start of the tick when +0x7D4 is set: walk from the parked head
(next = +0x308); a body with +0x413, +0x400 = −1 and not out of range wakes its island with
B24E70(root = +0x2C ? +0x18 : itself, list +0x60). If the next body was taken off the list by that
wake (+0x413 now 0), the walk restarts at the head.

**Port**: `grouped_physical_frame::Manager::park` (enable, point, scale) and `::parked` (head);
`impact_frame::Park` and `out_of_range` (B106E0); `park_body` (B24DF0); `unpark` (AD6480);
`contact_groups::leave_parked` (B0F2F0's unlink); `dynamic_props::park_reference` (5C6B90 /
A69630). `MultiRuntime` and `source_vehicle::Runtime` enable it in worlds with dynamic props.
A piece hit hard far from the player can park while still sinking into the road and keep that
depth until it wakes; the port's margin-based road contact cannot recover it then, and it falls
(grid-soak expected loss `ParkedDeep`, FIDELITY_BACKLOG.md row 91).
Test `pieces_far_from_the_player_park_and_wake_when_it_returns` (Le Mans tyre wall 969, player 80+ m
away, car 1 breaks the wall: 37 pieces parked, all leave the list once the player returns).

**Settle before parking (F561, AUTHORED, owner's request).** B7B850 has no velocity or support
test for status 2 [D, re-read 23 October 2026: the per-body loop counts B0FE60 asleep and B106E0
outside; status 2 needs only every body outside plus the island's one-body or static contact].
So the original parks an island in flight as soon as one of its pieces touches a wall, a barrier
top or the side of another stack while the player is more than 50 m away, and it hangs there until
the player returns. The owner saw this in demolition derby ("tyres and car parts fall asleep in
the air") and asked that bodies land first. `impact_frame::frame` now counts a body as outside
only once its sleep timer (+0x3A0, time under its stationary thresholds) has reached its
turnOffTime. Under gravity a body stays under 0.3 m/s for at most about 0.06 s in flight, so only
resting islands qualify. Shorter waits still parked pieces on sagging piles: 0.25 s left a tyre
0.39 m above where it settles, and 0.5 s left two in a derby (one 1.07 m up, 0.75 m above where it
settles). At turnOffTime every outside body also passes B0FE60, so status 1 comes first: far
islands now **sleep** at rest instead of parking, the parked list stays empty and AD6480 has
nothing to wake. Islands that never come to rest (a rocking tyre) neither park nor sleep, as near
the player. Sleep itself (status 1) cannot catch a body in the air. Measurements and tests: log
F561.

**Hang check (F817).** `MultiRuntime::unsupported` and the tyre-wall test wake a copy of every
sleeping piece and count a piece as hanging when it falls more than 0.2 m while the kept copy stays
put. The drop is read 30 ticks (0.5 s) after the wake (`FALLS_AT_ONCE_TICKS`): a piece without
support falls 0.2 m in 12 ticks from rest. The sleep test does not exclude a balanced body: a
Donington tyre on its rim on the pile (wall 167, after the F817 lift_sunk fix changed the pile) sat
with zero linear velocity and spin 0.02-0.04 rad/s, below the 0.3 thresholds, and slept. Woken, it
moved 0.0001 m in 20 ticks, then tipped over (spin up to 3.3 rad/s) and landed 0.21 m lower after
about 100 ticks. That is a supported body tipping, not a piece in the air.

## 9. Focus freeze of over-limit islands (row 286)

Static reading of the master project's decompiles (B7C010, B77BF0, AD7D60, AD8480, AD8BA0,
AD6C40, B24EF0, B24C60, B24C90, B7B850) and a byte scan of .text for stores to +0x11C [D].

**Who sets the manager's +0x11C** [D]:
- The solve manager (vtable D42654) has three methods for it. Slot +0xC **B7C010** stores the
  enable byte at +0x11C, the point at +0x120 and the scale at +0x130. Slot +0x14 **B7C000** returns
  the byte; slot +0x10 **B7BFF0** returns a pointer to the point. Slot +8 **B77BF0** (the reset)
  clears the byte and zeroes the point.
- No other physics code stores to +0x11C. The scan's other hits are other classes' fields (B08xxx,
  B09xxx, B18E70 at B19436, B81870, B8232E).
- B7C010's only callers are **AD7D60** (the world's set_park, section 8), which forwards its
  arguments to every manager, and **AD8480**, which creates the managers and passes them the
  world's stored +0x7D4/+0x7E0/+0x7F0 once at AD8A1E (not each tick; section 8 said otherwise
  before this entry).
- The world constructor **AD8BA0** starts with +0x7D4 = 0 and +0x7F0 = 1.0.
- AD7D60 is reached from **A725D0** ← **5C6B90** at 5C6D2B with enable 1, every frame of a race
  with a loaded level (section 8).

So +0x11C is the parking enable of section 8, under another name, and it is **on in every race
frame**: the point is the player car body's position, the scale 1.0. The focus branch is live in
races, not only in props-heavy scenes.

**Where the freeze runs: AD6C40, not B7B850** [D]. After building and numbering the islands, the
grouping step AD6C40 reads the enable from the first manager (vtable +0x14) and, when it is set,
the point (vtable +0x10). For each new island (call sites AD6ED5, single worker, and AD6FF9, the
multi-worker branch) it calls **B24EF0**(island, manager +0x68 body limit, manager +0x6C item
limit, &point) before **B24C90** numbers the island.

**B24EF0, freeze farthest** [D]:
1. Clears the island's byte +0x2D. It does nothing more unless the island's body count (+0x20)
   or item count (+0x24, contacts and joints of the island list) is over its limit and the body
   count is below 10000 (the size of the static key buffer at F45BF8, 8 bytes per body).
2. Sets +0x2D, clears every item's byte +0xD and every body's byte +0x414.
3. Key per body: the squared distance from the point to the body position *(+0x334), unscaled
   (the scale is not read). A body with a joint (list +0x320 or +0x324 not empty) gets key 0.
4. qsort with comparator **B24C60**: descending key, farthest first. Equal keys have no defined
   order (MSVC qsort is not stable).
5. Loop: return when bodies ≤ limit and items ≤ limit. Otherwise take the next min(20, left)
   bodies in that order: zero the linear (+0x220) and angular (+0x210) velocity and set +0x414.
   Then every item not yet marked whose body A (+4) is frozen, or whose body B (+8) exists, is not
   fixed (+0xC clear) and is frozen, gets +0xD = 1, its virtual +0xC, and leaves the item count.
   For a contact (vtable D3D434) that virtual is **B0F0A0**: it zeroes the previous impulse +0x3C
   (as for an over-limit island). For the joint (vtable D3ADFC) slot +0xC is **5A42B0**, a bare
   `ret` shared with unrelated classes: a dropped joint keeps its state.

**B24C90** numbers the bodies (+0x404) and skips those with +0x414 when the island's +0x2D is set
(B24CA1..B24CB6), then sets the items' solver indices.

**B7B850, second branch** [D]: taken when +0x11C is set and the island's totals are over the
limits. It skips items with +0xD (returns status 1 if the rest still exceed +0x6C) and bodies with
+0x414 (status 1 if they exceed +0x68). The rest is the first branch: pools, the status 2 park
test over the included contacts and bodies only, the status 1 test, and the solve. Frozen bodies
are not integrated and their sleep timers do not advance.

Interpretation [I]:
- In an over-limit island, the farthest bodies hang still for the frame, wherever they are (in
  the air too), and the island is solved without them. B24EF0 runs again for every new island
  each frame, so the set is chosen anew each frame: a body stays frozen while the island stays
  over the limit and it stays among the farthest.
- A frozen racing car stops dead with zero velocity. The player car is close to key 0, and
  bodies with joints have key 0, so they are frozen last.
- Since the enable is on in every race, the original never sleeps an over-limit island for
  capacity in a race (the AUTHORED car exemption of RUNTIME_LIMITS_AUDIT.md 2.2 assumed it might).
  Status 1 still follows when the frozen set cannot bring the island under the limits, or on a
  row overflow (3000 DOF rows).
- An island of 10000 bodies or more skips B24EF0 and keeps the flags of an earlier frame; out of
  reach of any race.

**Port** ([F1529](../log/F1529.md), rows 286, 364, 365):
- `grouped_physical_frame::freeze_farthest` is B24EF0 together with B24C90's skip. While
  `Manager::park` is set, it runs for each island before packing and keys, sorts and freezes as
  above. Frozen bodies get zero velocities and leave the island's solve list. Their dropped
  contacts lose +0x3C; dropped joints keep their state. The rest is renumbered (+0x404 and the
  items' +0x1C/+0x20) and solved alone, so the park and sleep tests see only the rest.
- A status-1 or status-2 result still sleeps or parks the whole island (B24D70 and B24DF0 walk
  every body, frozen ones too).
- The island item limit counts contacts and joints together (row 364).
- Both race runtimes (`MultiRuntime`, `source_vehicle::Runtime`) set the park point every tick,
  with or without props (row 365). Only diagnostic clones switch parking off.
- Not kept as bytes: the island's +0x2D, the items' +0xD and the bodies' +0x414. Nothing outside
  the frame reads them in the port, and B24EF0 clears them again for every island it handles.
- The sort is stable where MSVC qsort leaves equal keys (bodies with joints) in no defined order.
- The car exemption (row 287) now applies only while parking is off.
- `Output::frozen_islands` counts the islands the freeze reduced; `MultiRuntime::pool`
  adds them to `islands_over_limit`.

## Open

- **7D75F0**, called by 5C6B90 with the same point and scale and 1000.0: the entity manager's
  distance reset of broken entities. An entity whose origin (+0x70) is at least 1000 m from the
  player and none of whose pieces is within 1000 (s²d² < 1000, the parameter unsquared) is reset
  (7D6760(1,1)). Not ported.
- The port of the focus freeze (section 9, FIDELITY_BACKLOG.md row 286).
- The role of B15280 on shape +0x184 (pair cache removal) and B187D0.
- B692B0 creates bodies and sleeps them immediately; owner unidentified.
- The per-tick whole-world copies in grid-world (section 6): removed in F546 (PERFORMANCE.md).
