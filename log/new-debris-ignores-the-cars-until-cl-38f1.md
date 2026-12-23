Fnew-debris-ignores-the-cars-until-cl-38f1 Debris ignores the cars until clear of them for a second (row 309) (2026-12-22, Claude Code).
- Task: backlog row 309, whether the original filters the pair of a car's lost caliper and its wheel
  (the port pushes the wheel out of the caliper's box). Damage model and part detachment untouched.
- Collision filters [D] (WHEEL_DETACHMENT section 5, "Collision layers of the debris"): shapes carry
  a layer (+0x19) and a group (+0x1A) byte; the world holds a 32 x 32 layer matrix (+0x974, broadphase
  B15750) and a group-by-layer table (+0x9F4, narrow test B15540), both configured once in 7B5200.
  A loose box part (9A87B0; panels and the calipers 0x33..0x36) is layer 2 with group 0x12; a lost
  wheel or tyre (9A8BB0) is layer 2 with no group; a hanging part is layer 0x12. Layer 2 collides
  with itself and B38D80 excludes neither, so the original lets a caliper and its wheel collide like
  the port. Not checked live: whether the original's caliper also starts inside its wheel.
- Gap found and ported: group 0x12 removes the car layers, so a fresh box part ignores every car,
  its own included, until 9ED8E0 has seen its broadphase overlaps (A71DF0 → B390E0 → B38F00) free of
  car layers for 1.0 s; then A6A2D0 sets group 0x20 (none). The port's panels and calipers hit the
  cars from the first step. Now `add_panel`/`add_caliper` start `LooseWheel::car_clear` at 0,
  `PropWorld::release_from_cars` runs after each committed step (solo and shared world, step 0.016 s)
  and tests the part shapes' bounds widened by the shell against each car hull's placed bounds; the
  prop contact pass skips car pairs of a part that still ignores the cars. Wheels are unchanged.
  Interpreted [I]: per step or per frame (9EE3E0's caller not traced); the hull bounds stand for all car layers.
- Symbols: 0x007B5200, 0x009973D0, 0x009ED8E0, 0x009EE3E0, 0x00A6A2D0, 0x00A71DF0, 0x00A72500,
  0x00A72510, 0x00A72520, 0x00B154A0, 0x00B154F0, 0x00B38F00, 0x00B390E0.
- Row 309 closed.
- Identity [V] (Windows, on top of row 289): only derby-df changes, `tools/identity.tsv` 0a87fbd2…;
  solo, 12-car and 12-car-df keep the row 289 hashes. Cause: fresh panels and calipers no longer
  push the cars during their first clear second, so the derby's later car-debris contacts differ.
  Several seeds (Linux server, `GRID_AI_SEED_OFFSET` 0..3, before = row 289 alone, after = both):

  | scenario | seeds changed | first differing line | retired / disqualified, before → after |
  |---|---|---|---|
  | solo | 0 of 4 | - | 0 / 0 → 0 / 0 |
  | 12-car | 1 of 4 (seed 3) | car 0's lap summary (lap 2 onwards) | 0 / 0 → 0 / 0 |
  | 12-car-df | 0 of 4 | - | 0 / 0 → 0 / 0 |
  | derby-df | 3 of 4 (seeds 1, 2, 3) | standings at tick 1500 (seeds 2, 3); car 0's final position, 0.1 m (seed 1) | 0 / 1 → 0 / 0 (seed 2) |
