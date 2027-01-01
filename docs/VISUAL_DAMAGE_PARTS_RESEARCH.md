# Visual damage: loose parts, broken glass and smashed lights

15 October 2026 (F307). Static research on how the purchased Lacetti package describes detachable
parts, glass and lights, and how the original game drives them, plus the presentation-only port
in `crates/grid-app/src/damage_parts.rs`.

Markers:

- **[V]** verified against the purchased files or by a run;
- **[D]** read from decompiled or disassembled original code (static, not executed);
- **[I]** interpretation or inference.

Evidence (private, untracked): `local/visual-damage/` in the main checkout. It holds:

- PSSG/NED dumps (`lac_highLOD.tree.txt`, `lac-ned.txt`);
- Ghidra 12.1.4 output under `ghidra/` (`loader`, `consumers`, `producers`, `callback`, `callers`,
  `glassinit3`, `cracked`, `disp-*.tsv`, `refs-window`);
- run logs and renders.

Analysis image: `local/compatibility/grid-unpacked.exe`, SHA-256 `aac46a64…4514` (hash-checked by the
runner). The shared Ghidra project was locked by another session part of the time, so later probes
ran on a private read-only copy of it.

## 1. Car package

### Model: one rigid joint per part [V]

`cars/lac/lac_highLOD.pssg` is a matrix-palette model. Bundle `LOD0_` has 67 joints (`x0_*`), each
with rigid draws (every vertex skinned to its joint). The damage-relevant joints are:

- body panels: `bonnet`, `boot`, `door_fl`, `door_fr`, `wing_fl`, `wing_fr`, `spoiler_b`;
- bumpers: `bumper_fl`, `bumper_fm`, `bumper_fr`, `bumper_bl`, `bumper_bm`, `bumper_br`;
- small parts: `wing_mirror_l`, `wing_mirror_r`, `exhaust_bl`, `wiper_fl`, `wiper_fr`, `aerial_fl`,
  `under_f`, `under_b`;
- glass: `window_f`, `window_fl`, `window_fr`, `window_b`, `window_bl`, `window_br`;
- lights: `light_pod_fl/fr`, `light_glass_fl/fr`, `light_pod_bl/br`, `light_brake_pod_bl/br`,
  `light_brake_glass_bl/br`, `light_rev_pod_bl/br`.

There are no separate damaged meshes and no hinge or attachment nodes in the PSSG. The Lacetti has no
rear doors, rear wings, canopies or `exhaust`/`exhaust_b`/`exhaust_br`.

`lac_anim_dummies.pssg` only holds driver/cockpit dummies (steering, pedals, hands).

### Damage textures [V presence, I use]

- `car_light_glass.fx` and `carglass.fx` declare a `TDiffuseCrackMap` sampler.
- The shader pack's glass pixel shaders also declare a `_Cracked` float, and the windscreen shaders a
  `crackAndScale` vector.
- The package ships `lac_glass_dm.tga` (livery packages, 1024×512) and `lac_lights_dm.tga`
  (`lac_gen_high.pssg`). These are the crack ("damage map") textures [I].
- The scratch map `lac_main_sc.tga` belongs to the paint shader's `TScratchMap`. It is driven by the
  FEMS `m_scratchMap*` values and is not handled here.

### `lac.ppts`: window shatter points [V format, I purpose]

The file layout:

- a little-endian u32 count;
- 40-byte entries: a 32-byte name, a u32 point count and a u32 offset;
- the points: six f32 each, a model-space position and an outward unit normal.

The Lacetti has 8 entries with 12–30 points each:

- `x0_window_f_0`, `x0_window_fl_0`, `x0_window_b_0`;
- `x0_window_bl_0` and `_1`;
- `x0_window_br_0` and `_1`;
- `x0_window_fr_0`.

The points lie on the window glass. They are read as glass-particle emitters [I].

### `lac.ned` DAMAGE sections [V]

The loader is `0x9EFB30` [D]. It zero-fills the 0x2720-byte description, then stores each present
attribute at a fixed offset. Flags are "value > 0.5".

**PARTS.** Lacetti values, with the description offset of each level:

| Part group | Swing level (offset) | Detach level (offset) | Flags |
| --- | --- | --- | --- |
| bonnet | 3.0 (+1C40) | 3.5 (+1C38) | swings 1, detaches 1 |
| boot | 2.5 (+1C58) | 3.0 (+1C5C) | swings 1 |
| front doors | 5.0 (+1C68) | 12 (+1C6C) | swing 1 |
| rear doors | 4.0 | 6.0 | swing 0 |
| front wings | 4.0 (+1C48) | 4.2 (+1C4C) | swing 1, detach 1 |
| rear wings | 3.0 | 5.0 | both 0 |
| wing mirrors | 3.0 (+1C80) | 5.0 (+1C84) | swing 1, detach 1 |
| front bumper sides | 2.0 (+1C8C) | 2.5 (+1C94) | swing 1, detach 1 |
| rear bumper sides | 2.5 (+1C90) | 2.5 (+1C98) | swing 1, detach 1 |
| exhaust | 5.0 (+1C78) | 6.0 (+1C7C) | swing 1, detach 1 |
| spoiler | — | 3.0 (+1C88) | detaches 1 |

Other PARTS values:

- whole bumpers: front detach 2.8 (+1C9C), rear detach 2.5 (+1CA0);
- `m_wheel_detach_level` 6 (+1C3C; the loader first seeds it with 2 × bonnet detach level);
- `m_overall_speed_required_scalar` 4 (+1C44, default 4);
- `m_boot_max_angle` 40, which the loader clamps to 5 (+1C60) [D];
- `m_smashLightCluster` 0.1 (+1C00, default 0.1);
- `m_disableLooseParts` 0 (+1C24);
- `m_wing_mirror_move_with_door` 1;
- `m_heirarchy_spoiler` 1.

**WINDOW.**

- `crackCosTheta` 0.999903 (+1BF8; about 0.8°), default cos 1°.
- `smashCosTheta` 0.999391 (+1BFC; 2°), default cos 2°.
- Per-window flags `frontWindow` … `rearWindow` are all 0. The window setup copies the description
  words +1C0C…+1C20 into each window record; non-zero means crack only [D]. Which name feeds which word
  is [I]; all are zero for the Lacetti.

**SIDE.** `strong_point_front` 0.384609 (+1BEC) and `strong_point_rear` −1.21562 (+1BF0).

The car body holds this description at car +D240. Car +EE2C/+EE30 are therefore these strong points,
car +ED70 is the description's `m_cs_left_x` and car +ED94 its `m_cs_roof_y`
([CAR_COLLISION.md](CAR_COLLISION.md)). Both are replaced by the collision mesh maxima: X 0.913279,
Y 1.420987 [V via the existing reader].

## 2. How the original drives parts

### Parts object and its event feed [D]

Constructor `0x9D7860` builds the parts object:

- 40 part records of 0x2E0 bytes at +8F0. The part id is at record +24C and the state at +58.
- 17 per-tick zone accumulators at +7F0…+830, with running totals at +834…+874.
- The description pointer at +878 (= car + D240) and the car at +884.

It then registers callback `0x9A7670` with itself as user in the car's notification slots
+37098/+370C4. These are the same eleven slots the ported body handler fills
([BODY_IMPACT_HANDLER.md](BODY_IMPACT_HANDLER.md)).

Callback `0x9A7670`, from aligned instructions [D]:

- It returns unless car bytes +B13 and +B14 are both non-zero.
- Otherwise it calls `0x98B430` with `this` = user, point = argument 4, normal = argument 5 and
  impact = argument 7. That is the notification packet's point, side-signed normal and solved
  contact +3C impact.
- `0x98B430` ends with `ret 0x10`. The timestep argument 8 is passed but unused.

### Zone classifier `0x98B430` [D]

The contact point and normal go into the car frame:

- local point = pose⁻¹·point − car +1630; local normal = pose⁻¹·normal. The pose is the physical
  body pose.
- The *roof* zone gains −nᵧ·m only when all three hold:
  - local y > `m_cs_roof_y` − 0.4;
  - nᵧ < −0.7071;
  - the pose's row 1 Y is below zero. This is component 1 of row 1 (`0x4B1A70`), i.e. the car is
    inverted.
- Lateral cell:
  - left (+X) if x > 0.5 × half-width;
  - right if x < −0.5 × half-width;
  - otherwise centre.
- Longitudinal cell: front if z > `strong_point_front`, rear if z < `strong_point_rear`, otherwise
  middle.

Accumulation per cell (m = impact; wheels in RL, RR, FL, FR order):

| Cell | Zones |
| --- | --- |
| rear, all | rear bumper, boot, exhaust += m |
| rear right | + rear-right corner, rear-right wing; RL += 0.2m, RR += m |
| rear centre | RL, RR += m |
| rear left | + rear-left wing, rear-left corner; RL += m, RR += 0.2m |
| middle right | only if nₓ > 0: right side += abs(nₓ·m); RR, FR += 0.5m |
| middle left | left side += abs(nₓ·m) if nₓ < 0; RL, FL += 0.5m always |
| middle centre | nothing |
| front right | front-right corner += m; FL += 0.2m, FR += m; bonnet += −n_z·m if n_z < 0 |
| front centre | bonnet += −n_z·m if n_z < 0; FL, FR += m |
| front left | front-left corner += m; FL += m, FR += 0.2m; bonnet as above |

### Decisions `0x9EC9B0` [D]

**Per tick.**

1. Totals += zones.
2. If `m_disableLooseParts` is set, clear the zones and stop.
3. Compute S = `FUN_00a69370()` × scalar. `0xA69370` reads car+DB0 → +8 → +3F0, the physical mass
   (1140 for the Lacetti), so S = mass × 4.
4. Apply the rules below, then clear the zones.

Part ids come from the name table at `0xE4EF20`: 10 bonnet, 11 boot, 12–17 bumper bl/br/bm/fl/fr/fm,
22–25 doors bl/br/fl/fr, 31/34/101/102 exhausts, 84–87 wings bl/br/fl/fr, 88/89 mirrors l/r, 96–100
canopies, 78–83 windows, 107–166 lights.

The setter is `0x9DC270`. State 2 = loose (swinging), 4 = detached, 0 = attached.

| Part | Rule |
| --- | --- |
| bonnet (10) | loose when bonnet zone > swing × S and `m_bonnet_swings` |
| boot (11) | loose when boot zone > swing × S and boot total > 2.5 × swing × S |
| exhausts | detach above detach × S; else loose above swing × S, also requiring car +1554 = 0 |
| front doors (24/25) | loose when level × S < scalar × side zone (i.e. zone > level × mass), or when a roof zone above 0.25 × S occurs with `m_front_doors_swing` |
| rear doors (22/23) | loose when side zone > level × S |
| wings (84–87) | detach when the corner zone > detach × S; else loose when the zone > swing level × mass |
| mirrors (88/89) | detach when the front corner zone > detach × S |
| whole front bumper | the two front corner zones together > front bumper detach × S (and `bumper_fm` exists) detaches 15, 16 and 17 |
| front bumper corners | while `bumper_fm` is attached: detach above side detach × S, else loose above side swing level × mass |
| whole rear bumper | rear zone > rear bumper detach × S detaches 12, 13 and 14; else above 0.6 × that, `bumper_bm` goes loose while a rear corner is still attached |
| rear bumper corners | as the front corners, gated on `bumper_bm` |
| wheels | zone > wheel detach × S sets the car flags +22E4…+22E7 |
| canopies (96 fl, 97 fr, 98 bl, 99 br, 100 b) | detach when the zone > level × S and its total > 2.4 × level × S, with a level per part (+1CC8..+1CD8, `m_canopy_fl` …; default 36, the front two at least 3); else loose above swing level × S (+1CC0 front, +1CC4 rear, default 9999). The front two use the bonnet's zone, the others the boot's; no flag gates them |

Only the loader reads the bonnet detach level and flag (displacement search over the whole program):
the bonnet never detaches through this path [D]. Correction (F339): the spoiler detach level (+1C88) is also read
only by the loader, and no rule sets the spoiler ids 0x45/0x46, so the rear spoiler never detaches in
single player. 9AE8F0/9E2AD0/9AEC60 were displacement collisions (other objects' +1C8C). A smashed
windscreen (car +C8A0, set by 9D12B0) detaches the wipers 0x5C and 0x5F in 9FF4F0; the port decides it in
the simulation (`Runtime::windscreen_smashed`). A car's single `wiper_f` has no part id and stays. The wheel detach flags +22E4, which do change driving, are
ported in the simulation since F346 (WHEEL_DETACHMENT.md).
`m_canopies_can_detach_in_terminal` (+1CDC) is written by the loader and by 9C9020 and read nowhere [D].
Details: [MECHANICAL_DAMAGE.md](MECHANICAL_DAMAGE.md) section 5.

### State changes [D partial, I]

`0x9DC270` handles the state change:

- It stores per-LOD joint matrices.
- Detached parts get their own record with a physical body pointer at record +64, so they become
  separate simulated objects [I].
- Setting state 2 on a detached part re-attaches it and swings it again. 9EC9B0 normally avoids this
  with explicit "not detached" checks.

The body and hinge of a loose part are described in the next section.

### Loose parts as hinged bodies `0x9DC270` → `0x9DB0E0` → `0x9AA960` [D]

Static reading of the master project; not compared with the running game. A loose part is a body of
its own on a world joint to the car, the joint class ported in `grid_world::joint`
([JOINTS_RESEARCH.md](JOINTS_RESEARCH.md)).

**Body** (9DB0E0, 9D9F80). The same rounded box as a detached part's, with another density:

- 0.6 for the bonnet, the bumper corners, the wings, the canopies and a front door whose hinge is
  tilted (|axis.y| < 0.8).
- 60 for the other doors, the boot, `bumper_bm`, the exhausts and the mirrors.
- None of them collides with anything while it hangs. 9A87B0 clears its shape descriptor's word +0x84
  for a loose part, which A72CF0 passes on as descriptor byte +0x69 and ABC7D0 stores in shape byte
  +0x15 (0: no pair). What keeps some of them above the road is the next paragraph.
- The mass cap (car +15A0 × 0.015), damping and air resistance are the detached part's. The body
  starts with the car's velocity at its place and the car's angular velocity.
- A loose `bumper_bm` is sphericalised by 0.8 with half its width as the radius.
- **The boot is counterweighted** (`m_boot_is_counterweighted`, +1C31, read by 9EFB30; 1 for all 44 cars [V]). While it
  hangs (part state not 4 or 5), 9D9F80 at 0x9DAA4F puts its mass centre at 0.05 of the way from its node, the
  hinge, to the middle of its bounds, gives it the inertia of the whole box about that point, and damps its turn by
  0.1 instead of 0.2. So neither gravity nor the wind, which acts at the mass centre, turns it much. The flag
  goes with `m_boot_counterweight_angle` (12, +1C64), which the loader reads; no other code that uses it was found.

**Joint** (9AA960). A = the part, B = the car, no linear travel. The part turns about the x axis of
the joint frame, which is the node's x axis turned by a5 about `axis`. The plane limit is half the
range, taken about the middle of the range; the twist limit is 0.001. The range counts the car's turn
against the part, so a door's [0, 1] opens outward.

| part | axis | a5 | range (rad) | follows dents |
| --- | --- | --- | --- | --- |
| bonnet | z | 0 | [−0.5, 0] or [0, 0.5], by the sign of its middle z in node space | no |
| boot | z | 0 | [−`m_boot_max_angle`, 0] | yes |
| front doors | x × d | acos(x·d) | left [0, 1], right [−1, 0]; 0.4 when tilted | x and z only |
| rear doors | z | π/2 | left [0, 1], right [−1, 0] | no |
| `bumper_br`, `bumper_fl` | z | π/2 | [0.12, 0.14] | yes |
| `bumper_bl`, `bumper_fr` | z | π/2 | [−0.14, −0.12] | yes |
| `bumper_bm` | (0, 0.707, 0.707) | π/2 | left end [0, 0.4], right end [−0.4, 0] | yes |
| `canopy_fl`, `canopy_fr` | z | 0 | [0, 0.05] | no |
| `canopy_bl`, `canopy_br`, `canopy_b` | z | 0 | [−0.05, 0] | no |
| wings | z | π/2 | left [−0.05, 0], right [0, 0.05] | front ones |
| exhausts | x | π/2 | [0, 0.66 × `m_exhaust_swing_multiple`] | yes, but not `exhaust` |

- d is the direction from the front door's node to `door_fl_fixed` / `door_fr_fixed`, upright
  without that node (904440, car model +0x300/+0x310). Only `787`, `fmj`, `lam`, `sal` and `spk`
  have it.
- The pivot is the node's origin. `bumper_bm` hangs from one end: 5 cm in from it, at mid height and
  the largest z.
- Some models have no hinge node of the part: the node is the model's origin, 1 to 3 m from a part of
  0.1 to 0.9 m (front wings of je4 and sal, rear doors of bos, rear wings of r10, exhausts of 390, ccx,
  c5r, gtr, esp and one of bmw). 9DB0E0 passes case 0 for them too, so the original hangs them on that
  arm. The port does not (AUTHORED): with a node further than three half diagonals of the part from its
  middle, the joint sits at the point of the part nearest the node (`Pivot::place`). Each of these
  parts, loose alone at race speed, stood up to 6.7 m beside its place or whirled round the car (the
  exhausts of 390: 31 m); whether the original shows the same is not recorded.
- Only a front door with an upright hinge breaks off: above car mass × 0.1, linear or angular. Every
  other joint has FLT_MAX.
- **Middle rear bumper**: it hangs from its left end when a rear corner is no longer attached, else
  the end is random; the corner at the other end detaches.
- **Every tick** (9A8490 → AEF750) the joint's place on the car follows the dents, as the last column
  says.

**Lines to the road** (9D7FE0, from 9ED8E0 for every part record of a car; [D] and [V] live). 9D9F80
gives some hanging parts lines in the part node's space, from the hinge to the free edge (record
+0x270, 0x20 bytes each, count +0x2D4, a speed at +0x2D0):

| part | made by | lines | speed (m/s) |
| --- | --- | --- | --- |
| `bumper_bm` | 9A9960 | the lower edge at mid depth, from the end it hangs on to the other | 10000 |
| bonnet | 9A9B00 | both sides at mid height, from the smallest to the largest z | 10000 |
| doors | 9A9DD0 | three at mid width (top, middle, bottom), from the largest to the smallest z | 1 |
| exhausts | 9A9780 | one at mid width, from the top at the largest z to the bottom at the smallest | 10000 |

- Each line is cast from its place on the part's present pose (A71F40 on layer 9 and the road query
  96B7F0, the nearer hit). The bonnet's count only while the part's y axis points down.
- Layer 9 meets layers 2, 3, 4, 0x18 and 0x1D to 0x1F (7B5200). 2, 3, 4, 0x1E and 0x1F are the props and barriers of
  the route, their pieces, lost wheels and debris (7B9390, 9A87B0, 9A8BB0), 0x18 is the boundary sheet (5BB0A0);
  0x1D is unknown. Not met: the cars, other hanging parts (0x12) and the road, which 96B7F0 asks.
- The query B15F20 asks every shape whose collision is on by its kind (table E51FD4). A box (B40F50), a cylinder (B46E20)
  and a sphere (B4ADA0) give the share at which the line enters them, without their shell, and **0 where it starts
  inside**: the part then lies in its rest pose. The sheet (B1EF70) and the road give the nearest triangle from either side.
- With a hit, the part's pose becomes the interpolation from its rest pose on the car (its attached
  matrix, moved by 9A8490's dents) to its present pose, at the smallest hit fraction of its lines: a
  quaternion slerp and a linear interpolation of the node's origin. Its angular velocity becomes the
  car's and its linear velocity the car's at the node's origin (A697C0). So the free edge ends on the
  road and nothing pushes or rubs: there is no contact, no bounce and no friction.
- If the part moves back towards its rest place faster than the speed in the table while the line's end
  is more than 0.3 m from it, 9D7FE0 returns 1 and the part detaches (9AB790 state 4). Only a door can.
- With a contact callback the hit is reported to the effects as an impact (point, normal, sliding speed
  times the part's mass): [GROUND_EFFECTS_RESEARCH](GROUND_EFFECTS_RESEARCH.md) §7. The impulse is
  also left in the part's body (+0x240, flag +0x40C), but the physics step of the same frame clears
  it before the sounds look, so a dragging part makes no impact sound
  ([AUDIO_RESEARCH](AUDIO_RESEARCH.md) §59.1).
- Live check (private capture of 24 December 2026, Lacetti at Long Beach, two runs with a hanging `bumper_bm`, two with
  a loose bonnet): between the end of one step and the start of the next the bumper is moved up by more
  than 1 mm in 61 and 66 % of the steps (median 1.3 and 1.5 mm); the bonnet in 1 % and the cars in none. The
  bumper turns about its hinge axis only: about 8.5 degrees each about y and z, 0.5 about x.

**Timer** (9FF4F0). A loose part comes off after more than 5 s in a row above a speed (car +0x1648):
32 m/s for `bumper_bm`, 5 m/s for a mirror. At or below that speed the time starts again. No other
part has a timer; the port gives one to the bonnet (AUTHORED, below). A loose part whose joint broke (joint +0x48) detaches. A part that detaches while
loose starts as debris (density 600) at the pose its loose body had.

Not explained: car +EE74 (door range 0.05), EDE9/EDEA (they negate the door axes). The port
uses the values these flags leave at zero.

**Port** (F1751): `grid_tools::loose_hinge` holds the table and builds the joint
descriptor; `PropWorld::add_parts` adds body and joint, turns a loose body into debris in place, moves
the joints with the dents (`follow_dents`) and carries hanging parts with a car that is put back on
the road (`carry_loose`). `loose_parts::Parts::step_loose` is the timer pass. The random end of the
middle bumper comes from the tick's zone bits, so a replay repeats it. grid-app draws a loose part at
its body, and replays record that frame.

- `PropWorld::rest_on_road` (F1801) is 9D7FE0, after each committed step and before the hinge and
  latch checks; `loose_hinge::Ground` holds the lines. It asks the road, the boundary sheet and the route's
  props (`Track::meets`) and the loose bodies (`PropWorld::solids`), F2202. It
  reports the contact to the effects only and leaves no impulse in the body: the port runs it after the
  step, where the original's sounds find none.
- AUTHORED (F1797, owner's decision of 24 December 2026): the headwind lifts a loose bonnet whose middle lies ahead of
  its hinge (`loose_hinge::faces_wind`, `PropWorld::lift_lids`), and it tears off after more than 5 s in a row above
  32 m/s. The original has only the body's own drag at the part's middle, 0.01 x mass x v^2 per axis, which presses a
  closed bonnet down.
- On the Lacetti every part stays within 0.03 rad of its range while the car accelerates and turns.
  The rear bumper corners reach 0.23 instead of 0.14 and sag 5 cm: their node lies on the car's
  centre line, 0.75 m from the part, and the solver's passes do not carry that lever fully. The
  original shows the same: 0.10 to 0.25 rad in the capture above.

- **A part at its stop.** In the original it lies about 0.01 rad past the stop and hardly moves [V]: the loose bonnet of
  the Lacetti, pressed shut by the wind at 32 to 47 m/s, two recordings of 24 December 2026, turns by 0.0002 rad a step
  (root mean square) and back 3 times a second, by 0.0012 rad. The port's bonnets and doors are as calm. Its boot
  trembled until F1979, because its mass sat in its middle; now
  `loose_panel::balance` places it as above. A loose boot of the original was never recorded.
  The hinge has no friction. One that took half of the lid's turning every tick (F1999) stopped the trembling near the
  closed stop but also the visible swing, which the owner wants to keep; no smaller one damped only the trembling
  (F2014).

**Latching again** [D] (F1738). 9FF4F0 adds the tick to each part record's
timer (+0x5C). For parts 0x16..0x19 (the four doors) in state 2 with a body it compares the
body's frame with its attached frame: when both the X·X and the Z·Z cosine are at least
0.99904823 (2.5°) and the timer is at least 3 s, it calls 9DC270(part, 0). The part is attached
again and its record is freed, so the rattle ends too. Only doors have this rule. A description
byte +0xEE74 switches it off (and gives 9DB0E0 0.05 instead of 1.0); no code that sets it was found [I].

Port: `loose_parts::Parts::step_loose` with `PropWorld::shut_doors`, on the door's real body
(F1751; F1738 had it in the display code, on the swing it drew). The part is attached
again for the damage rules too, so the next hit can loosen it. The port cannot take a body out
of the world, so the old one is pinned out of every contact (`PropWorld::latch`), and a door that comes loose
again gets a new body. A Flashback restores the door as it was.

### Parts that follow another part `0x9D6340` [D, static]

9D6340 builds the car view's part list and a list of (child, parent) part ids, and 9A4470 hangs each child's
scene node under its parent's. So a child has its parent's pose, swing and loss without a rule of its own.

- Fixed pairs: the front side windows on their doors; tyre, disc and caliper on their wheel; the exhaust emitters
  on their exhaust.
- `m_wing_mirror_move_with_door` (+1BA8, default 1): the mirrors on the front doors.
- Per car, a parent code: `m_heirarchy_spoiler`, `_spoiler2`, `_rear_window`, `_exhaust`, `_exhaust_b`, `_bl`, `_br`,
  `_bumper_fm` (all three front bumper pieces), the four `m_*_mudflap_parent` and the twelve
  `m_attach_light_pod_{fl,fr,bl,br}[_2,_3]` (pods and glasses of that cluster). Codes (table 0xE4FCF4): 0 none, 1 boot,
  2 bumper_fm, 3 bumper_bm, 4 bonnet, 5 spoiler_b, 6-10 canopy bl, br, fl, fr, b, 11-14 wing fl, fr, bl, br, 15-18 bumper
  fl, fr, bl, br, 19 engine, 20 door_fl, 21 door_fr. The older flags `m_*_with_boot` set code 1.
- `m_attach_wing_mirror_l` / `_r` (+1BDC / +1BE0) name a part whose loss detaches the mirror as a piece of its own
  (9DC270): the front door on most cars.

In the 44 shipped cars the light codes are used by 22 cars at the front and 14 at the rear, the spoiler moves with
the boot on 24 and the rear window with the boot or a canopy on 9.

Port: `loose_parts::Config::{parents, carrier, mirror_holders}`. The drawing takes the nearest changed part of the
chain (`damage_parts::present`), and a lamp on a lost part is out [I]. What hangs on a canopy goes with it.

The exhaust swing gate car +1554 is a mode of the car's owner: A0E880 and 9973D0 write it from 9F5940, which gives 0
for a car without the record at +6C and 1 or 2 with it [D]; [I] a car driven over the network. It is 0 in every race
of the port.

### Detached parts as bodies `0x9DC270` → `0x9DB0E0` → `0x9D9F80` → `0x9A87B0` [D] (F563)

Static reading of the master project's pseudocode (`grid_re.py decompile`, cached privately in
`local/re-cache/`); not compared with the running game.

- 9DC270(part, 4): unless the part record already has a body (+0x64), it calls 9DB0E0 with
  "loose" = (record state == 2), so 0 for a detached part. After 9DB0E0 it calls A69350(1), A6A290
  and A72A70 on the new body [I: activates it and adds it to the world]. Mirrors 0x58/0x59 are
  detached together with the part whose index sits at car +44C +1BDC / +1BE0 [I: the part carrying
  the mirror].
- 9DB0E0: for a detached part the density is 600 (for a loose part 60, or 0.6 for the hinged
  panels 10, 0xC, 0xD, 0xF, 0x10, 0x54..0x57, 0x60..0x62, 0x63, 0x64 and the doors 0x18/0x19 unless
  their hinge axis is near vertical). It calls 9D9F80 and stores the body at record +0x64. A detached
  part then gets no hinge: its linear velocity is the car's velocity at the part's point (A697C0 /
  A69800) plus R_car × record +0x30 (the kick), its angular velocity the car's (A69820) plus
  R_car × record +0x40 (the spin). 9DC270 writes a kick and spin only for wheel-like parts (state 4
  while car +C7A0 = 1, WHEEL_DETACHMENT.md) and parts 0x60/0x61 (random, 6..7.5 × 0.7); for body
  panels these words keep what the new record holds [I: zero; 98C640 not read], so a panel leaves
  with the car's motion at its point.
- 9D9F80: bounds of the part node (min/max at node +D0/+E0, model space; wheels use the tyre node),
  mass = box volume × density, capped at car +15A0 × 0.015 (the same cap as a lost wheel). Shape by
  part id: wheels 0x2A..0x31 a cylinder (9A8BB0); every other part a box (9A87B0) with a material
  descriptor per group: bonnet 10 and 0x60/0x61 D171C0, boot 0xB and 0x62..0x64 D171B0, bumpers
  0xC..0x11 D171A0, doors 0x16..0x19 D17190, exhausts 0x1F/0x22/0x65/0x66 D17180, spoilers 0x45/0x46
  D17170, wings 0x54..0x57 D17160, the rest (mirrors among them) CE6798; the +8 variants (D171C8 …)
  when car +BA4 is set. The body descriptor is the lost wheel's: angular damping 0.2 on each axis
  (0.5 for the mirrors 0x58/0x59), air resistance 0.01 × mass, linear damping 0, stationary
  thresholds 0.1 and 0.1, turnOffTime 1 s, gravity scale 1, pose = the part node's world transform.
- 9A87B0 (box shape): centre = (min + max) / 2, half extents (max − min) / 2 reduced by a convex
  radius r = min(0.2, 0.5 × the smallest half extent), i.e. a rounded box of the full bounds; created
  by A72CF0 in the world's collision set (so the body meets the road, props, pieces and cars as every
  dynamic body does [I: contact pairs not traced]).
- Lifetime: no despawn timer or distance test in these functions; the body stays until the car is
  reset (9DC270(part, 0) frees it through 98C510). It sleeps by the world's island rule
  (BODY_SLEEPING.md) with the thresholds above.

Port (F565, replacing F563's grid-app-local box): the panel decisions and the bodies are simulation
state.

- `grid_tools::loose_parts::Parts` holds each car's zone totals and part states and applies the
  9EC9B0 body-part rules in the same pass as the wheel rule (`Runtime::detach_wheels`), so headless
  races, replays, flashback and the identity check see them. A part that detaches is queued and,
  in `add_loose_wheels`, becomes a body of the world (solo or shared) through
  `loose_panel::spawn` and `PropWorld::add_panel`, next to the lost wheels.
- Body: the rounded box of the part's LOD0 node bounds (radius min(0.2, 0.5 × smallest half
  extent)), mass = volume × 600 capped at car +15A0 × 0.015, solid box inertia over the bounds,
  the lost wheel's body words (angular damping 0.2, 0.5 for the mirrors; air 0.01 × mass;
  stationary 0.1/0.1; turnOffTime 1 s). Pose: the car pose with the node centre placed at the
  drawn model offset (+1630, +1634 − +1564, +1638). Velocity: the car's velocity at that point
  (v + ω × r about the mass centre) and the car's angular velocity; no kick or spin, as in 9DC270
  for panels. It meets the road, props, pieces, wheels and cars like every prop body, and sleeps and
  parks under the same island rules (F541/F546/F561). No despawn; `Runtime::reset` clears it.
- Not ported: the per-group materials (D171C0 …); the port's prop bodies have no per-body material.
- AUTHORED, `loose_panel::settle` (runs before the impacts each tick): a box this thin and light
  rocks at 0.1–0.9 rad/s while lying flat, above the 0.1 stationary threshold, so it never slept;
  and some came to rest standing on an edge, which the original's thin shell would not allow.
  A panel lying on its broadest face (|cos| ≥ 0.94), slower than 0.1 m/s and 1 rad/s and touching
  the road, has its spin cleared so the island rule can put it to sleep. A panel not lying flat,
  touching the road and slower than 1.5 m/s and 4 rad/s is turned about its lowest support edge
  (40 rad/s², up to 3 rad/s), waking it if asleep; after 20 s of this it is left alone. grid-app
  draws each part mesh at the body's pose (`damage_parts`), and falls back to F563's local box only
  for a part without a body.

### Windows `0x9A4A20` / `0x9D12B0` [D]

`0x9A4A20` creates one record (stride 0x90) per present window node, ids 0x4E…0x53. It builds six
anchors from the node's bounding box:

- minimum, maximum and centre;
- mixed corners chosen by the longer of the X/Z extents.

The exact mixing via `0x4B1B60` is [I]. Record +80 is the state, +84 a changed flag, +88 the
crack-only word, and +8C/+94 the smash delay timer and duration (initialised to 0).

`0x9D12B0` runs while deformation is active (car +A4AD):

1. Sample the six anchors through the deformation grid (`0x9A39D0`).
2. Build four triangles from anchors (0,1,2), (0,1,5), (4,3,2) and (4,3,5), at rest and deformed
   (`0x8B5710`).
3. Compare each rest normal with its deformed normal by abs(cos).

| Condition | New state |
| --- | --- |
| ≥ crack cos | unchanged (intact stays intact) |
| ≥ smash cos, or crack-only | intact → 1 (cracked) |
| otherwise | intact or cracked → 3 (smashed) |

States only rise. The window's state is the maximum over its triangles. A non-zero duration would
hold state 2 for that long before 3.

### Light clusters `0x9A5EC0` / `0x9D1A90` [D]

`0x9A5EC0` builds 12 light records:

- six front records, one per (pod, glass) pair of `light_pod/glass_fl/fr`, `light_2_*`, `light_3_*`;
- six rear records of eight nodes each: plain, brake, reverse and combi pod and glass, per side and
  variant.

Each record's anchor is the mean of its present nodes' centres (`0x9A5DF0`).

`0x9D1A90` samples each anchor through the deformation grid. A record is smashed (state 2) when the
anchor moved more than `m_smashLightCluster`, otherwise intact (1). The separate `0x9D1820`
computes four wheel-displacement values consumed by the
[vehicle screen AO fade texture](ROAD_MATERIAL_RESPONSE.md#vehicle-screen-ao-fade-texture).

For the Lacetti, four clusters are populated: FL, FR, BL, BR.

### Shader input [D lookup, I values]

`0x9FE020` resolves the `_Cracked`, `_DustAmount` and `DustColour` shader parameters for glass draws.
How states 1/2/3 map to `_Cracked` values was not traced.

## 3. Port: `crates/grid-app/src/damage_parts.rs`

Inputs, all read-only:

- The new `grid_tools::body_impacts::collect` extracts the same point, side-signed normal and +3C
  impact from the last tick's solved contact records.
- `Runtime::impacts()` covers the solo world. It uses the new `last_active_contacts`, which comes
  from the new `vehicle_world::Output::active_contacts`.
- `MultiRuntime::impacts(i)` covers the shared world, one call per car.
- Pose, physical mass, car +1630 and bytes +B13/+B14 come from the car's state.
- The deformation field is `grid_tools::body_deformation::Field`.

The visual states do not change physics or deformation. Since F565 the 9EC9B0 body-part decisions
run in the simulation (`grid_tools::loose_parts::Parts`) and grid-app reads them from the runtime;
a detached part is a world body (section 2), which other bodies collide with.

Recovered and ported:

- the NED reader with loader defaults and the boot-angle clamp;
- the zone classifier;
- all 9EC9B0 rules for Lacetti-relevant parts (wheels and canopies excluded);
- the window rule;
- the light rule;
- the light record layout;
- the window crack-only words.

They run per tick for the player and every opponent.

AUTHORED, labelled as such in the code:

- Only for a loose part without a body (forced damage): hinge pivots on part bound edges and a damped
  spring swing driven by the car's acceleration.
- Detached parts: drawn at their world body's pose (F565); only a part without a body uses the
  grid-app box of F563.
- Window anchors: four corners of the glass box plus its centre. These stand in for the six-anchor
  layout.
- Smashed windows are hidden and spawn short-lived shards from the `lac.ppts` points.
- Cracked windows and smashed light glass swap their diffuse texture to the `_dm` crack map.
- Side windows and mirrors ride on a loose front door.

Log lines:

- `drive_damage_parts` (configuration);
- `drive_damage_part car= tick= part= state= zone= threshold=`;
- `drive_damage_glass`;
- `drive_damage_light`;
- with `GRID_DAMAGE_ZONES=1`, `drive_damage_zones` per tick.

## 4. Validation [V]

Renders and logs are private, under `local/visual-damage/` in the main checkout. The `GRID_DAMAGE_CAMERA=car,x,y,z` diagnostic places the render camera at a car-local point.

- **Wheel contacts never feed the zones.** In the solo collision run (throttle 1, steering 0.25), all zones stay zero until the first barrier contact at tick 115.
  - Tick 116: front-left zone 8 995 against a wing swing threshold of 4 560 (4 × 1140) and a corner swing threshold of 2 280. Both parts go loose; nothing detaches.
- **Shallow crash** (steering 0.12, 1500 ticks):
  - corner loose 157, wing loose 438;
  - front light clusters smashed 656/711 (displacement 0.102/0.168 m);
  - windscreen cracked 713, then smashed 714;
  - bonnet loose 1090 (23 186 > 13 680), right corner 1091;
  - both side windows smashed and both rear clusters smashed at 1092.
  - Renders `w-s012-760.png` (windscreen gone, interior visible) and `w-s012-1100.png` (bonnet open, side glass gone, shards) checked.
- **12-car autopilot race** (`GRID_AUTOPILOT=1 --opponents 11 --time-trial-laps 1`, 3000 ticks):
  - opponent parts go loose and detach;
  - car 1 loses its front-right corner (2352) and its whole rear bumper (2557, 14 853 > 11 400);
  - car 6's bonnet goes loose (2557);
  - several cars crack or smash glass and lights.
  - The same events recur at the same ticks on replay.
  - `w-race-car1.png` checked: car 6's bonnet is flipped up, shards are in flight, and car 1's rear bumper is falling away.
- Glass and light states are evaluated once per rendered frame, when the car's deformation field changes. Their reported tick therefore follows frame pacing: a repeat run of the 1100-tick crash after rebasing logged the windscreen smash at 715 instead of 718. The part decisions run per simulation tick and were identical.
- These are checks of the port's behaviour only. Magnitudes and appearance are not compared with the original.

## 5. Open questions

- Whether +3C carries the same magnitude in the port and the original during heavy impacts. The
  thresholds are mass × level × 4 per tick, compared with summed solved +3C values, and need a live
  comparison.
  The formula and its consumers are verified ports; only the inputs and the rear-hit coupling
  remain (DAMAGE_BEHAVIOUR_CHECK.md "Static check of backlog row 26", CAPTURE_BACKLOG row 20).
- How far the original's loose parts sag on their joints (the port's do as described in section 2).
  Whether the original's detached
  panels also rock on the road and how its thin shell keeps them off their edges (F565 settles
  them with an AUTHORED rule).
- `_Cracked` values; light beam/emissive changes; mirror-swing path.
