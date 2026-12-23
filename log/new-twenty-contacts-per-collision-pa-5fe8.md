Fnew-twenty-contacts-per-collision-pa-5fe8 Twenty contacts per collision pair (row 289) (2026-12-22, Claude Code).
- Task: backlog row 289, car hull pairs keep at most 16 contacts while the original's
  maxContactsPerCollision is 20. Damage model and part detachment untouched.
- Original [D]: B18E70 stores maxContactsPerCollision 20 at world +0x95C (store 5F5EA3); B18A00 and
  the worker constructor B3AC80 copy it to worker +4; B39500 passes min(worker +4, arena room) to the
  pair routine, which stops when its count reaches it (AEA1F0 `local_350 == param_4`; AEB630
  `param_7 <= count`). Fixed-array question: the manifold keeps no 16-slot array. assemble_faces
  AE2FA0 holds two 8-vertex feature buffers; the polygon routine AEB630 holds face A (4 vertices),
  face B (20) and a 20-point clip polygon (AEB5C0), and writes each contact straight into the
  caller's arena record (stride 0x80, B0EE80; B0D030 merges duplicates). The only fixed bound is the
  20-point clip, equal to the cap. The port's 16 was the slot count of the F229/F233 native harness.
- Port: one constant `grid_world::MAX_CONTACTS_PER_COLLISION = 20` replaces the 16 in
  `contact_manifold`, `packed_contacts`, `round_contacts`, `box_contacts`, `body_geometry`,
  `entity_geometry`, `track`, the vehicle's own contact capacity and the shared world's car pairs
  (`PAIR`). `box_contacts` test bound now cap + 1.
- Simulation cost, 3000 ticks, DF+AI, `GRID_PERF_TIMING=1`, two rounds each under one gpu hold while
  other builds ran (noisy; the runs also diverge, so later ticks are different races). Before = main
  efd839d86, after = this change alone (row 309 switched off by a temporary env switch, removed
  before commit). Mean ms per tick, round 1 / round 2:

  | run | WorldTick | CarPairs | WorldAdvance | car contacts per tick |
  |---|---|---|---|---|
  | Milan 12-car start, before | 1.61 / 1.80 | 0.126 / 0.144 | 0.237 / 0.273 | 1.4 |
  | Milan 12-car start, after | 1.70 / 1.93 | 0.135 / 0.152 | 0.256 / 0.294 | 1.7 |
  | Detroit derby, before | 2.04 / 2.17 | 0.147 / 0.159 | 0.391 / 0.421 | 1.3 |
  | Detroit derby, after | 2.24 / 2.19 | 0.188 / 0.162 | 0.471 / 0.484 | 2.2 |

  The derby keeps about 70 % more car contacts per tick; the world step (solver) costs about 0.07 ms
  more per tick (+15 %) and the whole tick about 0.1 ms (+5 %). Worst ticks 4.6 to 7.8 ms, one 25 ms
  outlier in a single derby round (not repeated in round 2).
- Docs: RUNTIME_LIMITS_AUDIT section 2.2 row and S2; backlog row 289 closed.
- Identity [V] (Windows, on 174c8f8ec): solo unchanged (one car, no car pair); 12-car, 12-car-df and
  derby-df change on purpose, `tools/identity.tsv` now ad5d7751…, c767a23f…, 7e8afefd…. Cause: a
  car pair may now keep up to 20 contacts instead of 16, so the solver resolves the first pack
  contacts differently; in every changed run the first differing line is the first standings line
  (tick 1500, 3000 or 9000) and everything after follows from it. Several seeds (Linux server,
  `GRID_AI_SEED_OFFSET` 0..3, before = 174c8f8ec, after = this change with row 309 switched off):

  | scenario | seeds changed | first differing line | retired / disqualified, before → after |
  |---|---|---|---|
  | solo | 0 of 4 | - | 0 / 0 → 0 / 0 |
  | 12-car | 4 of 4 | standings at tick 3000 (seeds 0, 2), 9000 (1), 1500 (3) | 0 / 0 → 0 / 0 |
  | 12-car-df | 4 of 4 | standings at tick 3000 (seeds 0, 1, 2), 1500 (3) | 0 / 0 → 0 / 0 |
  | derby-df | 4 of 4 | standings at tick 1500 (all) | 0 / 0 → 0 / 1 (seed 2 only) |
