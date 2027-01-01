# Wheel detachment — F346, loose wheel body F355

17 October 2026. Port of the plan in [MECHANICAL_DAMAGE.md](MECHANICAL_DAMAGE.md) section 5 (F339/F340).
Tags: [D] read from the code, [V] checked by a run or test, [I] interpretation, AUTHORED port choice.

Static evidence: hash-pinned `local/compatibility/grid-unpacked.exe` (SHA-256 `aac46a64…4514`). Tools: Ghidra
12.1.4 headless `-readOnly -noanalysis` on `local/phase3/ghidra-project` (JAVA_HOME = the Songs of Syx Demo JRE,
script `tools/ghidra/GridProbe.java`), capstone 5.0.6 sweeps with `tools/scan_code_displacements.py`, and a
call-target table (every `call rel32` in `.text`) to find the entry of an interior address. Private outputs:
`local/wheel-detach/` (scan-01 `+2278..+227B`/`+22E4..+22E7`, scan-02 `+2270`, ghidra-01..04, checks/),
plus the F339 decompilations in `local/detached-parts/`. No input was sent to the original game.

## 1. Summary

A wheel comes off when one tick's impacts on its zone exceed `m_wheel_detach_level` × mass ×
`m_overall_speed_required_scalar`. For both shipped cars that is 6 × 1140 × 4 = **27 360 per tick** of solved
contact impulse (+3C) [V data]. The original then:

- treats the car as wrecked on the next tick: status +444 goes from 7 to **4** with the wheel at +448
  (9E65B0 → 9E64E0(4, wheel)). Status ≠ 7 disables the controls (+226C), as for the existing terminal
  wheel damage (status 3, 9F2F80). In single player this ends the player's race;
- drops the suspension force, tyre grip and spin of that wheel; the bare corner rides on the suspension
  floor stop, so the car sits lower there and slides without grip;
- turns the wheel part (and the caliper when `m_calipers_come_off_with_wheels` is set) into a debris body
  with a random kick and the axle spin.

The port reproduces the trigger, the terminal status and every driving branch. Since F355 the loose wheel
is a rigid body of the car's world (solo or shared): the original's capped cylinder, mass, inertia, launch
and body settings, colliding with the track, props and cars (section 5); grid-app draws that body.

## 2. Trigger [D]

- 98B430 (the loose-part user 9A7670 of each solved body contact) adds the impact to zone accumulators
  +7F0..+830 by car-local cell (VISUAL_DAMAGE_PARTS_RESEARCH.md). Wheel zones +824..+830 follow the wheel
  records RL, RR, FL, FR (record order verified by `multi::tests::wheel_records_are_…` [V]).
- 9A7670 forwards notifications only while car B13 and B14 are set; the damage option's Off mode
  (mechanical_damage `Damage::Off`) clears B14, so a car with damage off never loses a wheel [V test].
- 9EC9B0 runs once per tick (from 9FF4F0). First it adds the zones to the totals; if `m_disableLooseParts`
  (+1C24) is set it skips every rule. S = `FUN_00A69370()` (physical mass) × +1C44 (scalar), stored as f32.
  While parts +7BF1 is 0, for each wheel `+1C3C × S < zone` sets car byte +22E4 + i once (9ECBF1..9ECC96).
  The rule reads the tick's zone, not the total. The zones are cleared at the end.
- +1C3C is `m_wheel_detach_level`; the loader seeds it with 2 × `m_bonnet_detach_level` before reading the
  attribute. Lacetti and BMW: level 6, scalar 4, `m_disableLooseParts` 0, `m_calipers_come_off_with_wheels`
  0 [V `loose_parts::tests::lacetti_and_bmw_wheels_detach_at_level_six`].
- Not needed: 996F60 (a setter with no direct caller), parts +7BF1 (set only by game-mode code).

[I] 9EC9B0 is called from the car's scene update A18460 (no direct caller, a vtable slot). The port runs the
rule once per simulation tick, as the earlier research concluded, not per rendered frame.

## 3. Every reader of the flags [D]

The 9BD7F0 copier writes car +22E4..+22E7 to body +2278..+227B and sets +2270 = 1.0 if any is set
(already in `vehicle_sync`). Literal sweeps for all eight byte offsets and +2270 found these readers; the
entry of an interior hit is the nearest preceding call target, confirmed by decompiling it.

| Reader | Function | Detached-wheel branch | Port |
| --- | --- | --- | --- |
| 9C2516 | 9C1F60 suspension substep | impulse 0; travel +64 and speed +74 reset to 0 before gravity and the response loops; the axle means were taken before; the floor-contact loop has no check | `wheel_step::step_detached` (new) |
| A0129B | A00E10 suspension/grip | skips the tyre history 9BA490 and every grip modifier; grip view +5C + 4i = 0 and wheel +78 = 0 | `vehicle_grip` (new) |
| A036A7..A036D7 | A03670 driver preparation | wheel spin +104 = 0 right after the +1568 clock | `vehicle_driver_prepare` (new) |
| 9B29CD..9B2B0C | 9B29A0 automatic gearbox | the wheel is left out of the slip-ratio minimum | `vehicle_controls` (already) |
| 9E65DD | 9E65B0, called at the end of 9F3E80 | while status is 7, the first flagged wheel calls 9E64E0(4, wheel); 9E64E0 needs +442 and A14E40 (B13/B14) | `vehicle_handling` (new) |
| 9BAB4F | 9BAB10 wheel constraint | no constraint for the wheel | `wheel_contacts` (already); `vehicle_manager` refusal now per wheel |
| 9BDC1E.. | 9BD7F0 copier | +2278..+227B, +2270 | `vehicle_sync` (already) |
| 9B9BF7 (+2270) | 9B9A90, called at 9BA2B6 | a "stuck" test returns false when any wheel is gone | not ported (no port caller) |
| 9F7C02 | 9F6BE0 (from A18460) | node matrices of the debris | presentation |
| 9FADFD | 9FA6E0 wheel node update (from A18460) | skips the wheel's node; sets part 0x2E + i (and 0x33 + i when car +EDEB) to state 4 | grid-app (section 5) |
| 7EA1F1 | 7E9D60 (called from 98D7E5, A00B39) | copies the flag into a per-wheel record +6C | not identified, not ported |

The terminal transition is the only change in 9F3E80 itself: the refusal of +22E4 in `vehicle_handling`
was a guard, not an original branch. 9E65B0's second loop (levels +28.. ≥ 1.0) only returns early.

## 4. The car without the wheel [V]

Asset test `source_vehicle::wheel_detach` (release, Donington slot 0 with track body contacts): full throttle
for 2 s (Lacetti 21.5 m/s, BMW 23.8 m/s), then one front-left corner notification.

- An impact equal to the threshold does nothing; 1.01 × threshold sets only +22E6 (the front-right zone gets
  0.2 of it). The same hit again changes nothing.
- On the next tick the status is 4 with wheel 2 (`terminal_wheel() = Some(2)`, `lost_wheel()`), the body
  copy +227A is 1, and the wheel's grip +78 is 0 on every later tick. +226C is 1 from the tick after.
- A driven wheel (Lacetti front) spins again later in the same tick: A03670 zeroes +104 before the
  drivetrain runs, and the port keeps that order.
- After 4 more seconds both cars have stopped (0.02 / 0.04 m/s). The bare front-left hub sits
  7.8 cm (Lacetti) / 5.2 cm (BMW) below the front-right one. Suspension loads RL, RR, FL, FR: Lacetti
  4030 / 1099 / 0 / 4430 N, BMW 3562 / 1691 / 0 / 3896 N; the rest of the weight is on the corner.
- In the shared world (two Lacettis) car 1 loses a wheel; neither car retires, car 1 stops and car 0
  drives on (44.7 m/s after 5 s).

Real contacts [V] (`grid-opponent-race ROOT CD01 BP01 12 12000 ai` with DF01 and the characteristics table,
Donington, release):

- on c09ca82 (before F345): **car 8 loses its front-left wheel at tick 1641 and car 10 at tick 6755**, both
  retired as `reason=lost-wheel wheel=2`; the other ten cars finish (car 4 DNF on 1 lap). The c09ca82 build
  without this port retires car 8 at tick 1642 by terminal wheel damage (status 3) and nobody else; car
  contacts 787 → 2067;
- rebased on F345 (per-car AI extents): no car crashes hard enough, and the output is byte-identical to
  F345's (`local/car-extents/runs/lac12df.new.txt`: 11 739 ticks, 1604 contacts, no wreck). The mixed
  `--cars lac,bmw 12 16000 ai` race is byte-identical to F345's too (`mix12df.new.txt`).

[I] The corner does not fall to the ground: the floor stop of 9C1F60 still meets the road at zero
travel, so the car rests on a stiff point without grip there. This follows the decompiled code; it has not
been compared with the running game.

## 5. The detached wheel as a body

Original [D]:

- 9FA6E0, for a flagged wheel and while parts are enabled (its `param_6`), calls 9DC270(part, 4) for wheel
  part 0x2E + i (wheel_bl, _br, _fl, _fr for records 0..3) and, when car +EDEB is set, for 0x33 + i
  (hub_caliper). It no longer updates the wheel's node.
- 9DC270 state 4 for a wheel-like part (98C560: discs 0x12..0x15, tyres 0x2A..0x2D, wheels 0x2E..0x31,
  calipers 0x33..0x36) stores in the part record:
  - +40 = spin × (1, 0, 0, 0), the spin +104 of the wheel record that 98C5C0 gives:
    0x2E → 1, 0x2F → 0, 0x30 → 3, 0x31 → 2, i.e. **the other wheel of the same axle**;
  - only while a deformation impact is active (car +C7A0 = 1): +30 = d × m, with
    d = normalise(|r₁ − 127.5|, r₂ − 127.5, r₃ − 127.5) × 0.0015686 (CRT rand bytes) and
    m = (r₄ / 255 × 5 + 2.5) × clamp(+C754 − 0.25, 0.75, 4).
- 9FA6E0's attached branch (+22E4 + i = 0) poses each wheel's nodes, found by 8F55C0 (`(id, lod)` → the
  node at +4B0 + (lod + id × 8) × 4): the tyre (0x2A + i) and the disc (0x12 + i) get the spinning wheel
  matrix, 8FCF50(spin, disc, wheel, tyre, +1CD0) poses the rest of the spinning set, and the caliper
  (0x33 + i, else the wheel node) gets a rotation by the steering yaw atan(+19BC / +19B8) and the wheel
  centre's translation less the bind offsets (+1074.. / +1078..): **the caliper follows steering and
  suspension travel, not the spin** (F1401).
- Its detached branch only calls 9DC270 state 4 (above) and poses no node of that wheel any more: the disc
  and the caliper stay on the car at the pose of the last attached tick. 9DC270 poses only the record's own
  node (0x2E + i) from the body, LOD by LOD; 9D9F80 relabels 0x2E → 0x2A only while it measures the bounds.
  Whether the tyre node follows the rim is not settled from the code: in `stk_highLOD.pssg` the tyre and
  wheel joints are siblings, and +1CD0 may be a wheel renderer that draws the tyre with the rim. The port
  keeps tyre and rim together.
- `m_calipers_come_off_with_wheels` (car +EDEB) is 1 on df3 and je4, absent on fmj and tra and 0 on every
  other car, the stock car stk included.
- 9DB0E0 → 9D9F80 builds the debris body: bounds of the tyre node (0x2A + i) while the tyre is not
  deflated (+22E0 + i), else the wheel node; mass = box volume × density, capped at car mass × 0.015;
  shape by 9A8BB0 with descriptor D17150 (D17158 when car +BA4); created by A742E0.

### Body (F355) [D]

Decompilations of 9D9F80, 9A8BB0, 9DC270, 7E9D60, 9B9A90 and 9BA2B6 (entry 9B9DA0) are in the private
`local/soak-residuals/decomp/w1/`, 6174F0 in `w2/`; 9DB0E0 in `local/detached-parts/ghidra-02/`, A742E0 in
`local/dynamic-props/decomp/a12/` (Ghidra 12.1.4 headless, read-only, script
`local/soak-residuals/scripts/decomp.ps1`).

- Size: the node bounds (min, max) in car-model space. 9DB0E0 is called with `param_5` = 0 for a detached
  part, so the density is 600 (CE5C1C); mass = (Δx Δy Δz) × 600, capped at car +15A0 × 0.015 (CB5068).
  Every shipped tyre's box is heavier than that, so the cap decides: 17.1 kg for the box of a Lacetti's tyre.
  9D9F80 reaches the cap by scaling the density it hands to the shape builder, so a wheel's own mass is that
  density times the cylinder with its shell, π (r + 0.02)² (h + 0.04), and its inertia is that solid
  cylinder's. [V] Two Lacetti wheels in the running game: 17.52 kg, 0.925 about the axle, 0.602 across
  (F1727). The air resistance keeps the box mass. A panel's rounded box fills the bounds, so it weighs the cap.
- Shape, 9A8BB0: a cylinder of radius (zmax − zmin) / 2 and half-length (xmax − xmin) / 2 about the axle,
  shell 0.02 (CB0934), material D17150 "TYRE" (D17158 when car +BA4).
- Descriptor written by 9D9F80 for A742E0 (offsets in the descriptor at esp+0xC0): mass; 0x60 = 0 (inertia
  from the shape); linear and angular stationary thresholds 0.1 and 0.1; wake-up 0 and 0; turn-off time 1;
  maximum velocities FLT_MAX; angular damping 0.2 on each axis; air resistance 0.01 × mass; linear damping 0;
  gravity scale 1; no sphericalisation; 0xE8 FLT_MAX (6174F0's default). A742E0 copies these into the body
  as B11F40 expects (descriptor 0x8C→0x98, 0x90→0x9C, 0x94→0x90, 0x98→0x94, 0x9C→0xA0, 0xD4→0xD8,
  0xD8→0xDC, 0xDC→0xE0, 0xE8→0xEC; angular velocity 0x150→0x140, linear 0x160→0x150).
- Pose: the wheel node's world transform (the presented wheel motion: spin phase, steer, deformation and
  travel), with the car-model coordinates moved into the car's physical frame by +1630..+1638.
- Velocity: A697C0 gives the car's velocity at the body's point (v + ω × r), A69820 the car's angular
  velocity. 9DB0E0 then adds R_car × kick (+30) to the linear and R_car × spin (+40, about the axle) to the
  angular velocity, with the car's rows +15E0.
- Lifetime: there is no despawn timer. The part stays a body until the car is reset.
- The caliper body (0x33 + i, only when car +EDEB is set: df3 and je4) goes through the same 9DC270 →
  9DB0E0 → 9D9F80 path. 98C560 counts the caliper as wheel-like, so it gets the same spin (+40, the axle
  partner's spin by 98C5C0) and, during an impact, its own random kick (+30). 9D9F80's wheel shape branch
  covers only the tyre and wheel ids, so the caliper gets the default shape: 9A87B0's rounded box of the
  node bounds (shell min(half extent) × 0.5, at most 0.2), density 600, mass capped at car mass × 0.015,
  angular damping 0.2, the descriptor otherwise as the wheel's. Its pose is the caliper node's world
  transform: steering yaw and suspension travel, no spin (9FA6E0's caliper branch).

### Port

- `grid_tools::loose_wheel` (new): `WheelNodes::read` (LOD0 `_tyre_` and `_wheel_` joint bounds from
  `<car>_highLOD.pssg`), `spawn` (size, mass cap, pose, point velocity, kick and spin), `kick` (the 9DC270
  formula with a seeded LCG in place of the CRT rand, AUTHORED), `wheel_motion`.
- `grid_tools::dynamic_props`: `PieceSpec::loose_wheel` (the descriptor above; mass and inertia of the solid cylinder with its shell,
  the shape a twelve-sided prism like every port cylinder), `PropWorld::add_wheel`, `wheels`,
  `wheel_poses`. The wheel is a body of the same world as the route pieces, so the existing contact paths
  give it the road (packed triangles, margin 0.02), prop boxes, pieces and every car, the wheel's own car
  included. A detached panel or caliper ignores the cars until it has been clear of them for 1 s
  (collision layers below, row 309).
- `Runtime::add_loose_wheels` (solo, after `detach_wheels`) and `MultiRuntime::add_loose_wheels` (each
  car in the shared world). The prop world is created on demand, so a race without dynamic props still
  simulates the wheel. Without body geometry (`prepare_body_geometry` not run) no body is made.
- grid-app `damage_parts` draws the rim and tyre at body(now) × body(at loss)⁻¹ × the wheel's frame at
  the loss. The authored flight (`Debris::step`) remains only when the world has no body for that wheel.
- The rim and tyre meshes of a lost wheel leave the car; the disc stays, as in the original. The disc
  holds the wheel's motion of the loss tick (`LostWheel::hub`), so after the loss it no longer spins or
  follows the empty corner's travel (backlog row 96, F1401). The caliper stays too, except on a car with
  `m_calipers_come_off_with_wheels` (`loose_parts::Config::calipers_with_wheels`, read from the car's PARTS data for every car; df3 and je4 among the shipped ones):
  there `loose_wheel::spawn_caliper` makes it a body of its own right after the wheel, through
  `PropWorld::add_caliper` (the same loose-wheel list, flagged `caliper`), and `damage_parts` draws the
  `hub_caliper_<side>` meshes (`Caliper` component) at body(now) × body(at loss)⁻¹ × the caliper's frame at
  the loss (steer and travel, phase 0). Its kick seed continues the wheel's LCG past the wheel's four
  draws (AUTHORED, like the wheel's seed). The thin-panel lying rule of `loose_panel` is not applied: the
  original's caliper box rests on any face. Backlog row 185.
- Replays do not record the caliper body: during a replay the caliper is drawn at the hub (backlog row
  308).
- The attached caliper (backlog row 184). 9FA6E0 poses node 0x33 + i, else the wheel node when the car has no
  caliper: a rotation by the steering angle atan(+19BC / +19B8) about the wheel's axis (+2C0 + 16 i of the
  scene object), the translation of the wheel centre from its rest point (suspension travel and the +1650
  deformation translation), then the +1690 deformation orientation, with no spin [D]. The port draws every
  `hub_caliper_<side>` part (`Caliper` component) at `caliper_motion`, the wheel's `wheel_motion` with phase 0,
  in `drive_present` (player and opponents), the replay and the first frame of `scene_setup`. A caliper is
  therefore not merged into its car's batch (`car_batch`): on an opponent it is one of the batch's extras and
  follows the car's level of detail. After a loss, a caliper that does not fly holds the car-local motion of
  the loss tick (`LostWheel::caliper_hub`), as 9FA6E0 stops posing that wheel's nodes.
- 9FBCB3 in the same block tilts the hub by the wheel's damage wobble (row 354): [DRAWN_WHEELS](DRAWN_WHEELS.md)
  "The placement". `WheelPose::hub` is the one rotation for caliper, disc, rim and tyre, live and in the replay.
- Log line `drive_wheel_detached car= tick= wheel= impact_strength=`; the HUD says
  "Lost the front-left wheel; controls disabled; R resets".

### Collision layers of the debris (row 309) [D]

Every collision shape carries a layer byte and a group byte (shape +0x19 and +0x1A, copied by the shape
base constructor ABC7D0 from descriptor +0x70/+0x71; A72CF0 fills them from its own descriptor). The
collision world keeps two 32 × 32 bit tables, both all ones at creation (B18E70): a layer-by-layer matrix
at world +0x974, which the broadphase pair test reads (B15750; set by B154A0 through A72500), and a
group-by-layer table at world +0x9F4, which the narrow test B15540 reads (set by B154F0 through A72510).
B15540 rejects a pair when the group row of either shape lacks the other's layer. The game configures
both tables once, in 7B5200; `local/row309/matrix.py` replays it on the private decompile. What matters
for the debris:

- A body part that leaves the car (9DC270 state 4) gets a rounded box (9A87B0) on layer 2 (0xE with the
  optional core shape) and group 0x12. A brake caliper (nodes 0x33 to 0x36) takes the same default case.
- A lost wheel or tyre (nodes 0x2A to 0x31) gets a cylinder (9A8BB0) on layer 2 and keeps the default
  group 0, whose row excludes nothing.
- A part left hanging on the car (state 2) is a box on layer 0x12 with no group.
- The boundary sheet is on layer 0x18 (5BB0A0). It meets the cars (0x14, 0xF, 0x13) and the lines of hanging parts (9),
  but none of the layers of props and debris (2, 3, 4, 0x1E, 0x1F) and no hanging part (0x12): see backlog row
  1094.
- A prop's shape (7B9390): layer 3 in a template of kind 0, 4 in kind 1, 2 otherwise; 0x1E by a flag of its
  material, 0x1F by the template's second flag. A fixed entity (7CB440) has kind 0, so layer 3.
- Layer 2 collides with layer 2, so the debris bodies collide with each other: a caliper and its own
  wheel included. B38D80 does not exclude them either (separate bodies, no joint, no filter callback).
  The port's caliper–wheel collision therefore matches the original's filters.
- Group 0x12 removes the car layers (5, 0x14, 0x16, 0x17, 0x18): a fresh box part ignores every car,
  its own included. The car's scene update (9ED8E0, called from 9EE3E0) walks the car's detached parts:
  for a part whose group is not yet 0x20 it gathers the part's broadphase overlaps (A71DF0 flag 2,
  B390E0, B38F00: every non-excluded dynamic pair, static shapes skipped). An overlap with a car layer
  (5, 0x13, 0x14, 0x16 to 0x18) restarts the part's clear time; otherwise the time grows by the step,
  and at 1.0 s the group becomes 0x20 (none, A6A2D0), so the part collides with the cars from then on.
  9EE3E0 runs once per frame, before the physics steps (AUDIO_RESEARCH.md §59.1) [D]; the port uses
  the step.
- The lost wheel's cylinder has no group and collides with the cars at once, as the port's does.

Port (`PropWorld::release_from_cars`, `LooseWheel::car_clear`): `add_panel` and `add_caliper` start the
clear time at 0; after each committed step (solo and shared world) the part shapes' bounds, widened by
the shell, are tested against each car hull's bounds (`BodyGeometry::placed`, which carry the hull
margin). The prop contact pass skips the car pairs of a part that still ignores the cars. The car's
wheels and its other shapes are not separate bounds in the port; the hull's bounds stand for the
original's car layers [I].

## 6. Port

- `grid_tools::loose_parts`: NED config (moved from grid-app), 98B430 `classify`, `Frame`, the 9EC9B0 wheel
  rule `wheels_to_detach`. grid-app `damage_parts` uses the same classifier for its body parts.
- `Runtime::detach_wheels` after each committed tick (solo `tick_owned`, every car still in the shared
  world in `MultiRuntime::tick`); it writes +22E4 + i to the owner and to the frame's body copy (the manager
  refuses the tick if they differ). `Runtime::detached_wheels`, `Runtime::lost_wheel`; `terminal_wheel`
  now covers status 3 and 4, so grid-app, `grid-opponent-race` and soak retire a car that lost a wheel.
- grid-world: `wheel_step::step_detached`, `suspension_vehicle` (refusal removed), `vehicle_grip`,
  `vehicle_driver_prepare` (refusal removed), `vehicle_handling` (refusal removed, status 4 accepted,
  9E65B0), `vehicle_manager` (the unsupported-constraint guard now skips each detached wheel, as 9BAB4F).
- Behind the damage option: Off clears B14, which stops the rule ([V]).

## 7. Validation [V]

- Unit: `wheel_step::tests::a_detached_wheel_has_no_suspension_impulse_and_restarts_from_zero_travel`,
  `vehicle_handling::tests::a_detached_wheel_is_terminal_damage_for_the_first_flagged_wheel` (status 4 once,
  the healthy-receiver error, +442 clear), `suspension_vehicle` rollback with a detached wheel,
  `loose_parts::tests` (threshold equality, once only, `m_disableLooseParts`, the frame transform),
  grid-app `a_lost_wheel_launches_with_the_axle_partner_spin_and_the_impact_kick`,
  `only_rims_and_tyres_leave_with_a_lost_wheel`.
- Asset: `source_vehicle::wheel_detach` (section 4) and `damage_off_keeps_every_wheel`.
- Checks before the push (cargo/rustc 1.99.0, release, rebased on d7abbb6): the full test run with
  `--include-ignored` 449 passed, 0 failed; Clippy clean; the solo lap byte-identical to origin/main
  (sha256 `aad9a07a…e41b`); `grid-soak quick` 11/12, the one failure (seed 12, board at (-406, -51, -16),
  tick 3003) byte-identical to F345's origin/main run (`local/car-extents/soak/quick-extents`).
  Outputs: `local/wheel-detach/checks/`, `local/soak/quick-f346-wheel/`.

### The wheel body (F355) [V]

Release, cargo/rustc 1.99.0. Outputs in this worktree's private `local/wheel-body/` (`identity/`, `soak/`,
`bin/` = the compared binaries).

- Unit: `loose_wheel::tests::a_wheel_body_is_a_capped_cylinder_about_the_axle_at_the_tyre` (mass cap, radius
  and half-length from the tyre bounds, axle along X, point velocity, the +1630 offset, the deflated tyre
  falls back to the wheel node), `the_kick_needs_an_active_impact_and_is_seeded`; grid-app
  `a_lost_wheel_is_drawn_at_its_body_and_falls_back_to_the_flight`.
- Asset, `source_vehicle::wheel_detach`: after the loss the world has one wheel body (the cap's density times its
  cylinder) that starts within 0.15 m of the hub; over the next 4 s it stays finite, its centre stays more
  than 0.05 m above the road under it (lowest 0.26-0.35 m, the tyre radius is 0.31 m) and it ends more than
  1 m from the car. Both cars, all four circuits:

  | car | circuit | wheel speed after 4 s (m/s) | lowest centre above the road (m) | distance from the car (m) |
  |---|---|---|---|---|
  | Lacetti | Donington | 8.19 | 0.33 | 42.5 |
  | BMW | Donington | 3.78 | 0.32 | 11.0 |
  | Lacetti | Nürburgring | 6.89 | 0.32 | 35.6 |
  | BMW | Nürburgring | 9.20 | 0.35 | 31.8 |
  | Lacetti | Istanbul Park | 4.23 | 0.26 | 34.3 |
  | BMW | Istanbul Park | 10.11 | 0.35 | 35.6 |
  | Lacetti | Long Beach | 5.98 | 0.29 | 28.9 |
  | BMW | Long Beach | 4.97 | 0.29 | 30.4 |

  The shared-world test gives the wheel body index 2 (after both cars) and races on 250 ticks.
  The F346 check that the bare corner sits lower stays on Donington only; on the other circuits the
  camber where the car stops can outweigh it (e.g. BMW Nürburgring 618.792 vs 618.796).
- Damage off: no wheel is flagged, so no body is made (`damage_off_keeps_every_wheel`).
- Solo lap `grid-opponent-race ROOT CD01 BP01 1 11200 ai`: sha256 `aad9a07a…e41b`, identical to F351/F352.
- Races, origin/main 6d432bb against this change, DF01: Donington 12 × 12000, Nürburgring 12 × 14000, and with
  the characteristics table also Istanbul Park 12 × 16000 and `--cars lac,bmw` 12 × 16000. All eight
  outputs are byte-identical: no car loses a wheel in them, so no body is made.
- Wheel-loss scenario: `GRID_LOSE_WHEEL=car:tick[:wheel]` in grid-opponent-race (new) flags the wheel
  after that tick through `MultiRuntime::force_wheel_loss`, then the normal body path runs. With DF01 and
  the characteristics:
  - Donington, car 3 front left at tick 2000: car 3 retires `reason=lost-wheel wheel=2` at 2001, the race
    runs its 12 000 ticks, the wheel body ends 254 m from where it came off. The output is identical on a
    second run (sha256 `23279909…c450`);
  - Nürburgring, car 5 rear right at 2500: retires at 2501, body moved 134 m, race completes;
  - Istanbul Park, `--cars bmw,lac`, car 0 (BMW) front right at 3000: retires at 3001, body moved 125 m;
  - Long Beach (rebased on F354), car 4 front left at 2500: retires at 2501, body moved 64 m, race completes.
  Since F755 an AI car with a lost wheel first stops (retire drive, docs/RESET_AND_RESPAWN_RESEARCH.md §9)
  and retires on its removal request: Donington car 5 front left at 3000 retires at 3167.
  Without the variable the Donington race is byte-identical to main.
- grid-soak checks every world body (non-finite, out of bounds, falling, speed), so a wheel body is
  covered like a prop piece. `grid-soak quick`: 16/16 (`local/wheel-body/soak/quick`, and again on the tree
  rebased onto F354: `quick-final`). No quick seed loses a wheel.
- Checks before the push, rebased on 50e6634 (F354): `cargo test --workspace --release --lib --test '*'
  --bin grid-app --no-fail-fast -- --include-ignored` with absolute GRID_* paths 510 passed, 0 failed;
  Clippy `--workspace --all-targets --release -D warnings` clean; solo lap `aad9a07a…e41b`.

## 8. Not done / open

- The wheel body's material (D17150 "TYRE") is not used: the port's contact paths do not yet take
  per-material friction and restitution for pieces.
- The cylinder is the port's twelve-sided prism, not a true cylinder; a rolling wheel bumps slightly.
- 7E9D60's per-wheel record (+6C) consumer, and 9B9A90's caller 9BA2B6 (decompiled in
  `local/soak-residuals/decomp/w1/`, not analysed further).
- Replays draw a detached caliper at the hub (row 308).
- The caliper body starts inside its wheel's cylinder and both bodies collide, so the wheel is pushed
  out. The original's filters let that pair collide too (collision layers, section 5); whether its
  caliper also starts inside the wheel is not checked against the running game (row 309).
- One comparison with the running game (F1727): a 36 m/s hit into a wall took both front wheels off; they
  rolled upright at a centre height of 1.84 to 1.87 m, one of them still at 7.8 m/s after 4 s. The launch was
  in slow motion and the port was not run through the same hit. Two AI cars in twelve lose a wheel in a two-lap Donington race
  (section 4); whether the original loses wheels as often is not checked.
- Ride height of the bare corner (section 4 [I]) against the original.
