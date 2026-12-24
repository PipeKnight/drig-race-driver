Fnew-a-loose-door-that-fell-shut-no-l-7abc A loose door that fell shut no longer drops an unseen body below the world (2026-12-24, Claude Code).
- Found by the long soak before v0.1.4 (mixed fields, 2 to 12 cars): "prop piece falling through the world" in races where no
  piece had touched the ground. The tick traces of seeds 13, 1015, 6200, 7201 and 7306 are alike: the body has contacts, has
  none from one tick on, and falls at 25 m/s 216 ticks later. v0.1.3 has no loose bodies on joints, so it cannot do this.
- Cause [V]: a door that is loose for 3 s and shut again is attached (F1751). The original removes its body (0x009DC270); the
  port keeps the body's place in the world and pins it. `latch` takes the door off the list of loose parts first, and
  `hold_lost`, which puts pinned bodies back after each step, went through that list only. So the body fell, undrawn and
  without contacts, for the rest of the race.
- Fix: `hold_lost` also holds every body that is already held.
- What a player saw: nothing. Set to 99,990 m below the world and to -1e30 in a 12-car race (seed 7201), the body stopped
  nothing: the race ran to its end without an error.
- Test: `a_closed_loose_door_latches_after_three_seconds` now also checks that the body stays where it is.
- The recorded inputs of the five seeds pass with the fix up to where they ended. The four races of `tools/identity.tsv` are
  unchanged (compared on Linux).
- The other sunk bodies of the same soak have other causes. Seed 7300 (Le Mans): the player's car, wedged at a barrier, got
  a ground contact that pointed down, 1.36 m deep, and was pushed through the road; the contact code of v0.1.3 gives the same
  kind of contact on the same input (0.86 m), so it is old (row new-a-wrong-ground-contact-can-push-5ec8). Seed 7101
  (Donington, a car part at a boundary wall) and seed 7002 (San Francisco, one piece) are not traced to a cause (row 19).
