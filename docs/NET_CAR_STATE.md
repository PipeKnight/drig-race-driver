# How the original sends and follows a remote car

Backlog row 873, 28 December 2026. Static reading of the PC version, nothing was run and no traffic was recorded. Marks: [D] read in the code, [I] interpretation. The wider picture (service, transport, session) is in [ONLINE_REVIVAL_RESEARCH.md](ONLINE_REVIVAL_RESEARCH.md) section 4.

## 1. The state in memory

0x60 bytes, filled by 0x6EA080 from the sender's own car [D]:

| Offset | Content |
|---|---|
| +00 | position, absolute or relative to a node of the route |
| +10 | orientation, quaternion |
| +20 | linear velocity, m/s |
| +30 | angular velocity, rad/s |
| +40 | steering command, -1 to 1 |
| +44 | byte: brake flag |
| +45 | byte: throttle above 0.1; clear with the handbrake pulled |
| +48 | progress round the route, 0 to 1 |
| +4C | route node, -1 for an absolute position |
| +50 | detail level of the message it came from |

## 2. How often

The scheduler 0x708830 has a base rate of **10 per second** and a cycle of 4 slots (constructor 0x6F1940: 4 at +4, 10.0 at +8) [D]. The table at 0xCEF6B0 gives the divisor per detail level [D]:

| Level | Pair of cars | Slots used | States per second |
|---|---|---|---|
| 0 | further than 900 m apart | every 4th | 2.5 |
| 1 | 800 to 900 m | every 2nd | 5 |
| 2 | 700 to 800 m | every 2nd | 5 |
| 3 | nearer, sender nearly level | every | 10 |
| 4 | nearer, otherwise | every | 10 |

- 0x7044F0 sets the level for each pair of players, at most every 100 ms [D]. When two cars approach each other it takes the distance they would have in 2 s, if that is smaller [D].
- Level 3 needs tilt below 5° in both directions and small values in two more tests, which compare with 1 and 0.1 [D: numbers; I: that these are the vertical speed and the tilting rates]. It saves the fields it leaves out.
- The players of a session are spread within a slot by (number - 0.5) / 12 [D].
- A client sends its own car to the host at level 4 (message 0x2F, 0x708280), and to a player it is connected with directly (message 0x2E, 0x707F80). The host passes on several cars in one message 0x2E (0x707B70) [D: calls; I: the roles].

## 3. The bits

A message starts with its time in ms: 1 bit, then 21 bits, or 27 bits when the time needs them (0x6E44C0) [D]. An entry of message 0x2E starts with the level (0 to 5), then a node number (-1 to 0x7FE) if a position follows. The motion block (writer 0x6E1800, reader 0x6E1C70) has twelve fields from three tables: use at 0xCEEE40, bits at 0xCEEE88, range at 0xCEEED0 [D].

| Field | Range | Level 1 | Level 2 | Level 3 | Level 4 | Step at level 4 |
|---|---|---|---|---|---|---|
| position x | ±20 m | 8 | 12 | 15 | 15 | 1.2 mm |
| position y | ±2.5 m | 6 | 11 | 14 | 14 | 0.3 mm |
| position z | ±20 m | 8 | 12 | 15 | 15 | 1.2 mm |
| angle 1 | ±180° | 6 | 8 | 10 | 10 | 0.35° |
| angle 2 | ±180° (level 3: ±5°) | 4 | 5 | 4 | 7 | finer near 0 |
| angle 3 | ±180° (level 3: ±5°) | 4 | 5 | 4 | 7 | finer near 0 |
| velocity x | ±115 m/s | | 6 | 8 | 8 | 0.9 m/s |
| velocity y | ±25 m/s | | | | 6 | 0.8 m/s |
| velocity z | ±115 m/s | | 6 | 8 | 8 | 0.9 m/s |
| angular x | ±1.25 rad/s | | | | 5 | 0.08 rad/s |
| angular y | ±5 rad/s | | | 7 | 7 | 0.08 rad/s |
| angular z | ±1.25 rad/s | | | | 5 | 0.08 rad/s |

- Without a node the position ranges are 100, 25 and 100 times larger (table 0xDB55C8) around the middle of a stored box [D].
- Angles 2 and 3 travel as the square root of their share of the range (table 0xCEEFF0). The velocity fields are moved by half a step so that 0 is exact (table 0xCEEFFC). Everything but the position is cut to its range; a position outside it makes the message fail, and the sender writes it again without a node [D].
- Levels 3 and 4 add steering (5 bits), the two flags (1 bit each) and progress (8 bits). Levels 1 and 2 add progress with 8 bits, level 0 has only progress, with 12 bits. Level 5 is the raw 0x60 bytes [D].
- A car at level 4 is about 17 bytes, so 11 opponents at 10 per second are about 1.9 kB/s without headers [derived].
- What a level leaves out: linear velocities come from the change of position since the last state, angular ones are 0 (0x6E0840) [D]; the rest keeps its predicted value [D].

## 4. Following

Per step of the physics, 0x703490 does this for each remote car [D]:

1. **Time.** It asks for the state slightly before now (0x6E0C00): 10 ms for a car at 10 m/s or more, rising to 100 ms for one that stands. A second offset grows between 50 and 200 m from the own car up to a value that is set at run time and was not read. The larger one counts. After the player's own finish it is at least 200 ms [I: when that applies].
2. **Prediction** (0x6E8780) from the last two of 8 kept states. Acceleration is limited to 36 m/s², the position is the mean of the straight line and the path from the velocities. It fails with fewer than 2 states or a gap of 500 ms.
3. **Correction** (0x6E2A90): velocity feedback, or placement at the state beyond 3.5 m.
4. **Without a prediction** the driver object of the car is switched (interface +0x14, the same call that switches it off when the network takes the car and on when it gives it back) [D]. [I] **The local AI drives the car until states arrive again.**
5. After a placement the car passes through others until it overlaps nobody (0x6E34F0) [D].

A turn error below about 0.9° counts as none (0x6E27A0) [D].

## 5. Not known

- Whether knocked-over track objects are shared.
- What follows from a different program checksum (0x6FF420).
- The value of the second time offset.
- Nothing here has been compared with recorded traffic.
