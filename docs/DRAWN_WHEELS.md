# How the original draws a wheel in its arch

Row 665, log [F1796](../log/F1796.md). Read from the original's code [D]. Runs of the original confirmed the constants and the tyre at the arch of three cars at small travel, see "The original, seen"; no picture shows a wheel held at its limit.

## The placement (0x9FA6E0)

The physics moves a wheel along its suspension axis. The scene update 0x9FA6E0 places the drawn wheel apart from that; one number goes back to the physics ("What goes back" below):

1. **Travel.** `d = (wheel +0x40) + (wheel +0x44) - sway`. +0x44 lifts a wheel that hangs below the ground. `sway` is the way that the chassis motion matrix (car +0x10, [VEHICLE_CHASSIS](VEHICLE_CHASSIS.md)) moves the wheel's anchor along the body's up axis: the body is drawn with that sway, the wheel stays on the road.
   The matrix's own shift (car +0x40) stays out of it, see "On the road" below.
2. **Limit.** `d = min(d, limit)`: car +0x1F84 for a front wheel (`.csv` column 193), +0x1F88 for a rear one (column 356; empty or 0 takes the front's). An empty or 0 front value means 1000 m, no limit. The physical function 0x991160 answers the same limited height.
3. **Inwards.** The centre moves towards the car's middle by `|d| * a + d * d * b`.
4. **Lean.** The wheel leans about the car's length by `camber - c * d`, its top inwards when negative. `camber` is the wheel's own (+0xEC) and car +0x1320 front or +0x131C rear (columns 340 and 339).
5. **Wobble** (`0x9FBCB3`, [F2187](../log/F2187.md)). A damaged wheel's hub tilts by an angle that its damage gives it (car `+0xD1C0 + 0x18 * i`, written by `0x9C5B90`): `maxWobbleAngle` of the handling damage times the wheel's damage ramp. Standard.hdm: nothing below a wheel damage of 0.65, 0.0225 rad there, 0.225 rad (12.9 degrees) from 0.95 on; openwheeler.hdm starts at 0.013 and ends at 0.219 rad. The tilt is whole up to a spin of 2 rad/s and falls to a fifth at 30 rad/s (about 35 km/h). Its axis is the hub's upright axis turned about the axle by half the wheel's angle, so the wobble comes round once in two turns.
6. The rotations in order: spin, the bend of a damaged wheel (car `+0x1690 + 0x40 * i`), lean, wobble, steering yaw. All but the spin belong to the caliper node (part `0x33 + i`), the parent of disc, rim and tyre; every car model has it.

**On the road.** The chassis motion 0x9BE1E0 knows the same limits (car +0x13D0 and +0x13D4 are the properties 0x558 and 0x55C, the source of +0x1F84 and +0x1F88): when both wheels of an axle are above their limit it raises the drawn body by the excess (its shift, car +0x40), and tilts it when only one axle is. So the capped wheels rise with the body and stay on the road. The port drew that lift already, but not the cap, so its tyres rose twice. A single wheel over its limit, on a kerb, does sink into the road by its excess, in the original too.

`a, b, c` come in four sets: front up (car +0x12EC, column 291 on), front down (+0x12F8), rear up (+0x1304), rear down (+0x1310). Car +0xE78..+0x14D3 is a copy of the car's properties, so these are the properties 0x474..0x4A8.

14 cars have no limit on either axle (tra, c6r, ccg, 350, mop, cor, nsx, tch, cam, sky, lac, c65, df3, fmj). The others stop between 1 cm (r10) and 15 cm, the 911 at 5 cm; 50 cm or more (esp, gto, the rear of the bmw) never acts either. Inwards the wheels go by 0.2 to 0.8 of the travel.

## What goes back: a leaning wheel stands on its edge

The same function writes wheel `+0x140` (`0x9FD71F`) [D]. With the drawn wheel's axle in the car's frame, the bounds of the wheel node (part `0x2E + i`, `+0xD0` and `+0xE0`, along the axle from its own origin) and the radius `+0xE0` it takes how far the lower edge of the leaning wheel reaches down: `reach = radius * cos(lean) + edge * sin(lean)`. The value is `radius - reach`, so it is negative, and it is clamped to 1 m. A lost wheel keeps its last value. The axle is that of the caliper node: it does not turn with the spin, so a bent wheel holds the car at one height, and a wobbling one moves the car up and down once in two turns. The bounds count from the node's own origin, wherever the model has it: the Saleen's front rims lie 8.5 to 36 cm outside theirs and all rims of the 390 20 to 29 cm, so the Saleen's nose stands 4 mm lower instead of higher, the 390 4 mm behind and 10 mm in front [D]. The wheel node is that of the detail level the car shows at the moment, so the value moves by up to 1.5 mm with the level: in the chase views of a race LOD1, in the replay LOD0 [V]. The port takes LOD1 for every car at all times, so that the drive does not depend on the camera (authored).

The suspension reads it with the next road contact (`contact_material`: floor = floor + radius change - `+0x140`), so the car stands that much higher over a leaning wheel, and higher still as the wheel comes up into its arch and leans more.

- **Recorded [V].** Standing: the 911 -2.45 mm behind and -4.84 mm in front, the DBR9 -6.56 and -10.16 mm. Driving: down to -8.5 and -13.5 mm. With the lean of "The placement" and the bounds of LOD1 the formula gives these standing values to 0.01 mm, and with LOD0 the -2.40 and -5.14 mm of the 911 in the later part of the same recording. In the drives of both cars its middle error is 0.1 to 0.7 mm, with the body's sway taken only roughly.
- **The port left it at 0** until 29 December 2026: most cars sat 0.6 to 13 mm too low over its leaning wheels. Found on the BMW in a recording of San Francisco: at the recorded pose its springs came out 3 mm shorter behind and 6 mm shorter in front than recorded, at every speed. [F2184](../log/F2184.md).

## The original, seen

25 December 2026, two runs at Le Mans, 16 cars, the player in the spk and in the 911 (CAPTURE_BACKLOG row 46):

- **Memory [V].** The limits (spk 4 cm, 911 5 cm), the four sets of `a, b, c` (0.5, 0, 0.5 upwards, 0 downwards, both cars) and the lean at rest (spk -0.05 rear, -0.03 front; 911 -0.02 and -0.04) are the values of the `.csv` columns above. The physical travel does pass the limit: the player's 911 reached 7.0 cm in the second run, 10.7 cm in the first (a crash).
- **Picture [V].** The replay's camera beside the rear left wheel, on the straight, travel about 1 cm: the lower rear part of the spk's tyre stands outside the arch edge, and the 911's tyre covers the front edge of its arch with a dark gap above. The port shows the same from a similar place.

26 December 2026, two more runs at Le Mans, the player in the 911 and in the dbr, slalom on the straight, the replay filmed from fixed cameras beside each axle, the wheel's travel recorded with every picture:

- **Picture [V].** The 911 at a steady 1.4 cm rear left and 1.3 cm front left, beside the port's 911 with its wheels set to the same travel: tyre, arch edge and gap look the same. Compared by eye; only the port's depth is measured.
- **Picture [V].** The dbr's rear left wheel at 1.8 to 2.1 cm, the port's at 2.1 cm: in both the tyre stands at the arch edge and hides a thin strip of it. The probe finds that strip too, 2 cm deep, a few square centimetres.
- **Picture [O].** The dbr's front left tyre goes under the wing with its top and does not cut through, while its travel jumps from 2.6 to 4.1 cm (limit 4 cm). The wheel is steered and the travel changes within the picture's own time, so this is no comparison.
- **Not seen:** the 911 at its limit of 5 cm. A bend on the straight lifts its wheels by 1 to 3 cm. The deep case rests on the code and the constants in memory.

**The nodes' places [D].** The `.ned` values `m_*_x_from_pivot` and `m_*_wheel_*_offset_from_disc` / `_caliper` (car +0x1074 to +0x10A0) put the origins of the wheel, disc and caliper nodes at the wheel's centre less an offset along the axle. The port's models carry the same offsets (911: 2.0 cm rear, 1.5 cm front), so nothing is missing or counted twice.

**The replay's steps [V].** The original's replay stores the travel in steps of about 0.9 cm (`-1 m + k * (limit + 1 m) / 127`), so a replay picture fixes its travel only to that step.

**What made our wheels look deep [V].** With travel, light and grading equal, wheel and arch look alike in both programs. Two other things differed: the motion blur smeared the rim's ring ([WHEEL_BLUR](WHEEL_BLUR.md)), and in bends the body leaned two to three times too far ([WORLD_BODY_ADVANCE](WORLD_BODY_ADVANCE.md) "A car body ends on the suspension's pose"). Both are corrected. In pictures lined up on the bodywork the 911's rear wheel stands where the original's does, to 0.2 cm (F1978, row 890). A first comparison found it about a centimetre lower, because the test camera was measured from the body's origin and the original's from the model's origin, 0.25 m lower. Test pictures need `--graphics enhanced --grade track`, or they are darker than the game.

## Port

`Runtime::wheels` stays the physical pose. `Runtime::drawn_wheels` (`source_vehicle.rs`) gives the placement above with `WheelLook`, the car's constants. The player, the opponents, their calipers and discs, the first frame, the drift stage's rival and the temporal filter draw it, on every frame between two ticks as well: body and wheel take the sway of the same tick. A lost wheel's body starts from the physical pose, as before. Tyre marks and smoke keep the physical wheel, as in the original: the limit has no other reader in use (0x991160 has no caller).

**Replay.** The replay drew its cars at the physical pose, without the body's roll and lift. Each frame now holds the drawn body's up axis and lift and each wheel's road travel, and every drawing user (body, wheels, lights, shadow, reflections, flames, driver's view) reads `Car::drawn_pose`. Marks, smoke and collision sounds keep the physical pose.

## Measured

`grid-wheel-arch` (crate grid-probes) races AI cars without a window and compares, every seventh tick, the outermost surface of the drawn tyre with the outermost body panel at the same place, seen from the side. Undamaged cars, Donington, 9000 ticks. "Out" is the largest depth in centimetres that the tyre stands outside a panel, with the wheel; "share" is the part of the samples with more than 5 mm on the car's worst wheel. Negative: always inside.

The first version of the probe (F1796) found fewer: its cells of 1 cm kept only the outermost point, so a sloping wing hid a tyre that came out by less than the slope across a cell, its tyre had gaps between the mesh's rings, and it moved the wheel straight up instead of along the leaning suspension axis. The cells are 4 mm now, the outline is filled, the axis is the car's. The table replaces the first one. It also has the corrected body pose ([F1967](../log/F1967.md)).

A steered front tyre leaves its arch by design, and some models carry the tyre outside at rest (b06, tra, lam, cre: 1.5 to 3 cm), so the shares are not all faults.

| car | limit front / rear (cm) | upright, full travel: out | share % | as the original: out | share % |
|---|---|---|---:|---|---:|
| lam | 1.5 / 10.0 | 6.5 FL | 96.2% | 3.6 FL | 89.1% |
| b06 | 2.5 / 3.0 | 7.2 FR | 93.9% | 4.2 FR | 94.8% |
| rx7 | 8.0 / 12.5 | 7.5 RL | 91.2% | 2.8 RL | 93.7% |
| cre | 2.0 / 4.0 | 5.8 FL | 90.7% | 3.7 RL | 88.9% |
| tra | - / - | 4.8 RL | 84.6% | 4.8 RL | 84.6% |
| spk | 4.0 / 4.0 | 8.4 FL | 75.3% | 6.8 FL | 70.8% |
| je4 | 4.0 / 5.0 | 7.1 FR | 71.6% | 4.6 FR | 80.7% |
| c6r | - / - | 5.2 RR | 61.8% | 1.7 RL | 51.9% |
| zon | 6.0 / 10.0 | 5.9 RR | 45.7% | 2.4 RL | 51.2% |
| stk | 5.0 / 5.0 | 9.1 FL | 37.1% | 2.5 RR | 15.8% |
| lc7 | 4.0 / 4.0 | 5.3 FR | 25.5% | 2.0 FR | 15.2% |
| ccg | - / - | 4.5 FR | 20.6% | 3.0 FL | 12.7% |
| s15 | 6.0 / - | 4.6 FL | 19.3% | 1.3 FR | 0.7% |
| sal | 3.0 / - | 3.4 FL | 15.8% | 1.5 FL | 0.7% |
| 911 | 5.0 / 5.0 | 3.7 FL | 14.1% | 2.4 FR | 1.8% |
| dbr | 4.0 / - | 6.6 RR | 12.3% | 2.4 RR | 33.0% |
| 350 | - / - | 4.2 FR | 11.7% | 4.7 FR | 15.0% |
| mop | - / - | 5.6 FL | 11.3% | 2.3 FL | 0.2% |
| esp | 50.0 / 50.0 | 4.6 RL | 10.2% | 1.8 FR | 0.3% |
| ccx | 8.0 / 8.0 | 2.4 RR | 9.2% | 0.7 RR | 0.5% |
| imp | 10.0 / 10.0 | 3.9 FL | 8.8% | -0.2 FL | 0.0% |
| soa | 5.0 / 5.0 | 6.6 FL | 8.0% | 2.5 FL | 0.8% |
| cha | 10.0 / - | 5.9 FR | 7.5% | 4.5 FR | 1.2% |
| r10 | 1.0 / 1.0 | 4.4 FL | 6.2% | -1.4 FR | 0.0% |
| b05 | 4.0 / 5.0 | 3.7 RL | 5.3% | 1.7 RR | 15.8% |
| cor | - / - | 2.7 FL | 5.3% | -1.5 FL | 0.0% |
| 787 | 3.0 / 3.0 | 3.5 RR | 5.1% | 1.1 RL | 24.1% |
| bos | 10.0 / - | 4.6 FR | 4.8% | 1.4 FL | 0.2% |
| nsx | - / - | 5.5 RR | 4.8% | 2.6 RL | 16.2% |
| 390 | 5.0 / 7.0 | 4.9 FR | 3.2% | 2.0 FL | 0.6% |
| ply | 10.0 / - | 4.7 FL | 2.9% | 3.3 FL | 0.2% |
| vip | 6.0 / - | 5.1 FL | 2.4% | 3.9 FL | 6.6% |
| gto | 100.0 / 100.0 | 5.6 FL | 2.3% | 0.8 FL | 0.2% |
| sup | 10.0 / 10.0 | 3.5 FL | 2.2% | 0.9 FL | 0.2% |
| c5r | 3.0 / 15.0 | 4.1 FL | 1.6% | -0.3 RR | 0.0% |
| tch | - / - | 3.5 FL | 1.6% | 2.9 FL | 0.3% |
| sky | - / - | 2.0 FR | 1.5% | -0.0 FR | 0.0% |
| bmw | 5.0 / 50.0 | 6.6 RR | 1.2% | 2.6 RR | 9.1% |
| gtr | 10.0 / 10.0 | 2.3 FR | 1.2% | 2.2 FL | 0.1% |
| cam | - / - | 3.1 FR | 1.0% | 0.9 FL | 0.2% |
| c65 | - / - | -1.4 FR | 0.0% | -3.8 RL | 0.0% |
| df3 | - / - | open | 0.0% | open | 0.0% |
| fmj | - / - | open | 0.0% | open | 0.0% |
| lac | - / - | 0.3 RR | 0.0% | -0.6 RL | 0.0% |

Cars with a wheel through a panel in at least 1 % of the samples:

| run | > 5 mm, upright | > 5 mm, as the original | > 15 mm, upright | > 15 mm, as the original | deepest value falls on |
|---|---:|---:|---:|---:|---|
| Donington, 9000 ticks | 40 | 21 | 33 | 17 | 40 of 42 |
| San Francisco, 9000 ticks | 42 | 32 | 41 | 21 | 41 of 42 |
| Donington, dented cars | 40 | 23 | 35 | 18 | 39 of 42 |
| Donington, body detail level 1, 3000 ticks | 38 | 25 | 36 | 20 | 40 of 41 |

It rises on 350 4.2 to 4.7 cm (Donington), tch 2.5 to 2.9 cm (Donington). The 911: 3.7 to 2.4 cm at Donington, 10.9 to 3.8 cm in San Francisco, the bumpiest track; there also bos 13.8 to 5.2, s15 15.4 to 4.7, r10 9.0 to inside.

For the dented cars one car rams the others and the panels follow their dents. A dent that pushes the panel in uncovers more of the tyre. Loose or lost panels are counted as in place, so they are not covered by this number. Cars show detail level 1 (`GRID_WHEEL_ARCH_LOD=1`) from 20 m on; there 3 cm are about two pixels on a screen of 1080 lines.

**Depth in the road.** The probe also takes the drawn tyre's depth in the surface under it. Per car, its worst wheel:

| | Donington | San Francisco |
|---|---|---|
| deepest, any car | 4.8 cm (stk) | 14.3 cm (spk) |
| cars with a wheel deeper than 3 cm in at least 1 % of the samples | 1 (stk: up to 1.9 %) | 10 (lam, r10, b06, stk, cre, 911, c5r, vip, bmw, spk: up to 1.7 %) |
| cars with a wheel deeper than 1 cm in at least 5 % | 4 | 3 |
| 911, deepest | 2.1 cm (physical 3.0) | 11.0 cm (physical 6.4) |

These are the moments when one wheel alone is past its limit: a kerb, a crest, the outer wheel of a low race car. The original's code has the same rule (the lift needs both wheels of the axle), so the port keeps it; no picture of the original shows such a moment (CAPTURE_BACKLOG row 46).
