# AI rules recovered from the binary: choreographer place, reduced mechanics, retire side and drift (December 2026)

13 December 2026, Claude Code. Static analysis for FIDELITY_BACKLOG rows 261, 264 and 266. It
covers the choreographer's place and lap-length inputs, what the Virtual_Performance slot feeds,
the retire side of a failing car, and the drift-AI rules that the port had marked AUTHORED or [I].
Observations read from the image are marked [O]. Interpretations are marked [I]. No live capture
was taken. Decompiles came from the shared master project (`grid_re.py decompile`). Where the
master project was locked, disassembly came from `grid_re.py dis` (capstone). The pseudocode stays
private in `local/re-cache/`. Port references are to `crates/grid-tools/src/` on origin/main
8d08fda2f.

## 1. Choreographer place and lap length (row 261)

### 1.1 What the place vfunc +0x10 reads [O]

- The choreographer participant (constructor 0x408C60) holds the following:
  - +4: the vehicle;
  - +8: the driver;
  - +0x10: the race block (0x401280): +4 number of participants, the player included (0x669E80);
  - +0x14: the progress tracker record (0x90D820);
  - +0x18: the race-manager entry of the vehicle (0x908EC0: the 0xC08-byte entry at manager
    +0x68 + i·0xC08 whose +0x78 is the vehicle; vtable 0xD0E898);
  - +0x28: the human flag.
- P+0x18 is therefore the race entry, not the vehicle.
- Entry slot +0x10 is 0x90EED0. It returns the entry's +0x10, XOR-decoded with the key at
  0xE5AF88. This is the place **within the car's class**. The overall position is slot +0x8
  (0x90EE50, entry +8). The previous position is slot +0xC (0x90EE90).
- Writer: class_positions 0x90B5B0 runs in two passes.
  - First it sorts all entries with `order` 0x908CF0 and sets each overall index through vf +0x54
    (0x90F7E0, which also keeps the old value in +0xC).
  - Then, per class, it writes a running counter through vf +0x84 (0x90F830). The class is
    `clamp(vehicle+0x2E58, 0, 5)`. Entries without a vehicle are skipped.
- The place is 0-based.
- [I] In a single-class field the class place equals the overall position.
- Readers found: the conveyor 0x403E20, in states 2 and 4 (compared with the target place) and in
  state 5 (place > 0).
- Second reader [V]: the speech car record 0x438C10 stores the class place + 1 in its +0x5C. The
  condition parameter `playerPosInClass` (getter 0x418F80, name 0xCB6A18) reads it, and in the
  shipped `eventSpeech.bin` only the LeMans events name that parameter. The port does not speak
  the LeMans events (row 565). The search covered the cached decompiles that look an entry up
  through 0x908EC0; other callers of the slot are not excluded.
- Set-up writes [V]: 0x90E480 is the entry's constructor and 0x90E930 its reset. Both store the
  XOR key itself in +8, +0xC, +0x10, +0x14 and +0x18, which decodes to 0. A new entry therefore
  reads as place 0 until class_positions runs.

### 1.2 Retired and finished cars [O for the sort]

- `order` 0x908CF0 tests only one status: vf +0x50 == 1 (finished).
- Finished entries rank first, by 64-bit finish time (vf +0x30). When race type +0xF1B0 is 3 they
  rank by progress instead.
- Every other status (0, 3 or any other value) ranks by progress, larger first. Progress is
  vf +0x48: laps plus the fraction at entry +0x70.
- There is **no retired test**: a retired car ranks by its distance, not last.
- The status setter 0x9100B0 has one caller, 0x59AAC0. [I] It is a mode-specific finish path: it
  also sets vehicle +0x2E64 = 1.
- **Retirement sets status 3 and freezes the entry once the car has stopped** [V] ([F1695](../log/F1695.md)):
  1. The retire drive asks for the car's removal at 0.5 m/s or below (0x79C6E0, and 0x79A090 for
     the failure drive). The request is byte +0x38 of the driver's output record at driver +0x2CE0.
  2. 0x4047E0 reads it (driver +0x2D18) and stores 3 in vehicle +0x2E64, for cars of controller
     type 1 (AI) whose state is still 0.
  3. The entry's clock update 0x90E870 runs only while the entry status +0x74 is 0. It copies the
     nonzero vehicle state into the status. That update still advances the clock; later ones do not.
  4. From then on 0x90F790 no longer writes the lap fraction and 0x913BE0 skips the car's gates.
     `order` keeps ranking it by the frozen progress.
- The other stores of 3 in vehicle +0x2E64 are the player's retirement (0x585E32), 0x6DBE97 and
  wheel_command 0x828AD3. The flashback return 0x63E7C0 restores the vehicle state from the entry.
- The port does the same: `Standings::retire` runs on the driver's `removal_requested()`, that is
  when the retiring car has stopped, and the car keeps its distance from then on.

### 1.3 Lap length [O]

- race_distance 0x4022A0 = entry vf +0x48 × `route+0x70`, or 0 when there is no tracker record.
  - The route is `[[P+0x14]+0x80]`: the tracker record (0x90D820) holds at +0x80 its first route.
    That route comes from 0x912570, or from 0x912670(vehicle+0x2E54).
- progress_route_finalize 0x912E70 sets route +0x70:
  - on a circuit (track +0x44 set): the track's total_distance (track +0x48, from
    `progress_track.xml`, parsed by 0x909EF0);
  - on an open route: the signed progress distance from the start split (type 2) to the finish split
    (type 3), measured by 0x9094F0. It is 0 when the two splits lie on different routes.
- 0x915DE0 sets route +0x19 to 1 unless `direction="reverse"`. The byte is therefore a **forward**
  flag, as docs/TOUGE.md says. docs/RESET_AND_RESPAWN_RESEARCH.md called it the reversed byte; that
  name is corrected there.

### 1.4 Port comparison (`ai_pacing.rs`)

These parts match:
- The places are 0-based. All cars are sorted by race distance, larger first, with no forced-last
  rule (`Field::tick`).
- Retired cars keep a frozen distance, because `racing` is false (`drive_tick.rs`), and still rank
  by it. [I] This is consistent with the original for every non-finished status.
- The backward target `n − rand − 1` uses n = all cars (`Field::conveyor`).
- On a circuit the lap length is the progress total_distance (`Field::with_progress`,
  `Metric::new`).

The differences (row 357):
1. **Class place.** The conveyor reads the place within the car's class; the port passes the
   overall place.
   - Change: when `Field::classes` is non-empty, number the places within each class
     (`classes[car].clamp(0, 5)`) in the same distance order, and pass those numbers to `conveyor`.
   - Only partly classed fields change. [I] Unclassed fields keep the overall place, and fully
     classed fields run no conveyor (`fully_classed`).
   - Whether `events` reads the same slot was not checked.
2. **Finished cars.** The original ranks finished cars first, by finish time; the port ranks them
   by their frozen distance.
   - Change: carry each car's finish state and finish time into `Car`, and sort finished cars ahead
     of the rest by finish time.
3. **Open-route lap length.** `Metric::new` returns `None` off circuits, so open routes keep the
   AI-line length (`Field::new`). In the original, race_distance on an open route is in progress
   metres, and its length is the distance from the start split to the finish split.
   - Change: extend `Metric::new` to open routes, with `total` = finish-split distance minus
     start-split distance (signed by the forward flag) and knots from the start gate. Then let
     `with_progress` take `length` from it.
   - Today the conveyor sleep thresholds and event distances on open routes are in AI-line metres.

**Ported (row 357, [F1536](../log/F1536.md)).** `ai_pacing::race_order` ranks
finished cars first by finish time, then the rest by distance. `class_places` numbers the places
within each class for the conveyor, and event selection keeps the overall place (vf +8, 0x406CF0).
`Car::finish` carries the standings' finish time. `Metric::new` maps point-to-point runs from the
start gate (distance 0) to the finish gate with no wrap, so `with_progress` takes the run's progress
length.

## 2. Virtual_Performance and the reduced-mechanics cars (row 266, Q6)

### 2.1 0x9C7E30 resets a record; it computes nothing from VP [O]

- It takes the record in ECX and does the following:
  - copies the base performance (+4) into the active performance (+0);
  - sets +0x24 distance = −1, +0x18 = FLT_MAX and the mode +0x0C = 1;
  - clears +0x20, +0x30..+0x3C, the lateral +0x40, the speed +0x44, +0x48 and the byte +0x4C.
- Record array:
  - It starts at R+0x10, where R = mgr+0x4B0 and mgr = `[ctx+0x10]+0x218C`. The stride is 0x50.
    So "slot +0x4C0" is R+0x10+4, the base performance of the first record.
  - +8 is the car adapter (car+0x24). +0x14 is the class index.
  - The mode +0x0C is 0 for the local human, 1 for full physics, 2 for on the rail, and 3 for
    retired or finished (set by 0xA00A40 from car +0x2E68/+0x2E64 == 3).
- 0x7F7480 binds the record to the car: R and the index go to car+0x2C90 +0x14/+0x1AC.

### 2.2 Callers [O]

- Race setup 0x5F8940 calls 0xA00960 at 0x5F91E6. For each car, 0xA00960 does the following:
  - sets +4 = 0.01·VP[i] + 0.99·x. VP[i] comes from 0x405C30 (the `ai_driver` field, 1.0 by
    default). x = vfunc +0x1C(−1) on `[ctx+0x22DC]+0x38`: **the race's AI difficulty** [V]. The
    object belongs to the "AI Manager" and has the vtable 0xCB0248. Its getter 0x4073A0(driver)
    returns the driver's own difficulty (tree +0x18 keyed by the driver id, value +0x1C) and the
    race's (+0x24) for an unknown id such as −1; the setter 0x4073F0 writes both. The parameter
    mapping 0x793310 asks an object through the same slot for its difficulty.
  - calls 0x9C7E30;
  - sets the human's mode to 0;
  - sets adapter +0x24A = 0 and +0x24B = 1.
- 0xA00D00 calls it with x = −1 and no array: a reset only.
- The load callback 0x5F68E0 calls it at 0x5F6B13: it resets every record, then sets +0x14.

### 2.3 Per frame: a physics LOD for large fields [O]

- 0x5E7D70 calls the LOD manager 0x9E6A90 at 0x5E7EA4. It runs these steps in order:
  1. locate 0x9C78D0;
  2. the rail step 0x9C70E0;
  3. the rubber band 0x9C89F0;
  4. place 0x9C7F40;
  5. promote or demote through 0x9C9020.
- It runs when R+0xE44 = 1 and R+0xE45 = 0. [I] `[ctrl+0xC4]+0xE44`, seen in
  docs/FIRST_CORNER_LIVE.md, is this enable byte.
- Budget R+0xE4C, set by 0x99B150: 9 full-physics cars when the field has more than 12 cars and
  owner +0x80 ≠ 3, otherwise 40. The human counts toward the budget.
- It swaps a full car and a reduced car when their distances differ by more than 2 m.
- It writes adapter +0x24A = (mode == 2) and +0x24B = 1. These are the two adapter bytes that
  docs/FIRST_CORNER_LIVE.md left unexplained.
- Rail step 0x9C70E0, for mode-2 records only. It is the only reader of the active performance +0.
  - Target speed = lerp(slow byte, full byte, perf) × the class scale R+0xD3C[class] (helper
    0x99B1C0).
  - Acceleration = lerp(table B, table A, perf)[speed byte] × adapter+0x1888 × dt.
- Rubber band 0x9C89F0 rewrites +0 every frame:
  - perf = base ∓ 0.3·g − 0.2·adapter[+0xCDFC], with
    g = clamp((distance beyond the end of the full-physics bubble − 50)·0.005, −1, 1).
  - The result is not clamped.
  - [I] Which sign applies ahead of the bubble and which behind it, and that +0xCDFC is damage,
    are interpretations.

### 2.4 Port

- **No AI-driving formula is missing.** In a field of 12 cars or fewer, VP has no effect on pacing.
- In a larger field, the original drives only the human and 8 AI cars with full physics. The rest
  run on a rail whose pace is blended from VP and rubber-banded by distance.
- The port runs every car with full physics and has no reduced-mechanics or physics-LOD code.
  Row 359 tracks this.
- AI_MISTAKES_PACING_RESEARCH §4.4 is corrected: VP drives the rail pace of far cars in fields of
  more than 12 cars.

## 3. Where a damaged or retiring car goes (row 266, Q8) [O unless marked]

### 3.1 race_damaged 0x799FB0

- It calls 0x797F00 to choose the reference line:
  - it measures both view gates' limit lines (type 3 and type 4, distances from 0x796B30) and takes
    the nearer;
  - with no gate, it takes a random side.
- It writes req+0x40 = line+0x10 (the reference line id) and req+0x98 = ±(view+0x110 + 0.5).
- 0x7878F0 then moves the planned offset toward req+0x98 relative to that line. When the line id
  changes it re-projects (§4.4).
- The port's `limit_side` matches, except that it has no random fallback. [I] Both gates always
  exist in the port.

### 3.2 The retire branch 0x79A090 uses its own rule, 0x798090

It picks the side by the first rule that applies:
1. If the alongside test fired (entry 0 of the test table `[this+0x30]+4`, 0x795C00; +8 fired,
   +0x14 and +0x18 the ids of the cars on the left and on the right):
   - with a car on both sides nothing is chosen (the function returns 0), the drive sets no limit
     line and asks again on the next tick;
   - otherwise side = (+0x14 == 0), the side without a car.
2. Else, if the view holds a next retire line (view+0x78, distance +0x80): side = (its byte
   +0x18 == 0). §3.3 describes the object.
3. Else, if speed +0xD0 ≥ 30 m/s (0xE4D110) and |req+0x88| ≥ 0.05 (0xE4D10C): side = (req+0x88 > 0),
   the sign of the heading error.
4. Else, if both gates exist: the nearer limit, type 3 against type 4.
5. Else: a random side.

- A true side takes the type-3 line (through 0x793790) with offset +(halfW + 0.5). A false side
  takes type 4 with −(halfW + 0.5).
- Then req+0x40 = line+0x10 and req+0x98 = that offset.

Port: `drive_failure`, `Behaviour::RetireFailure`, uses `limit_side` (rule 4 only). Row 358 holds
the change:
- add a `retire_side` with rules 3 to 4;
- rules 1 and 2 apply only once the port has those zone and link objects;
- an unbuilt draft is in `local/ai-rules-re/row358-retire-side.patch` in the main checkout.

Not settled: which tick's req+0x88 the rule reads.

**Ported (row 358, [F1536](../log/F1536.md)).** `retire_left` applies rules 3 and 4
for the retire failure branch, with the original's heading error taken as the port's negated
(AI_DRIVER_PORT.md). It reads the last update's heading error. Rules 1 and 2 and the choice's
timing followed with §3.3.

### 3.3 The retire line and the drive 0x79A090 [V]

The object of rule 2 is a `retire_line` of `ai_track.xml`:
- Loader 0x79BEE0, record parser 0x785180: +0x10 id, +0x14 gate id, +0x18 = 1 when `side` is
  `right` (0xCB94C0) and 0 otherwise, +0x20 position.
- 0x7923F0 walks the view's link window from the car's own link and takes the first link whose
  to-gate has a retire line (gate holder +0x6C). The distance at view+0x80 is what is left of the
  car's link plus the whole links after it, at the planned offset, as for the brake lines.
- Rule 2 therefore gives a `left` line type 3 and a `right` line type 4: **type 3 is the left
  limit**.

The shipped data has 446 retire lines on 74 of 102 tracks (224 left, 222 right). Every point lies on
its gate's own line, beyond the limit on its side: median 10.2 m, at most 47.8 m.

**When the side is chosen.** 0x78DEA0 looks up the reference line the car follows (view+0xA0) in the
track's table. 0x79A090 calls 0x798090 only while that is still a racing line. As soon as the limit
line of req+0x40 has become the reference, the choice is not repeated: one choice per activation,
which clears it (0x77D570). The offset ±(halfW + 0.5) persists and is relative to the limit line, so
the car follows the limit.

**The drive**, every update:
1. req+0x84 = rtRetirementSpeed. It sets no brake-to-speed flag (+0xA4), no steering hold and no
   merge rate of its own, so the common setup's tgOffsetMergeFactor stays.
2. With a retire line in view:
   - above 5 m/s (0xE4D120): req+0x3A = 1 and req+0x3C = the distance to the line's gate;
   - slower than rtRetirementSpeed + 2 m/s and 25 to 30 m before the gate (0xE4D118, 0xE4D11C):
     take the record's position as the retire point (+0x50) and set +0x60;
   - faster than rtRetirementSpeed + 2 m/s: clear +0x60.
3. While +0x60 is set, also after the line has left the view:
   - the PID holder [ctx+8]+0x50 = 0, so 0x7892E0 returns at once, and req+0x60 = the point: the car
     steers straight to it;
   - below rtStoppedSpeed (0.5 m/s): the stop latch +0x40 = 1 and the removal request
     (req+0x38, +0x39);
   - with the latch: force brake (req+0xA5);
   - without it: req+0x3C = the horizontal distance from the car's front to the point, and within
     2 m (0xE4D114) the latch is set.

The brake 0x788A90 answers req+0x3A: full brake when `2 · D_brake(grip, v → 0) > req+0x3C`.

On a track without retire lines nothing here stops the car. It goes on along the limit at the
retirement speed with score 10 until another test (terminal damage, stuck) retires it.

**Ported ([F1697](../log/F1697.md)).** `next_retire_line`, `drive_retire` and `drive_to_retire_point`
replace the port's authored stop at the track limit and its choice every second.

## 4. Drift AI (row 264)

### 4.1 Next-corner curvature and side: 0x792580 writes view+0x84 [O]

- If view+0x74 (the next brake line, from 0x7923F0) is null, the value is 0.
- Otherwise it starts from link L0 in the window at view+0x18: the link whose to-gate (+0x10)
  holder record (+0x68) is view+0x74.
- From L0 it sums **whole** link lengths, each `link+0x18 + view+0xE0·link+0x1C` (the link length at
  the planned offset), until the sum reaches 20.0 (0xCAFBD8) or the window ends.
- a = the direction (+0x20) of L0's from-gate (+0xC). b = the direction of the last summed link's
  to-gate (+0x10).
- κ = acos(clamp(a·b)) / sum. The value is −κ when (−a.z, 0, a.x)·b > 0, else +κ.
- Consumer 0x77D5A0 (drift state 1):
  - req+0x98 = −drift_position when view+0x84 < 0, else +drift_position;
  - merge req+0x9C = vcfg+0x450; req+0xC9 = 0; all grips = vcfg+0x4C8.
- Port: `drive_drift` state 1 measures the heading change over a continuous 20 m from its own
  estimate (`NEXT_CORNER_DISTANCE`).
- Change (row 356 a):
  - start at L0's from-gate, one link before the brake line;
  - sum whole links at the planned offset until the sum is at least 20 m;
  - take κ from the two gate directions;
  - with no brake line, set κ = 0, which gives +drift_position.
  - This needs the link and gate data (`gate_index`/`segment`, the ai::Track gate directions).
- 0x792580 is renamed next_corner_curvature in symbols.tsv; `NEXT_CORNER_DISTANCE` is only its
  constant.
- Ported (row 356 a): `Line::next_corner_curvature` over the track view's 32-link window. A brake
  line outside the window gives 0. The link length at the offset is the exact length between the
  two offset points [I: link+0x1C taken as its derivative].
- The null case (row 367) [O]: next_brake_line 0x7923F0 clears +0x74/+0x78, then walks the window
  links from the current index view+0x18 to the count view+0xC (the 0x7A4990 ring) and asks
  ClassBrakeLines 0x78E820 for each link's line. +0x74 is the first non-null answer; with none it
  stays null. 0x78E820 returns null unless the class's data for the line passes its validity
  vfunc, so a line the class does not brake for is never the next line. The window slides through
  link_neighbour 0x793DF0, which has no successor at an open route's end
  (AI_AVOID_RECOVERY_RESEARCH.md §3.4.1), so the search never wraps from the finish to the start
  of a point-to-point layout and never looks past the window's 32 links. With +0x74 null,
  corner_speed_ratio 0x792C80 returns early (the request keeps the reset record: no brake line)
  and 0x792580 gives 0.
- Ported (row 367): `next_brake_line(line, brake_lines, segment, arc)` returns `None` when no
  line with valid class data is a to-gate of the car's window (`Line::window_ahead`: from the car's
  own link to the window's end, stopping at an open line's end). The speed path then writes no
  brake line (no target, no braking, no drift record, mistake key -1) and the drift path takes
  curvature 0 (+drift_position). The port's former fallback to the nearest invalid line is gone,
  as 0x78E820 never returns one.

### 4.2 The test reads the previous tick's request [O]: the port matches

- 0x78CB30 reads the request through test context +0x3C, which 0x79CAA0 sets to driver+0x2CE0.
- The tick order:
  - the tests runner 0x792ED0 runs before arbitration 0x79A400;
  - the request is reset in set-up 0x7978D0 (0x783490);
  - the brake line is written in 0x792C80.
- The test therefore sees the previous tick's request.
- `drift_request_line` and `DriftState.line` already do this, so the AUTHORED mark is removed.

### 4.3 State-2 brake gate [O]: the port matches

- 0x783A10 state 2 sets req+0xC8 = 1.
- When `*(*(ctx+0x3C)+4) <= 0`, it sets the rear grips +0xB8/+0xBC to vcfg+0x400 (driftMinGrip)
  and the front grips +0xC0/+0xC4 to vcfg+0x4B4 (driftInitiateGrip).
- Here ctx+0x3C is the **published control packet** (from [updater+8] at 0x79F060/0x79F06B).
  0x794310 (ai_controls) slews it (0x779F70), sets +0x24 = 3 and clamps it (0x7FC030). Its +4 is
  therefore the previous tick's published brake.
- The port's gate reads `self.brake` in `drive_drift`, which runs before this tick's slew, so it
  matches. DISCIPLINES.md now names the control packet instead of "the driver's this+4".

### 4.4 Line change: offset re-projection [O]

- 0x7878F0 (planned_offset_update) acts when view+0xA0 differs from req+0x40, the line that 0x794870
  chose:
  - it keeps the old line in +0x100 and the old offset in +0x140;
  - it sets the new +0xE0 = dot(P_old − B_new, lat_new). P_old is the old planned point (+0xD0) at
    the look-ahead link. B_new and lat_new are the new line's base point and lateral there;
  - it applies no slew on that tick.
- Afterwards, +0x140 decays toward 0 at dt·req+0x9C, and +0x130 tracks the old line. [I] This is a
  fading point; its reader was not traced.
- The car-link offset +0x1A0 (0x788030) is **not** re-projected. 0x798E90 sets +0x160 = req+0x40,
  and req+0x98 is not shifted.
- The port (the racing-line switch in `update`) shifts `offset`, `offset_here` and `desired_offset`
  by the lines' lateral gap at the car.
- Change (row 356 b): re-project only `offset`, at the look-ahead point, and leave `offset_here` and
  `desired_offset`. The old-line fade waits until its reader is found (row 264).
- The flag param_4+0x1C of 0x794870 is unidentified.
- Ported (row 356 b): `reprojected_offset` projects the old planned point at the look-ahead onto
  the new line, near the new line's look-ahead segment (a hint at the car's segment can miss a
  look-ahead point beyond `Line::project`'s search window); the car-link and desired offsets stay.
  The no-slew tick and the fade are not ported.

### 4.5 Random numbers [O]

- Both draws in the tests (0x78FE90, at 0x79001B and 0x7900C9) call `float` 0xA683B0 on
  ecx = [edi+0x38].
- Test context +0x38 = *(mgr+4): the per-driver MT19937 at driver+8.
- ai_driver_ctor 0x79EA20 seeds it at 0x79EA45 with QPC × 10000.
- Seeding is series_Mt 0xA68440: mt[0] = seed|1, then mt[i] = mt[i−1]·69069. A draw is
  lo + genrand·2^-32·(hi − lo).
- The start draws (docs/START_FORMATION.md) use the same generator.
- Port: the driver's LCG `uniform`, seeded by `mix_seed`.
- Change (row 356 c): give each driver a `series::Mt`, shared with the start draws, and draw with
  `float(lo, hi)`. The seed stays authored, because the original's is clock-based (owner decision of
  2026-12-12).
- Ported (row 356 c): `AiDriver` draws from a `series::Mt` (`Mt::float`, 0xA683B0) seeded with
  `mix_seed(seed)`. The race start's end speed, merge and lane draws call `float(lo, hi)` directly.
  Which other port draws match the original's call arguments was not checked.
- The choreographer's RNG (row 366) [O]: the choreographer ctor 0x407C90 reads the clock
  (timer_now 0xA6BBF0) and builds its own RNG object at this+0x20 through rng_ctor_seeded
  0x7785E0, which seeds the MT at object+4 with series_Mt 0xA68440 and sets vtable 0xD0BD54
  (0x7785C0 is the same ctor with the fixed seed 0x12345678 and no direct callers). The conveyor
  ctor 0x403FA0 keeps the pointer at +8. Every choreographer draw goes through that object: the
  integer draw 0x778610 (twin 0x778640, `lo + genrand % (hi − lo + 1)`) for the conveyor
  (0x403F2B, 0x403F43), blow_tyre (0x404287) and the events (0x405B34, also 0x40654D, 0x40799E,
  0x4079BB), and float 0xA683B0 for the sleep distance (0x402815) and the event and trigger draws
  (0x4020F7, 0x4021F8, 0x402AE8, 0x405388, 0x4053FB, 0x40569D, 0x405846, 0x405AFC, 0x4065D7). It
  is not the game's global instance.
- Ported (row 366): `ai_pacing::Field` draws from `series::Mt` (the 0xA68440 seeder) with the new
  `Mt::int` (0x778610); the reference-init copy `ai_pacing::Mt` is gone. The seed stays the
  caller's (the original's is clock-based, owner decision of 2026-12-12).

### 4.6 A drift car wedged against a wall (Q9)

- 0x783A10 and its state functions contain no wall or recovery logic [O].
- Whether the original frees a wedged drift car through another behaviour still needs a capture
  (AI_AVOID_RECOVERY_RESEARCH Q9).

## 5. What is left

- Row 264: the reader of the old-line fade (+0x130/+0x140); the flag param_4+0x1C of 0x794870; Q9
  (capture).
- New rows:
  - 356: drift port changes a, b and c (ported);
  - 357: choreographer place changes 1, 2 and 3 (ported);
  - 358: retire side 0x798090 (ported; rules 1 and 2 with row 266, §3.3);
  - 359: reduced-mechanics physics LOD.
