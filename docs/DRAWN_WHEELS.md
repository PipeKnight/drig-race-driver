# How the original draws a wheel in its arch

Row 665, log [F1796](../log/F1796.md). Read from the original's code [D]. A run of the original confirmed the constants and the tyre at the arch of two cars at small travel, see "The original, seen"; no picture shows it past a limit.

## The placement (0x9FA6E0)

The physics moves a wheel along its suspension axis. The scene update 0x9FA6E0 places the drawn wheel apart from that, and nothing goes back to the physics:

1. **Travel.** `d = (wheel +0x40) + (wheel +0x44) - sway`. +0x44 lifts a wheel that hangs below the ground. `sway` is the way that the chassis motion matrix (car +0x10, [VEHICLE_CHASSIS](VEHICLE_CHASSIS.md)) moves the wheel's anchor along the body's up axis: the body is drawn with that sway, the wheel stays on the road.
   The matrix's own shift (car +0x40) stays out of it, see "On the road" below.
2. **Limit.** `d = min(d, limit)`: car +0x1F84 for a front wheel (`.csv` column 193), +0x1F88 for a rear one (column 356; empty or 0 takes the front's). An empty or 0 front value means 1000 m, no limit. The physical function 0x991160 answers the same limited height.
3. **Inwards.** The centre moves towards the car's middle by `|d| * a + d * d * b`.
4. **Lean.** The wheel leans about the car's length by `camber - c * d`, its top inwards when negative. `camber` is the wheel's own (+0xEC) and car +0x1320 front or +0x131C rear (columns 340 and 339).
5. The rotations in order: spin, lean, steering yaw.

**On the road.** The chassis motion 0x9BE1E0 knows the same limits (car +0x13D0 and +0x13D4 are the properties 0x558 and 0x55C, the source of +0x1F84 and +0x1F88): when both wheels of an axle are above their limit it raises the drawn body by the excess (its shift, car +0x40), and tilts it when only one axle is. So the capped wheels rise with the body and stay on the road. The port drew that lift already, but not the cap, so its tyres rose twice. A single wheel over its limit, on a kerb, does sink into the road by its excess, in the original too.

`a, b, c` come in four sets: front up (car +0x12EC, column 291 on), front down (+0x12F8), rear up (+0x1304), rear down (+0x1310). Car +0xE78..+0x14D3 is a copy of the car's properties, so these are the properties 0x474..0x4A8.

14 cars have no limit on either axle (tra, c6r, ccg, 350, mop, cor, nsx, tch, cam, sky, lac, c65, df3, fmj). The others stop between 1 cm (r10) and 15 cm, the 911 at 5 cm; 50 cm or more (esp, gto, the rear of the bmw) never acts either. Inwards the wheels go by 0.2 to 0.8 of the travel.

## The original, seen

25 December 2026, two runs at Le Mans, 16 cars, the player in the spk and in the 911 (CAPTURE_BACKLOG row 46):

- **Memory [V].** The limits (spk 4 cm, 911 5 cm), the four sets of `a, b, c` (0.5, 0, 0.5 upwards, 0 downwards, both cars) and the lean at rest (spk -0.05 rear, -0.03 front; 911 -0.02 and -0.04) are the values of the `.csv` columns above. The physical travel does pass the limit: the player's 911 reached 7.0 cm in the second run, 10.7 cm in the first (a crash).
- **Picture [V].** The replay's camera beside the rear left wheel, on the straight, travel about 1 cm: the lower rear part of the spk's tyre stands outside the arch edge, and the 911's tyre covers the front edge of its arch with a dark gap above. The port shows the same from a similar place.
- **Not seen:** a front wheel, a wheel past its limit, a hard bend from the side, a kerb. Moments past a limit are in the memory samples only.

## Port

`Runtime::wheels` stays the physical pose. `Runtime::drawn_wheels` (`source_vehicle.rs`) gives the placement above with `WheelLook`, the car's constants. The player, the opponents, their calipers and discs, the first frame, the drift stage's rival and the temporal filter draw it, on every frame between two ticks as well: body and wheel take the sway of the same tick. A lost wheel's body starts from the physical pose, as before. Tyre marks and smoke keep the physical wheel, as in the original: the limit has no other reader in use (0x991160 has no caller).

**Replay.** The replay drew its cars at the physical pose, without the body's roll and lift. Each frame now holds the drawn body's up axis and lift and each wheel's road travel, and every drawing user (body, wheels, lights, shadow, reflections, flames, driver's view) reads `Car::drawn_pose`. Marks, smoke and collision sounds keep the physical pose.


## Measured

`grid-wheel-arch` (crate grid-probes) races AI cars without a window and compares, every seventh tick, the outermost surface of the drawn tyre with the outermost body panel at the same place, seen from the side. Undamaged cars, Donington, 9000 ticks. "Out" is the largest depth in centimetres that the tyre stands outside a panel, with the wheel; "share" is the part of the samples with more than 5 mm on the car's worst wheel. Negative: always inside.

A steered front tyre leaves its arch by design, and some models carry the tyre outside at rest (tra, spk, cre, lam, rx7, je4: 1 to 3 cm), so the shares are not all faults.

| car | limit front / rear (cm) | upright, full travel: out | share % | as the original: out | share % |
|---|---|---|---:|---|---:|
| tra | - / - | 2.7 RL | 97.1% | 2.7 RL | 97.1% |
| spk | 4.0 / 4.0 | 7.2 FL | 93.3% | 5.2 FL | 82.9% |
| lam | 1.5 / 10.0 | 4.7 FL | 91.1% | 2.2 FL | 17.6% |
| rx7 | 8.0 / 12.5 | 6.3 FL | 89.6% | 1.9 FL | 24.7% |
| b06 | 2.5 / 3.0 | 4.5 FL | 76.8% | 2.2 FL | 24.6% |
| cre | 2.0 / 4.0 | 4.7 FL | 75.5% | 2.5 FR | 53.0% |
| je4 | 4.0 / 5.0 | 5.5 FR | 74.6% | 3.3 FL | 29.6% |
| dbr | 4.0 / - | 4.2 RL | 66.4% | 1.4 RL | 79.3% |
| zon | 6.0 / 10.0 | 2.4 RL | 41.2% | 0.3 RL | 0.0% |
| stk | 5.0 / 5.0 | 6.8 FR | 37.8% | 1.5 RL | 2.0% |
| lc7 | 4.0 / 4.0 | 4.1 FL | 34.5% | 0.9 FR | 0.3% |
| s15 | 6.0 / - | 7.8 FL | 18.8% | 2.7 FL | 1.0% |
| 787 | 3.0 / 3.0 | 2.2 RL | 18.5% | 0.6 RL | 3.0% |
| 911 | 5.0 / 5.0 | 3.7 FR | 13.6% | 1.3 FR | 0.5% |
| sal | 3.0 / - | 4.0 FR | 10.6% | 2.5 FL | 1.3% |
| c6r | - / - | 2.3 RL | 9.9% | -0.9 RL | 0.0% |
| esp | 50.0 / 50.0 | 5.4 FL | 9.8% | 1.9 FL | 0.3% |
| r10 | 1.0 / 1.0 | 2.7 FL | 7.7% | -0.9 FL | 0.0% |
| imp | 10.0 / 10.0 | 3.7 FL | 7.2% | 0.5 FL | 0.1% |
| cha | 10.0 / - | 6.0 FL | 5.6% | 4.3 FL | 0.9% |
| 350 | - / - | 4.7 FL | 5.0% | 4.1 FR | 1.8% |
| ccg | - / - | 2.3 FR | 4.8% | 1.1 FR | 0.3% |
| mop | - / - | 5.2 FL | 4.6% | 0.8 FL | 0.2% |
| soa | 5.0 / 5.0 | 6.0 FR | 4.5% | 2.3 FL | 0.7% |
| 390 | 5.0 / 7.0 | 2.3 FL | 4.4% | 1.6 FL | 0.4% |
| bos | 10.0 / - | 7.2 FL | 4.2% | 2.7 FL | 0.7% |
| gto | 100.0 / 100.0 | 5.2 FL | 3.3% | -0.2 FL | 0.0% |
| cor | - / - | 3.0 FL | 2.5% | -0.9 FR | 0.0% |
| ply | 10.0 / - | 4.7 FR | 2.4% | 2.8 FR | 0.7% |
| bmw | 5.0 / 50.0 | 4.1 RL | 2.3% | 0.9 FR | 4.2% |
| nsx | - / - | 3.0 RL | 2.0% | 0.6 RL | 2.2% |
| tch | - / - | 3.1 FL | 1.2% | 1.0 FL | 0.2% |
| c5r | 3.0 / 15.0 | 3.0 FL | 1.2% | -0.7 FL | 0.0% |
| sup | 10.0 / 10.0 | 2.4 FL | 0.8% | -0.3 FL | 0.0% |
| vip | 6.0 / - | 2.1 FR | 0.8% | 1.1 FR | 0.1% |
| gtr | 10.0 / 10.0 | 0.9 FL | 0.3% | 0.1 FL | 0.0% |
| cam | - / - | 0.9 FL | 0.2% | -1.1 FL | 0.0% |
| ccx | 8.0 / 8.0 | 0.7 FL | 0.2% | 1.2 FL | 0.1% |
| sky | - / - | 0.6 FL | 0.1% | -0.6 FL | 0.0% |
| lac | - / - | 0.2 RL | 0.0% | -2.1 RR | 0.0% |
| b05 | 4.0 / 5.0 | 0.2 RL | 0.0% | -2.3 RL | 0.0% |
| c65 | - / - | -3.3 FL | 0.0% | -5.1 FL | 0.0% |
| df3 | - / - | open | 0.0% | open | 0.0% |
| fmj | - / - | open | 0.0% | open | 0.0% |

At least 1 % of the samples deeper than 5 mm: 33 cars before, 15 with the original's placement. The deepest value falls on 40 cars, stays on tra, rises by 5 mm on ccx; df3 and fmj have open wheels.

San Francisco, the bumpiest track, same length: 40 cars before, 21 now; the deepest value falls on 41 cars and rises on none (911 7.1 to 3.3 cm, bos 11.4 to 3.2, s15 8.2 to 2.6, r10 7.5 to inside).

Dented cars (`dents`: one car rams the others on Donington, the panels follow their dents): 34 cars before, 19 now, the 911 3.8 to 2.2 cm. A dent that pushes the panel in uncovers more of the tyre, r10 up to 2.2 cm. Loose or lost panels are counted as in place, so they are not covered by this number.

**Depth in the road.** The probe also takes the drawn tyre's depth in the surface under it. Per car, its worst wheel:

| | Donington | San Francisco |
|---|---|---|
| deepest, any car | 5.9 cm (stk) | 11.4 cm (lam) |
| cars with a wheel deeper than 3 cm in at least 1 % of the samples | 4 (r10, cre, stk, lam: up to 2.0 %) | 8 (lam, cre, r10, spk, c5r, stk, b05, 390: up to 2.5 %) |
| cars with a wheel deeper than 1 cm in at least 5 % | 5 | 4 |
| 911, deepest | 3.0 cm (physical 3.6) | 8.2 cm (physical 5.3) |

These are the moments when one wheel alone is past its limit: a kerb, a crest, the outer wheel of a low race car. The original's code has the same rule (the lift needs both wheels of the axle), so the port keeps it; no picture of the original shows such a moment (CAPTURE_BACKLOG row 46).

The numbers are for the full-detail body (LOD0). `GRID_WHEEL_ARCH_LOD=1` measures the next level, which cars show from 20 m on; there 3 cm are about two pixels on a screen of 1080 lines. Donington, 3000 ticks at that level: 36 cars before, 11 now.
