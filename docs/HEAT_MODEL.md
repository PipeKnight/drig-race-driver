# Tyre temperature and brake fade: two extras

Model of 30 and 31 December 2026 for the owner's requests Q37 (brake fade) and Q38 (tyre temperature) in
[OWNER_QUEUE.md](OWNER_QUEUE.md). Both are DRIG extras and **off by default**. Off, a race is bit-identical to the
original handling, because the code that writes the two words is never reached.

## 1. What the original has

- **Tyres: a warm-up index that does nothing.** Each wheel's +0x11C runs from 0 to 1 with cornering, braking and speed.
  With body byte +0xB12 set, grip would be 85 % at 0 and 100 % at 1; no code that sets the byte is known
  ([WHEEL_HISTORY.md](WHEEL_HISTORY.md)). There is no overheating.
- **Brakes: a disc temperature that only glows.** Each wheel's +0x13C moves towards 650 °C while braking and back to
  20 °C with a time constant of 3 s ([VEHICLE_POST_FORCE.md](VEHICLE_POST_FORCE.md)). No brake force reads it. It is far
  too quick for fade: a real disc keeps the heat of one corner until the next.
- **No compound data.** `tyreGrip.csv` holds 100 % in every cell ([TYRE_TABLE.md](TYRE_TABLE.md)); the car files have a
  grip factor per axle, but no temperature and no tyre type.

So both temperatures are new states of the port, and the original's two fields keep their old jobs (the glow included).

## 2. Model

`crates/grid-tools/src/heat.rs`, plain arithmetic, no table files. After each physics step a car with the extras reads what
its wheels did (load, tyre force, sliding speed, brake torque, wheel speed) and moves its temperatures by 16 ms.

**Tyre**, two layers per wheel: the surface (2 mm) and the bulk (10 mm).

| Heat | Into | Rule |
|---|---|---|
| Sliding | surface | 30 % of force x sliding speed; the road, the better conductor, takes the rest |
| Bending | bulk | 0.5 % of load x speed, 0.2 % of tyre force x speed |
| Road | out of the surface | through the contact patch (load / 2 bar), 4000 W/(m² K), road at 30 °C |
| Air | out of the surface | 10 + 3 x speed W/(m² K) over the tread, air at 20 °C |
| Smoke | out of the surface | above 180 °C: 2000 W/(m² K) over the tread, so a burnout levels off near 200 °C |
| Inside | surface to bulk | 200 W/(m² K) |

Cold grip follows the mean of both layers, because warming up takes the whole tyre. Overheating follows the surface: a
slide heats it in seconds, and it cools as fast. The disc is one lump: 95 % of the brake power goes in, air and radiation
take it out.

| Class | Series of the game's database | Best grip | Grip at 20 °C | Pads: full from | fade from | a third lost at |
|---|---|---|---|---|---|---|
| Race | touring, GT1, GT2, Le Mans, prototype, open wheel | 70-95 °C | 72 % | 250 °C (85 % cold) | 700 °C | 950 °C |
| Sport | Pro Tuned, GT Club, Prestige, and cars in no series | 60-80 °C | 80 % | 150 °C (90 % cold) | 550 °C | 800 °C |
| Road | Pro Muscle | 45-80 °C | 85 % | 100 °C (95 % cold) | 450 °C | 700 °C |
| Drift | Drift Battle | 40-130 °C | 90 % | 150 °C (90 % cold) | 550 °C | 800 °C |

Above its best range a tyre loses 0.6 % of its grip per K of surface, never more than 30 %. Pads never fall below 40 %. At
the start of a race the tyres are 30 % of the way from the air to their best, the discs 60 %. No factor is ever above 1.

The drift cars have a class of their own: their grip in the game's files is already that of a warm, sliding tyre. They start
with warm tyres and discs, as drivers spin the tyres against the brakes before a run.

**Where it acts.** Two words per wheel: grip +0xE4 and brake torque +0x108. Only the car's construction writes them, and
only the tyre and the brake formula read them. Assists, damage, flat tyres and surfaces multiply as before, and Braking
Assist sees the changed grip. The handbrake takes its force from the rear brake torque, so it fades too.

**Sources.** Structure and air cooling of the tyre: Harsh and Shyrokau, *Tire Model with Temperature Effects for Formula
SAE Vehicle*, Applied Sciences 2019, 9(24), 5328 (CC BY 4.0); the same three-body idea in Ozerem and Morrey (Oxford
Brookes). Working ranges: Toyo R888R 71-104 °C, Hoosier R7 82-93 °C and RCES 71-116 °C (makers' pages). Brakes: A. Neys,
*In-Vehicle Brake System Temperature Model*, Chalmers 2012: at least 93 % of the heat goes into the disc, cooling grows
linearly with speed, ordinary pads bite best near 400 °C, and new road pads needed half as much pressure again on a long
descent. Racing pads: Hawk DTC-60, best 371-593 °C, fading near 927 °C. Cold road tyres: 33 % below their best on a test
bench (Alcázar Vargas et al. 2022, Sensors 22, 6380, CC BY 4.0), 10 % on another tyre (Singh and Sivaramakrishnan, arXiv
2305.18422). A drift car's sliding rear tyres lose 0.4 % per K from 30 °C on (Kobayashi et al., arXiv 2407.12989). Wheelspin:
a thermal camera saw the tread at 160 °C after five seconds
([TechSpot](https://www.techspot.com/news/68498-watch-burnout-viewed-thermal-camera.html)). No figure was found for the grip of
a tyre at 120-150 °C, of a racing tyre at 20 °C or of a smoking tyre, nor for the temperature at which a burnout levels off. The grip values of the table are AUTHORED
within these limits, and the 0.6 % per K is half as much again as the measured one, so that the player feels it.
Everything else (layers, heat transfer to the road, disc mass per brake torque, the shape of the curves) is AUTHORED and
tuned on the laps of section 3. No code was taken from anywhere.

## 3. Results (31 December 2026)

One AI car or a field in the race tool, on the Linux server.

- **Off:** a 12-car race of 3,000 ticks gives the same trace as the build before the extras, and a test compares every
  vehicle and body word of a single car after 400 ticks.
- **Repeated stops, 45 to 12 m/s, brakes on** (metres at the 1st, 10th and 18th stop; off: the same car at the 18th):
  lac 58.0, 53.9, 54.0 (54.0); sky 48.2, 46.8, 54.9 (47.5); cha 59.2, 65.4, 79.2 (58.9); gtr 56.9, 60.7, 84.2 (56.9).
  Discs that start at 700 °C give lac 54.0, sky 56.6, cha 79.2 and gtr 79.3 m at the first stop.
- **Faded brakes make two heavy cars 0.3 s a lap faster** (cha at Donington, gtr at Istanbul, both at 80 % brake torque), and
  the reason is the driver, not the model. No wheel locks with or without fade. With full brakes the driver reaches his
  corner speed early and is back on the throttle too slow; with faded ones he arrives 1 to 3 m/s faster at the same place,
  and the corner still holds. He leaves a reserve that the original's driving has too, so nothing was changed.

### How strong the tyre extra is

The owner saw a first draft on 31 December 2026 ("hardly noticeable") and asked for a stronger one. Four strengths and the
draft in the same tests, against the extra off. "Cold" starts at 20 °C, "hot" at 150 °C. Turn: the wheel fully turned for a
second at 30 m/s, peak sideways acceleration. Stop: 45 to 2 m/s, the first one. Laps at Donington.

| Car | | Draft | Gentle | **Chosen** | Between | Strong |
|---|---|---|---|---|---|---|
| lac, touring | turn cold / hot | -6 / -11 % | -8 / -14 % | **-12 / -19 %** | -14 / -27 % | -15 / -31 % |
| | first lap cold / hot, s | +0.23 / +0.12 | +0.29 / +0.18 | **+0.41 / +0.32** | +0.44 / +0.42 | +0.49 / +0.54 |
| df3, open wheel | turn cold / hot | -11 / -15 % | -14 / -17 % | **-20 / -26 %** | -24 / -34 % | -25 / -37 % |
| | first lap cold / hot, s | +0.47 / +0.21 | +0.59 / +0.34 | **+1.14 / +0.99** | +1.39 / +3.27 | +1.65 / +4.94 |
| | stop cold / hot | +4 / +5 % | +6 / +6 % | **+9 / +14 %** | +11 / +21 % | +13 / +30 % |
| cha, road | turn cold / hot | 0 / -12 % | +2 / -10 % | **+3 / -13 %** | +2 / -27 % | +2 / -32 % |
| | first lap cold / hot, s | 0.0 / +0.2 | 0.0 / +0.1 | **0.0 / +0.3** | +0.1 / +0.5 | +0.1 / +0.5 |
| s15, drift | turn cold / hot | -5 / -14 % | -2 / -5 % | **-3 / -9 %** | -3 / -4 % | -5 / -17 % |

- From the usual start of a race the chosen strength costs lac 0.18 s and df3 0.41 s on the first lap (draft 0.04 and 0.02),
  and at most 0.15 s on the later ones.
- Hot turns of the draft were made with its values at 150 °C in the present model; its other figures come from its own build.
- **A road car does not feel cold tyres:** cha has so much grip to spare that 15 to 25 % less changes neither a lap nor a
  turn. Its stop and lac's are limited by the brakes, not the tyres.
- The strong setting makes most laps of s15 17 s slower and doubles the extra stopping distance of a hot df3.
- s15's lap times scatter by several seconds even with the extra off, so its strength is judged in Drift Battles.
- Smoke and the limit of 30 % came last. Without them a car caught at a wall spun its tyres to 400 °C and kept 60 %. The hot
  figures of the chosen column are from the final model on Windows, the others from the model before, without smoke.

The sudden turn with tyres that are already too hot, at 110 / 130 / 150 / 190 °C:

| Car | Draft | At most 20 % lost | **Chosen: at most 30 %** | At most 40 %, no smoke |
|---|---|---|---|---|
| lac | -2 / -6 / -11 / -19 % | -8 / -12 / -14 / -14 % | **-8 / -16 / -19 / -20 %** | -8 / -16 / -23 / -29 % |
| df3 | -2 / -8 / -15 / -26 % | -10 / -17 / -17 / -17 % | **-10 / -18 / -26 / -26 %** | -10 / -18 / -27 / -36 % |
| cha | +3 / -2 / -7 / -13 % | -5 / -6 / -6 / -6 % | **-7 / -12 / -13 / -13 %** | -7 / -14 / -22 / -23 % |

### Fields of rivals, both extras

- **Drift Battles** at Yokohama, six cars, 60 starts on each of two routes: 601,000 points a race on route 7 (608,000 off) and
  589,000 on route 0 (585,000 off), 2.6 and 1.6 cars wrecked (2.9 and 2.0). Another 60 starts gave 568,000 and 584,000
  (653,000 and 582,000 off). A dummy whose tyres change by at most 0.1 % lies 24,000 to 30,000 below "off" in all 120 starts,
  so gaps of this size are chance.
- With discs at 98 °C at the start, the drift cars lost 39,000 points and wrecked 0.2 cars more a race. Hence the warm discs.
- **Circuit races** at Donington, 12 cars, 3 laps, off and on: third lap 84.7 and 84.5 s (touring), 72.3 and 72.6 s (open
  wheel), 8 starts each; out 0 and 0, 7 and 5 of 96 cars.
- **Muscle cars touch each other more**, because of the brakes: over 28 starts the median is 714 contact ticks off, 722 with
  the tyre extra, 846 with the brake extra and 1,119 with both. Their front brakes bite 79 to 86 % on the third lap, they
  arrive faster at the corners (see above), lap 0.6 to 0.9 s faster and close up. Fewer drop out (5 and 2 of 336).

## 4. Around the model

- **Rivals** have the same tyres and brakes. They plan their braking from the car's grip (0x9AD500), which the extras
  multiply by what tyres and brakes still give, so they brake earlier when needed.
- **The player** sees it with `[osd] heat_display` (off by default): four tyres and brakes by colour beside the dial
  ([RACE_HUD.md](RACE_HUD.md), 6.9).
- **Settings:** `[drive] realistic_tyres` and `realistic_brakes`, in PC Settings under Controls; the display under System,
  greyed out while both are off.
- **Not in the model:** wear, pressure, rain, brake balance, different discs of one class (carbon discs of the
  prototypes), temperature across the tread, carried temperatures between races.
- **A race for two** uses the host's choice for both players and both cars. It travels with the race's other rules, and two
  games started by hand with different choices refuse with a message. Each game works out the temperatures of both cars
  itself; the other car's follow the controls that arrive, so they can differ a little from its owner's. On one
  machine the copies were as close to their owners' cars with both extras as without them (median 1 to 2 cm, at most 8 cm,
  one race each).
- **Flashback and replays:** the temperatures are part of the car's state, so a flashback restores them. A replay shows the
  recorded car and needs nothing.
