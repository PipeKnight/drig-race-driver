# AI cars steer unassisted

22 December 2026, Claude Code. Why the port's AI cars turned about 40 % less than the original's on
the same inputs ([FIRST_CORNER_LIVE](FIRST_CORNER_LIVE.md) §20), and the fix (F1696). Labels:
**[V]** read in the disassembly, **[O]** observed in a capture of the original, **[V port]**
measured in the port, **[I]** interpretation.

## 1. The original

The steering stage `9B3110` has two branches, chosen by the vehicle's byte +0xE6C
([DRIVING_ASSISTS_RESEARCH](DRIVING_ASSISTS_RESEARCH.md) §2.4, [STEERING](STEERING.md)):

| +0xE6C | who | steering |
|---|---|---|
| 1, assisted | a human on keyboard or pad | the usable lock is cut to +0xE70 / speed (never below +0xE5C), with a dead zone, a slew limit and command shaping |
| 0, unassisted | a human on a wheel | the command times the full lock +0xE54 |

- `828670` copies the byte from the controller record (+0x1F) to the vehicle every frame, for every
  controller (`828AEA`, `828AED`) [V].
- The race AI fills its record in `794310`: +0x1F = 0 (`794432`) and gearbox mode 3 (`794436`) [V].
  So an AI car is in the second row.
- The wheel's command shaping in `828670` (`8288A9`..`8288D7`) needs a human's analog controller. An AI
  command is not shaped [V].
- Capture of 12 December 2026 (Milan 0, 12 cars, [AI_LIVE_ROWS_2026_12](AI_LIVE_ROWS_2026_12.md)):
  +0xE6C is 1 for the player's car and 0 for each of the three AI cars checked. +0xE70 is 14 for all of
  them, so an assisted car would keep 14/40 = 35 % of its command at 40 m/s [O].

## 2. The port before

`Assists::ai` gave AI cars the keyboard class, after a research note that named two other
controllers (`6E2A90`, `91DF40`) as the AI's (F1236). The AI's steering law `77AC50` was right. The car
then cut its command by speed: harmless in a hairpin, a factor of three at 40 m/s and four at 55 m/s.

## 3. The fix

`Runtime::stage_driver` (`crates/grid-tools/src/source_vehicle/assists.rs`) writes +0xE6C every tick, as
`828670` does: 0 while the car has an AI packet, otherwise the player's device class. The wheel shaping
runs only for a human's wheel. It covers every car with AI controls: opponents, the autopilot in
the player's slot, Touge, the soak and the headless runner. A car held on the grid and the scripted
pursuit car have no AI packet and stay as they were.

## 4. Measurement

Both sides use the same private skill table (`ai-driver-characteristics.tsv`), the race manager and
breakable props. "Before" is main with the suspension travel cap (F1675), "after" adds only this fix.
Seeds, routes and cars are the same.

**Against the original [O].** Milan 0, the field of the 12 December capture (AI cars only):

| | \|steer\| above 0.05 | 0.15 | 0.3 | 0.5 | 0.8 | 0.97 |
|---|---:|---:|---:|---:|---:|---:|
| original | 0.513 | 0.163 | 0.052 | 0.017 | 0.004 | 0.002 |
| port before | 0.876 | 0.594 | 0.259 | 0.104 | 0.033 | 0.019 |
| port after | 0.509 | 0.145 | 0.042 | 0.013 | 0.004 | 0.002 |

Path curvature per unit of steering command, by speed (m/s):

| | 20 | 24 | 28 | 32 | 36 | 40 | 44 | 48 | 52 | 56 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| original | .0857 | .0780 | .0724 | .0652 | .0546 | .0507 | .0453 | .0423 | .0350 | .0350 |
| port before | .0598 | .0500 | .0397 | .0305 | .0239 | .0209 | .0168 | .0147 | .0125 | .0116 |
| port after | .0797 | .0786 | .0791 | .0664 | .0577 | .0507 | .0458 | .0423 | .0373 | .0340 |

**Losses [V port].** A loss is a car out of the race (retired, disqualified, or under half the
field's median distance) or a stall (above 10 m/s, then below 3 m/s; the car often drives on).

| matrix | runs | lost before | after | out before | after | contacts before | after |
|---|---:|---:|---:|---:|---:|---:|---:|
| solo, 8 cars on 88 lap routes, seed 0 | 704 | 180 | 6 | 65 | 0 | - | - |
| first corners: 13 routes, 10-12 cars, seeds 0-5 | 234 | 386 | 61 | 52 | 0 | 569,901 | 481,848 |
| 911, Spyker and C6R solo on 3 routes, seeds 0-7 | 72 | 30 | 0 | 4 | 0 | - | - |
| Milan, 6 routes, 12 cars, seeds 0-2 | 18 | 94 | 12 | 19 | 3 | 125,305 | 100,585 |
| San Francisco 1, 12 pro-tuned cars, 3 laps, seeds 0-5 | 6 | 65 | 41 | 25 | 0 | 28,209 | 42,779 |

The solo matrix is 736 runs; the runner refuses 32 of them (Yokohama Docks 3-6).

Both sides of that table lack F1667 (ranking by gates), which changes the 10-12 car starts by itself. With F1667 on
both sides, and with the other AI changes that landed together with the steering class (rows 261-263, 265, 266,
302-304, 389):

| set | runs | cars lost | out of the race | contacts |
|---|---:|---:|---:|---:|
| first corners, 10-12 cars, seeds 0-5 | 234 | 404 -> 51 | 59 -> 1 | 581,601 -> 535,027 |
| 8 cars alone on 88 lap routes, seed 0 | 704 | 181 -> 10 (all the stock car) | 65 -> 0 | - |
| 911, Spyker and C6R alone, seeds 0-7 | 72 | 30 -> 0 | 4 -> 0 | - |
| Milan, 12 cars, seeds 0-2 | 18 | 94 -> 2 | 19 -> 0 | 125,305 -> 136,665 |
| San Francisco 1, 12 Pro Tuned cars, 3 laps, seeds 0-5 | 6 | 65 -> 34 | 25 -> 2 | 28,209 -> 40,294 |

| solo car | lost before | after | ticks in Recovery before | after | best lap, mean change |
|---|---:|---:|---:|---:|---:|
| 911 | 48 | 0 | 70,308 | 4,121 | -3.3 % |
| LC70 | 42 | 0 | 37,192 | 3,318 | -3.5 % |
| R10 | 34 | 0 | 23,398 | 3,596 | -2.8 % |
| stock car | 28 | 6 | 31,580 | 8,294 | -2.2 % |
| C6R | 24 | 0 | 26,863 | 4,983 | -1.8 % |
| Spyker | 4 | 0 | 7,418 | 5,492 | -0.5 % |
| BMW, Lacetti | 0 | 0 | 8,077 | 6,912 | -0.1 % |

Fast, grippy cars gained most, because the assisted lock is cut in proportion to speed. The touring
cars hardly changed, which is why the Lacetti and BMW comparisons never showed the cause.

**What is left.** First corners: FIRST_CORNER_LIVE §25. The six solo losses are all the stock car, which
spins under full throttle at 28-45 m/s (own backlog row).
