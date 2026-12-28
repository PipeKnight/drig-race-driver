Fnew-the-cars-that-stand-in-the-race-20d9 The cars that stand in the race intro smoke (2026-12-29, Claude Code).

- **Original.** Row 616, now read to the end: when, where and what are in docs/FRONT_END_FLOW.md, "Smoke of the standing cars". Three
  points of the row were wrong. The smoke does not come from the exhausts but from between the rear wheels, one system a car. Of the staged
  intros only the derby's has it. The two values of `states.bin` that looked like its rate and rise change nothing.
- **Port.** `exhaust_smoke.rs` starts the shipped particle system through `effect_systems`; the tyre smoke draws it.
- **A wrong turn.** My first version turned the emitters' offsets with the car, by the rule of F1937 for the wheels. The player's own smoke
  then stood behind the car, right in front of the driving camera: it hid 45 % of the car's contrast at the start of the countdown, the
  original's 8 %. The recorded countdown shows the haze beside the car. Both rules hold: the wheels renew their emitters every frame, this
  system is placed once by 0x898AD0, which adds the offsets unturned. Contacts and damage follow the same function and were right.
- **Near fade.** The smoke is thinner close to the camera like the tyre smoke, which draws it (F2051).
- **Proof [M].** Contrast lost to the haze 2.6 s after the camera flight starts, over the player's car / the road ahead / the sky:
  Detroit 0.16 / 0.22 / 0.30, the original 0.08 / 0.18 / 0.09; derby 0.05 / 0.17 / 0.03, the original 0 / 0.21 / 0. It clears at the
  original's pace, each film against its own picture at 5.0 s. A few large particles make the haze: in a simulation it varies by a
  quarter between random seeds.
- **It needs the black after the intro.** These numbers are with a black as long as the original's. With a straight cut the countdown comes 1.8 s
  sooner and the haze stays to GO (0.17 to 0.20 over the car), where the original is clear. DRIG's black is shorter by the owner's decision; the
  next entry says how the haze still clears in time. The two land together.
- **In the intro itself [M].** Mean brightness, our picture put on the recording's brighter tone first (taken from the derby's titles, before any smoke). Detroit, the car on
  place 4 as in the recording, whole picture: the original is 10.8 levels above ours without the smoke and 0.1 above it with the smoke. Derby, the cloud behind the
  car: 80 without, 123 with, 132 in the original. The place matters: from the other column of the grid (place 5) the same smoke is behind the camera's back and the
  films with and without it look alike.
- **Order of drawing (F2065).** Each emitter of this smoke has a number of its own, so its place in the one smoke mesh stays while it lives. The puffs of all
  cars come before the hanging smoke of all cars, because an emitter takes its place with its first particle; the original goes car by car.
- **Calm [M].** Two films of the same start, with and without the smoke (30 December, every third tick), in tiles of 32 pixels: under the still camera of the
  countdown half of all tiles change by less than 0.15 levels against their neighbours in time, 99.9 per cent by less than 3.6 in Detroit and 1.5 in the derby.
  The few larger ones are waving flags and grit under a car. The camera's own movement hides such a measure in the intro and the flight.
- **Cost [M].** Twelve smoking cars at 1920x1080 on an RTX 4000 SFF Ada: 0.08 ms of GPU time in the intro, 0.12 in the flight, 0.25 to 0.31 in
  the countdown, 0.05 to 0.11 ms of CPU encoding.
- **Checks.** Clippy for grid-app and 155 tests of the touched areas pass on Linux, on a tree that also held the black. Not checked on a phone.
