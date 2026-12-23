Fnew-barrier-sweep-on-all-race-routes-e3bd Barrier sweep on all race routes for the single car hull (row 531) (2026-12-23, Claude Code).
- Task: backlog row 531 (the port's car is one convex hull, the original's car is 3x3 slab pieces
  with corner radius 0.125 alone or 0.02 near another car). Question: does any crossing or fall in
  a full barrier sweep trace to the hull? Damage model and part detachment untouched; no code change.
- Method: the F653 dynamic sweep (`grid-barrier-impact`, Lacetti 30 m/s and R10 70 m/s, a branch
  every 250 m on both sides of all 92 race routes, 184 runs), in a Linux build of main 174c8f8ec
  with rows 289 and 309. Then the flagged routes again from three builds (174c8f8ec, with row 289,
  with both) and one traced branch (`GRID_BARRIER_TRACE=1822`).
- Result [O]: 4,752 branches, 1 sheet crossing, 10 falls, 0 errors, 0 failed runs (F653 in
  October on Windows: 4,662 / 1 / 4 / 1). The 174c8f8ec build gives the same crossing and falls,
  and an earlier partial Windows run shows the Haruna falls too, so rows 289 and 309 do not cause
  them. Per case (docs/BARRIER_COLLISION.md section 5.5):
  - Okutama route 2, 1,822 m right, Lacetti: touches the sheet at tick 117 with four contacts at
    0.00 m depth, then no contact with the sheet or the concrete block in front of it for five
    ticks while it moves 1.9 m on into them at 20 m/s; crosses at tick 123. A lost contact, not a
    deep overlap: row new-okutama-route-2-car-crosses-the-49a8.
  - Haruna routes 0, 3, 4 and 9, 1,837 to 1,841 m left (8 falls): no sheet contact, 170 to 385
    terrain-piece contacts, the car ends 45 m off the line. F653 left no Haruna fall: row
    new-haruna-hillside-falls-near-1840-0d94.
  - Haruna route 6, 7,703 m, R10 both sides: no contact at all, the fall flag after 15 ticks at
    0.22 m off the line. The base lap reaches this part only with row 309 (6,465 m before, 8,817 m
    after): row new-barrier-probe-finds-no-ground-on-c5fd.
- Interpreted [I]: none of the cases involves a corner contact or a deep hull overlap, so the single
  hull is not what lets a car through here. Row 531 narrowed to the corner rounding, which needs a
  capture of the original car sliding along a wall corner alone and beside another car.
- Docs: BARRIER_COLLISION section 5.5; FIDELITY_BACKLOG row 531 narrowed, three new rows.
- Evidence (ignored): `local/row531/srv/out` (the sweep, 2.3 MB) and `local/row531/srv/bis` (the
  three builds, the trace) in this worktree.
