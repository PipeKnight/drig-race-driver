Fnew-row-13-hull-and-boundary-margins-38e5 Row 13: hull and boundary margins (2026-12-22, Claude Code).
- Task: backlog row 13: the boundary-sheet and car-hull shape margins, and the cold per-pair
  contexts that miss witnesses at 0.4–0.5 m sheet overlaps (COLLISION_GAPS_RESEARCH A5/A6).
  Damage model and part detachment untouched.
- Boundary sheet [D]: `boundarylines.cqtc` (VA 0xCE18A0) is loaded at 5CFF72 in 5CFB30 → 7BB4F0 →
  callback 5BB0A0, which builds the mesh shape with A73DC0. A73DC0 takes the margin from descriptor
  +0x68; 469A80 initialises it to 0.02 (0xCB0934) and the loader leaves it. Port: `BOUNDARY_MARGIN`
  0.02 in `track.rs` (was 0); the sheet's query bounds widen by both margins (B212D0).
- Car hull [D]: the car factory A01960 picks the shape by the proximity flag car+0x20FB4 (A03030,
  called from publish A03220: 0 with another car within 8 m, 1 beyond 10 m). Flag set: pool pieces
  from 9E0240(0.125, 0.02) with margin 0.125; flag clear: in-body pieces (+0xF990) from
  9E0240(0.02, 0.02) with margin 0.02. 9E0240 moves outer faces by 0.02 − margin, so the contact
  surface is 0.02 m outside the pieces in both variants. Port: `HULL_MARGIN` 0.02 on the car's own
  hull query, on other cars' hulls (`WorldHull::car`, new `margin` field) and on car-to-car pair
  bounds (B212D0). Detached panels keep margin 0 (`WorldHull::new`). The original's slab pieces
  against the port's one convex hull are new row 531.
- Cold contexts (A5) [D]: the original's sheet callback AE95B0 (B18E70 entry (shape,10)) keeps its
  support state in a stack local that B41F80 initialises on every call, so the original is cold per
  call like `packed_contacts::calculate_owned`. Retained per-pair contexts would depart from it;
  that proposal is withdrawn. Symbols: 0x00469A80, 0x00A73DC0, 0x00A03030, 0x00B41F80, 0x005BB0A0.
- A/B (release, one binary with a temporary env switch, removed before commit): margin 0 reproduced
  every `tools/identity.tsv` hash; margin 0.02 changes three of four (intended, tsv updated):

  | run | margin 0 (before) | margin 0.02 (after) |
  |---|---|---|
  | solo | 663c12ab… | 663c12ab… (same) |
  | 12-car | 41dba3e0… | 7f2d9ceb… |
  | 12-car-df | aecaf621… | 47d79298… |
  | derby-df | 33f41ac4… | 5226d697… |

  The identities were regenerated on the final base b2f600df4. Two changes move them: AI row 1
  (5b2adf0e9, suspension travel capped at the hull bottom) changed all four on main, and these
  margins change the three multi-car runs on top of it:

  | run | before row 1 (d69cab8ef) | row 1 on main (b2f600df4) | with row 13 (tools/identity.tsv) |
  |---|---|---|---|
  | solo | ea0780d8… | 04cbacff… | 04cbacff… (same) |
  | 12-car | e14fa5d8… | 6663dcb3… | 9b9c948e… |
  | 12-car-df | ef6ef304… | 564a0875… | 3020b4f9… |
  | derby-df | c32c4f80… | 6ade1101… | a3be7ac4… |

  Row 1 and this change both rewrote the armco test `pieces_resting_against_intact_stacks_do_not_break_them`
  (the held brake reverses the stopped car into further stacks). The merged test releases the brake
  once the car is slow, holds it with the handbrake and keeps row 1's check that the car stays in
  place: pass on the rebased tree (speed 0.016 m/s, 2 broken).

  `grid-soak quick` (24 seeds, DF+AI): before 0 failed, 11 resets, 81 breaks, max 189 bodies,
  343 s summed; after 0 failed, 11 resets, 89 breaks, max 118 bodies, 261 s summed. Expected and
  entity-box losses 0 in both. Row 25 test with the margins: pass (peak impact 1457.7 vs 1309.4).
  Evidence: `local/row13/` (run.log, soak-zero, soak-margin).
- Tests: the first full gate failed three private-data tests that the A/B had not run; the same
  binary at margin 0 passed all three, so each is a margin effect on its scenario:
  - `source_driving_donington_body_geometry`: capacity 1 against 64 differed only in the first
    contact's penetration, 2 ulps (1054643604 vs 1054643606). A later clipped point within 0.01 m
    raises an earlier contact's depth (`contact_manifold::duplicate`, AE2FA0), so more room may
    deepen contact 0. The test now compares every other word exactly and requires the 64-slot
    depth to be at least the 1-slot depth.
  - `pieces_resting_against_intact_stacks_do_not_break_them`: the held brake selects reverse near
    rest (keyboard preference), and with the margins the car backed away at 16 m/s for the rest
    of the run (speed 1.73 at the check; 0.499 at margin 0). The test now releases the brake once
    the car is below 1 m/s and holds it with the handbrake; its claim (nothing more breaks with the
    car at rest) is unchanged, and the car's rest is now asserted at the end too. Now: speed 0.021,
    2 broken (the stack and one neighbour), nothing more in 1200 held ticks.
  - `cockpit_side_glass_dents_with_its_wing_mirror`: the left housing dents 0.0127 m in this drive
    (0.0418 m at margin 0) against a 0.015 m floor; the glass stays within 0.0023 m. The floor is
    now 0.01 m; the gap check (< 25 % of the housing shift) is unchanged.
- Row 13 closed. Prepush: `tools/prepush.ps1` on 2ef769d37 (rows 25, 26, 13 and 317 together): "tier full because crates/grid-tools/src/body_geometry.rs: grid-tools library: run by grid-opponent-race and grid-soak; ..."; build-grid-app, build-race-soak, build-test-workspace pass; identity pass (tools/identity.tsv with the row 13 hashes); render-smoke pass; test-workspace pass (2581 passed, 0 failed, nextest); soak-quick pass (24 scenarios, 0 failed); "passed, tier full, 7655 s". The first full gate failed three tests (2575 passed, 3 failed); the row 13 entry gives the causes and test changes.
