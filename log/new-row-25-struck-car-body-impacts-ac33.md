Fnew-row-25-struck-car-body-impacts-ac33 Row 25: struck-car body impacts (2026-12-22, Claude Code).
- Task: backlog row 25, whether car-to-car body-impact events reach the struck car (the backlog
  said `other_registration` 0). Damage model untouched.
- Original [D]: A727A0 → A726B0 → B0CFC0 builds one event per contact and runs the callbacks of
  both sides (+28, then +2C). A01910 picks the side whose owner chain resolves to the car and calls
  9EF360(event, side, dt, 0); side 1 flips the normal and the peer registration is
  `event[1 - side]`. So both cars of a contact take the impact and the damage path (9E6660 when
  B13 and B14 are set).
- Port [V, read]: `source_vehicle/multi.rs` `body_events` already dispatched both sides with the
  peer registration (contact[2] for side 0, contact[1] for side 1) since 70db4f834 (2026-10-16).
  The "`other_registration` 0" text was stale; corrected in MULTI_CAR_INTEGRATION.md,
  CAR_TO_CAR_DEFORMATION_RESEARCH.md, BODY_IMPACT_RUNTIME.md and the module doc.
- The only peer branch the port refuses is car byte +0x308 != 0 (push-apart along the separation,
  up to 25, plus a `rand()` angular kick). Byte scan of the writes: A0E880 (car init) clears it;
  6561F0 sets it, called only from `race_reset_handler` 65B2C0 at 65B8C3 for the player car, when
  the `repulsor_field` bonus code has state 2. The bonus table (DB2A38, 15 ids, loaded by 628D50
  from database table `bonus_unlock`) and its other gameplay effects are now in
  [BODY_IMPACT_HANDLER.md](../docs/BODY_IMPACT_HANDLER.md) "Car byte +0x308". In normal play the
  byte is 0, so nothing is missing; bonus codes are new row 530. Symbols: 0x00628D50, 0x00653F90,
  0x006561F0, 0x00657060, 0x00DB29FC, 0x00DB2A38.
- Test: `shared_world_deformation_matches_single_car_and_survives_contact` now also asserts that the
  idle (rammed) car gets a `Contacted::Car(1)` impact (A01910 side dispatch). It prints the peak
  impact, whether each car's damage RNG moved and the B13/B14 flags, but does not require the RNG to
  move: 9EF360 calls the collision damage only above the threshold, and a first draft that required
  it failed although the impact arrived. Result (release, before the row 13 margins): dent tick 83,
  impact tick 82, peak impact 1309.4, RNG moved [false, false], B13/B14 [1, 1] on both cars, pass.
  With the row 13 margins: same ticks, peak 1457.7, pass.
- Row 25 closed. Prepush: `tools/prepush.ps1` on 2ef769d37 (rows 25, 26, 13 and 317 together): "tier full because crates/grid-tools/src/body_geometry.rs: grid-tools library: run by grid-opponent-race and grid-soak; ..."; build-grid-app, build-race-soak, build-test-workspace pass; identity pass (tools/identity.tsv with the row 13 hashes); render-smoke pass; test-workspace pass (2581 passed, 0 failed, nextest); soak-quick pass (24 scenarios, 0 failed); "passed, tier full, 7655 s". The first full gate failed three tests (2575 passed, 3 failed); the row 13 entry gives the causes and test changes.
