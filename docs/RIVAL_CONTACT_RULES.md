# Two rules that make the original's rivals lose more in a crash

The original treats a rival's car differently from the player's in contacts. Both rules were read from the code [D] and
checked against three recorded San Francisco races of 28 December 2026 (12 cars, the game's computer in the player's
car) [V]. Neither is in the port's normal path yet.

## 1. Rivals are lighter than their cars [D] [V]

`car_parts_frame` (0x9EE3E0) writes the mass scale +0x1560 of every car once per frame, before the vehicle jobs. The
synchronization 0x9BD7F0 multiplies mass and inertia by it (`vehicle_sync::mass_matrix`). The engine, the aerodynamics
and the tyre data are not scaled.

- The player's car (the first with +0x6C = 0) keeps 1.
- Another car takes the value `away`, unless it is within `reach` of the player and the player moves forwards
  (0x98E010 > 0). `reach` = length of the player's hull (+0xED6C - +0xED88) + 8 m.
- With `along` = (player's position - rival's position) x player's forward axis: `-0.5 m < along < reach`, beside or behind
  the player, gives `behind`; `-reach < along < 0.5 m` gives `ahead`. The first test wins.

The values stand in the constructor 0xA11CA0 of the car manager. Three switches choose the set; 0x5F6420 sets them when a
race is loaded:

| Set | Switch | behind | ahead | away |
|---|---|---|---|---|
| normal race | none | 0.40 | 0.75 | 0.75 |
| B: Touge, head to head | +0x45: event kind (+0x38, +0x10) 5 or 6, or head to head (0x637930) | 0.40 | 2.00 | 1.00 |
| C: Demolition Derby | +0x46: event kind 1 | 0.40 | 0.60 | 0.60 |
| D: online | +0x44: argument 3 of 0x60BEF0 | 0.50 | 2.00 | 1.00 |
| C and D | both | 2.00 | 0.50 | 0.50 |

With B or D the 0.5 m margin is 0. With D the rival's and the player's speeds (+0x1648) must also differ by more than
+0x28 = 0.

The event kind is the competition format of [DISCIPLINES.md](DISCIPLINES.md), 1.1: 1 the Demolition Derby, 5 Pro Touge,
6 Midnight Touge [I: the same field, compared with 3, singles out the Drift Grand Prix, which is format 3]. Argument 3 is
an online session [D] ([RACE_HUD.md](RACE_HUD.md), M's writer), which the port does not have. So a circuit race of any car
class uses the normal set.

Recorded: rivals of 1285, 1450 and 1200 kg have bodies of 963.75, 1087.5 and 900 kg, and of 514, 580 and 480 kg while they
are beside or behind the player. The changes lie at 12.2 to 13.3 m, and all light rivals go back to 0.75 in the moment the
player stops. The player's car has its full 1450 kg.

## 2. Only the four cars nearest to the player deform [D] [V]

0x5BB5C0 (called once per frame by 0x5F0EE0) first removes the deformation callbacks of every car (0xA06A10 with 0: body
+0x418, +0x41C, +0x420). It then sorts up to 20 cars by their distance to the car at +0x72C, the player's, and registers
the first four again, the player's own included, if they are within 200 m (squared distance below 40000, 0xCE0638) and
the setting `physics` / `vehicleDamage` is on. The byte at 0xE5E2B0, 50 m (2500, 0xCE064C), goes to 0x98D780 and has no
part in this.

What a car without the callbacks loses:

- the cap of the push by the strength of its body (`+0x418`, 0x9A0C90): it takes the whole push in one step;
- dents, and with them bent wheels (status 3);
- the destroyed engine (status 5), which 0xA06050 decides inside the callback ([MECHANICAL_DAMAGE.md](MECHANICAL_DAMAGE.md)).

What it keeps: the zones of loose parts and wheels. A wheel comes off when one step puts more than 24 m/s x mass on its zone
([WHEEL_DETACHMENT.md](WHEEL_DETACHMENT.md)), so far rivals lose wheels more easily.

Recorded, 105 hits of rivals that cost 4 m/s or more in one step:

| By the rule the car | Hits | Wheel lattice moved |
|---|---|---|
| deforms | 46 | 43 |
| does not | 59 | 0 |

All four cars that went out in these races had lost a wheel (status 4), at 26.5 to 32.2 m/s lost in one step; no other hit
passed 24.8. Three were rivals 73, 153 and 200 m from the player. One of them hit a tyre wall at 59 m/s, enough for a
destroyed engine by the numbers, and kept status 4.

## Port

- Mass scale: `vehicle_sync` applies +0x1560, but `standard_car` sets it to 1 for every car and nothing changes it.
- Deformation: every car keeps its callbacks at any distance. The project's rule is that every car shows its dents and loses
  its parts, near or far, so rule 2 can only be taken over for the mechanical side.

The owner decided on 28 December 2026 to take both rules for the release of 7 January 2027 ([OWNER_QUEUE.md](OWNER_QUEUE.md),
Q87). A trial version exists: rivals get their mass scale, and a car that is not among the nearest four takes the push as a
rigid body, keeps its dents and loose parts, and gets no bent wheel from them.

12 cars, San Francisco route 1, 3 laps, the player's car last on the grid; a hit is a loss of speed within 0.35 s:

| | Original | Port today | Trial |
|---|---|---|---|
| Races | 20 | 18 | 18 |
| Rivals out right after a hit | 13 | 2 | 10 |
| Rivals out before the player's finish | 19 | 10 | 14 |
| Hits of 12 m/s or more per race | 8.15 | 7.17 | 9.89 |
| Hits of 18 m/s or more per race | 3.00 | 1.28 | 2.67 |
| Hits of 25 m/s or more per race | 1.00 | 0.22 | 1.06 |

Open before it lands: other routes and event kinds, the CPU cost and the identity races on Windows.
