Fnew-row-317-long-beach-pieces-throug-a77b Row 317: Long Beach pieces through the road narrowed; capture row 43 (2026-12-22, Claude Code).
- Task: backlog row 317, the Long Beach break pieces that leave the world through the road (2
  distinct events in 120 seeds on the row 10 build). Damage model and part detachment untouched.
- Soak [V]: `grid-soak quick --route tracks/usa/long_beach/route_0 --cars 1 --chaos prop --ticks 8000
  --seeds 1..120 --jobs 6`, release, the row 13 build (rows 25/26/13 on base 011241880, margins
  0.02): 3 failed of 120 (seeds 3, 37, 67, one shared opening: 1 distinct event), 543 breaks, expected
  losses seeds 34 (3) and 35 (1), 0 entity-box losses. The row 10 wall events (piece 43 tick 1143,
  piece 22 tick 4831) no longer occur because the runs diverge; that is not proof of a fix.
- New event, traced with the stock `GRID_SOAK_TRACE_BODY=0,433:7440` replay of seed 3 [V]: piece 433
  rests among its neighbours at (−368.0, 1.66, 43.1) from tick 7504; the car rolls onto it (153
  contacts, up (−0.27, 0.96, −0.09)); at tick 7515 it moves 0.25 m down at −1.08 m/s, a
  position-correction step (B7B5E0, ERP 1), then has no contact and falls freely to y −34 at tick
  7685. Same chain as the row 10 wall events, with the car as the presser.
- Decision [D]: the chain (one-tick ERP 1 correction, one-sided road) is the original's verified
  code; the open part is whether the original's pieces ever reach these depths, which depends on rows
  11 (step size), 12 (car-against-piece path) and 531 (hull slabs). No static evidence is left to
  read, so row 317 is narrowed and marked with new CAPTURE_BACKLOG row 43 (a prop body sampler on
  Long Beach: the wall hit and a car rolling onto a resting piece). The original was not launched.
- Docs: FIDELITY_BACKLOG row 317, ROBUSTNESS_RESEARCH §7 "Boundary sheet and body pairs" and §8,
  CAPTURE_BACKLOG row 43.
- Evidence (local): `local/row317/soak/summary.md`, `seed-{3,37,67}.failure.md`, `trace-s3b.log`.
- Prepush: `tools/prepush.ps1` on 2ef769d37 (rows 25, 26, 13 and 317 together): "tier full because crates/grid-tools/src/body_geometry.rs: grid-tools library: run by grid-opponent-race and grid-soak; ..."; build-grid-app, build-race-soak, build-test-workspace pass; identity pass (tools/identity.tsv with the row 13 hashes); render-smoke pass; test-workspace pass (2581 passed, 0 failed, nextest); soak-quick pass (24 scenarios, 0 failed); "passed, tier full, 7655 s". The first full gate failed three tests (2575 passed, 3 failed); the row 13 entry gives the causes and test changes.
