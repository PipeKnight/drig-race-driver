# Career carry-over of cosmetic damage

How the original carries an owned career car's dirt, scratches and dents
from one race to the next (FIDELITY_BACKLOG row 144), and what the port
does with it. Markers: [D] seen in the disassembly or decompile; [I]
inferred; [V] verified on data; [O] observed in the port. Addresses are
the retail executable's; no decompiled text is quoted.

## Summary

- [D] Two separate carriers exist:
  1. **Maintained levels.** Three scalars (dirt, scratches, dents) come from
     wear counters on the car's livery history and the vehicle table's
     `max_maintained_dirt`, `max_maintained_scratches` and
     `max_maintained_dents` columns (0x63D0B0).
  2. **Deformation snapshot.** The player's body deformation is packed at
     race end into the vehicle history and unpacked onto the body when the
     next race loads the car. These are the dents and broken parts that the
     community report saw survive into menus and later races.
- [D] Only the player's car takes part. The wear counters advance only when
  the car is owned and its livery file name contains `_user` (the team's
  user livery, docs/TEAM_LIVERY.md "Which cars wear it").
- [I] Of the three maintained levels, only dirt has a visible consumer. The
  scratch and dent scalars are written to car fields that nothing reads.
- [O] The port carries the dirt level and the deformation snapshot (row
  144). The wash remains (see "Wash and repair").

## Wear counters: the livery history item

- [D] `livery_history_get_or_add` 0x622360 finds or adds a 0x30-byte item
  (vtable 0xCE4010) per livery.
- [D] `race_history_record_race` 0x60F950 (called from 0x610CB0) adds, for
  an owned car (0x653F60) in a `_user` livery:
  - `+0x14` += the race distance in metres (stats `+0x60`);
  - `+0x18` += the same distance: metres since the last wash;
  - `+0x1c` += the race's terminal-damage count (stats `+0x98`, the speech
    parameter `terminalDamageCount`).
- [D] Resets:
  - `livery_history_clear_wash_distance` 0x5E96F0 zeroes `+0x18`;
  - `livery_history_clear_wear` 0x5E96E0 zeroes `+0x14` and `+0x1c`;
  - selling the car (0x656B20) does both.

## Maintained levels: 0x63D0B0

- [D] `career_maintained_damage_read` 0x63D0B0 computes:
  - `miles = +0x18 · 0.001` converted by `km_to_miles` 0xA7DB90 (·0.6213712);
  - `dirt = clamp01(miles / X0 · 0.01) · max_maintained_dirt`;
  - `scratches = clamp01(miles / X1 · 0.01) · max_maintained_scratches`;
  - `dents = clamp01(+0x1c / X2 · 0.01) · max_maintained_dents` (the
    count as an integer converted to float).
- [D] The maxima come from `database_get_float` 0x832AA0 on the `vehicle`
  table by the car's id. A missing value leaves the output untouched.
- [D] `X0..X2` are three floats of a carry object at game `+0x22c8`, built
  at 0x67B103 by `career_damage_carry_ctor` 0x63D040, which sets all three
  to 1.0. No other writer was found, so each level rises one percent per
  mile (dirt, scratches) or per terminal-damage race (dents) and saturates
  at its maximum after 100.
- [O] The shipped `vehicle` table (read by the ignored test
  `catalogue_reads_the_career_tables`, 12 December 2026) gives all 52 cars
  `max_maintained_dirt` 1, `max_maintained_scratches` 1 and
  `max_maintained_dents` 0. So in the shipped data the dent level is always
  zero, and only the dirt (and the unread scratch byte) carry.

## Applying at race load

- [D] The load-vehicles task 0x615850 calls 0x5F87A0, which calls
  `career_damage_carry_apply` 0x656F80 for the player:
  - it first pushes a zero dirt state;
  - when the vehicle history item (`vehicle_history_find` 0x4F8930) and
    the livery history item exist and the snapshot is valid, it reads the
    maintained levels (0x63D0B0) and, if the body flag `+0xA4AD` is set,
    calls `car_apply_damage_snapshot` 0x63D380.
- [D] 0x63D380 unpacks the snapshot (0x9A73D0) and calls
  `car_set_maintained_dirt_scratch_dent` 0x63D2B0, which:
  - sets the next car's starting dirt on the mud task
    (`mud_task_set_next_car_state` 0x98C960);
  - writes the scratch level as a byte `255 − scratches·255` to car
    `+0xC7AC` (`car_set_maintained_scratch` 0x997480);
  - writes the dent level as a float to car `+0xC7A8`
    (`car_set_maintained_dent` 0x9974A0).
- [I] No readers of `+0xC7AC` or `+0xC7A8` were found. The scratch and
  dent scalars have no visible effect on the purchased build.
- [D] The carried dirt is the starting value of the per-race dirt scalar.
  `vehicle_mud_step` 0x9AC080 accumulates on top of it.

## Deformation snapshot: the vehicle history item

- [D] The vehicle history item is 0x398 bytes (`vehicle_history_ctor`
  0x5F22A0). It holds a 0x32C-byte deformation snapshot at `+0x68`, valid
  flag at `+0x394`.
- [D] At race end, `deformation_snapshot_pack` 0x98A5E0 packs the player's
  deformation body:
  - per axis, a scale = the largest |position − rest| over the 400 nodes
    (at least 0.0001);
  - per node, two bytes: byte 0 = `qx<<4 | qy` with
    `q = round(v / scale · 7) + 8`; byte 1 =
    `((qz·4 + round(w·3))·4) + round(node byte · 0.011764706)`;
  - node positions at body `+0x2580` (stride 0x50), node bytes at
    `+0xA280`.
- [D] `deformation_snapshot_unpack` 0x9A73D0 restores
  `position = (nibble − 8) · scale / 7 + rest` and sets the body flags
  `+0xA4B1` and `+0xA4F0`.
- [D] `vehicle_history_copy_snapshot` 0x5E9860 copies a snapshot;
  `vehicle_history_set_odometer_clear_snapshot` 0x5E98E0 and
  `vehicle_history_reset` 0x5E9890 clear it. Adding a car to the garage
  (0x656100, named `add_money` in symbols.tsv from an older reading; it is
  the purchase/add-to-garage path) clears it, and so does unlocking every
  car (0x65AD90).
- [I] This is the carrier behind the community report: dents and broken
  parts persist in menus and later races, while the mechanical damage of
  the next race starts fresh.
- [D] The race-end writer is `race_history_record_race` 0x60F950. When the
  vehicle history item of the player's model exists (the team owns it), it
  packs the body into a local buffer, sets `+0x394` and copies the 0xCB
  dwords to `+0x68`. Unlike the wear counters, this has no `_user` livery
  test; that test gates only the livery history's distance and count.
- [D] At load, 0x5F87A0 resolves the car's `vehicle_livery` row to its
  vehicle id and calls 0x656F80 with both. 0x656F80 restores the snapshot
  whenever the vehicle history item exists and its snapshot is valid,
  again without a livery test. A second branch of 0x5F87A0 (session mode
  `+0x50 == 2` with a flag at `+0x4E4`) applies a snapshot held by another
  object instead (`+0x1AC`); what that mode is was not traced (row 315).
- [D] 0x63D380, after the unpack, calls 0x9BFD60, 0xA076F0, 0x9A2110,
  0x9EA460 (on car `+0x2300`), 0x9D1A90 (the light and part smash, ported
  in grid-app damage_parts) and 0x9DE440 (the wheel damage state, ported in
  grid-world wheel_deformation). The first four were not traced (row 314).
- [D] Two more callers pack a snapshot: 0x70D0E0 (passes it to 0x7055A0)
  and 0x9D74D0 (packs, then unpacks two copies of the body). Neither was
  traced (row 316).

## Wash and repair

- [D] `car_wash_message_handler` 0x656530 handles a message (vtable
  0xCC0F38, field `livery_id`, registered at 0x679C03). It:
  - zeroes the wash distance `+0x18`;
  - zeroes the dirt;
  - restores node health (`car_reset_node_health` 0x9BF620 →
    `deformation_clamp_node_bytes` 0x9A29C0).
  It keeps the snapshot and the terminal-damage count `+0x1c`.
- [D] The sender `car_wash_message_send` 0x4E26F0 is reached by a jump
  from 0x57FBF0, entry `+0x40` of vtable 0xCDA700. That vtable is built at
  0x57FB5C/0x57FB72 (outside a function), in 0x5A6A10 and in 0x5ABA00;
  0x5ABA00 is registered as a factory in the map at 0xE5BC88 by 0x5B37E0.
- [O] The screen is part of the finished game: the pages `view_vehicle_buttons`
  and `view_vehicle_buttons_nosale` of the player's own cars have a Wash pill
  (`system/states.bin`), which leads through `wash_vehicle_confirm` to
  `wash_vehicle`, a `StateWashVehicle` (`system/flow.bin`). [V, 27 December 2026] That state sends
  the message after a two-second notice; every team car has the pill, a listed one
  included. It does not belong to the cut repair mechanic
  ([CUT_CONTENT.md](CUT_CONTENT.md) 4.4).
  The port has it (`Career::wash_car`).

## The port

- [O] `grid_tools::career::data::Vehicle` reads the three maxima.
- [O] `grid_tools::career::carry` (`Carry`, `maintained`) keeps the wash
  distance and the terminal-damage count per owned car (`OwnedCar::carry`,
  saved on the `car` line; older saves read as a clean car) and computes the
  three levels with the 0x63D0B0 formula.
- [O] The career screen writes `[game] career_dirt` into the next race's
  profile for an own-team race with a team livery when the owned car has
  carried dirt. The race applies it (`Runtime::set_start_dirt`) only when
  the player wears the team livery and the model has a `livery_user`
  package, the port's equivalent of the `_user` livery test. A restart
  returns to the carried level.
- [O] In such a race, the race records the metres driven (integrated per
  simulation tick) in the result file. On accepting the result, the career
  adds them and a terminal-damage count (1 when the player's classification
  is not undamaged) to the owned car. Selling the car drops its wear; a
  purchase starts clean.
- [O] The deformation snapshot (row 144):
  - `grid_world::deformation_snapshot` ports `pack` (0x98A5E0) and
    `unpack` (0x9A73D0) byte for byte on the deformation descriptor (car
    `+0x2300`);
  - every career race run with the deformation body writes the packed body
    to the result file (`deformation <hex>`, `Runtime::deformation_snapshot`).
    On accepting the result, the career stores it on the owned car of that
    model (`Career::record_deformation`, `Carry::deformation`), whatever the
    livery, as 0x60F950 does. The save appends it as hex to the `car` line;
    older saves read as no snapshot. Selling drops it; a purchase starts
    without one;
  - the next race's profile gets `[game] career_damage = <hex>` for the
    owned car of the race's model, and the race restores it before the
    first tick in every runtime of the player car
    (`Runtime::apply_deformation_snapshot`; also the touge's second run). A
    race without the deformation body ignores it, as 0x63D380 does when the
    body is inactive (`deformation_active` 0x98A110);
  - [I] in place of the untraced follow-up calls, the port marks the body
    dirty as an impact does (the five bytes `+0xC7F0..+0xC7F4`), so the
    hull, the wheel state and the part smash rebuild from the restored
    nodes. A restart returns to the restored body (the restored state is
    the start state; reset re-arms the hull rebuild `+0xC7F2`).
  - The damage and detachment model is unchanged: the restore only sets
    node positions, node health and the fourth float, as the original.
- Not ported:
  - the scratch and dent scalars (no visible consumer);
  - the snapshot callers and follow-up calls listed above (rows 314-316).
- [I] Whether the original re-applies the carried dirt on a restart is not
  traced; the port does.

## Symbols

| Address | Name |
|---|---|
| 0x63D040 | `career_damage_carry_ctor` |
| 0x656F80 | `career_damage_carry_apply` |
| 0x5F87A0 | `load_vehicles_apply_carried_damage` |
| 0x615850 | `load_vehicles_task_update` |
| 0x63D380 | `car_apply_damage_snapshot` |
| 0x63D2B0 | `car_set_maintained_dirt_scratch_dent` |
| 0x622360 | `livery_history_get_or_add` |
| 0x4F8930 | `vehicle_history_find` |
| 0x5E9860 | `vehicle_history_copy_snapshot` |
| 0x5E98E0 | `vehicle_history_set_odometer_clear_snapshot` |
| 0x5E9890 | `vehicle_history_reset` |
| 0x5F22A0 | `vehicle_history_ctor` |
| 0x60F950 | `race_history_record_race` |
| 0x98A5E0 | `deformation_snapshot_pack` |
| 0x9A73D0 | `deformation_snapshot_unpack` |
| 0x98A110 | `deformation_active` |
| 0x98C960 | `mud_task_set_next_car_state` |
| 0x997480 | `car_set_maintained_scratch` |
| 0x9974A0 | `car_set_maintained_dent` |
| 0x9A29C0 | `deformation_clamp_node_bytes` |
| 0x9BF620 | `car_reset_node_health` |
| 0x5E96F0 | `livery_history_clear_wash_distance` |
| 0x5E96E0 | `livery_history_clear_wear` |
| 0x656530 | `car_wash_message_handler` |
| 0x4E26F0 | `car_wash_message_send` |
| 0xA7DB90 | `km_to_miles` |
| 0x832AA0 | `database_get_float` |
