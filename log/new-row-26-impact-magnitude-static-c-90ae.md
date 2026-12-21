Fnew-row-26-impact-magnitude-static-c-90ae Row 26: impact magnitude static check (2026-12-22, Claude Code).
- Task: backlog row 26, static part only. Question 1: does the solved +3C impact magnitude match
  the original in heavy impacts? Question 2: why can a rear hit push a crushed front wheel to
  terminal damage? No code change and no live run; the damage model is untouched.
- +3C [V by the existing proofs]:
  - B7ACC0 writes `(normal_impulse × writeback_scale) / constraint_time`. B7B850 passes
    `delta, 1, 1, minimum inverse mass, reciprocal`. Both are bit-exact whole-function ports
    (F158, F159; 695 scenarios). `impact_frame.rs` passes the same five arguments.
  - The consumers take +3C as it is: the body handler (× E4FC30 = 1.0 offline) and
    98B430 zones (unscaled).
  - So equal contacts give equal +3C at any size. What remains open is the inputs (deformed-hull
    contacts, row 13).
- Rear hit [D + earlier replay]: the coupling follows from the shared deformation grid, the
  9BB1E0 wheel-anchor sampling (levels are sampled, not summed) and the 9F3E80 terminal rule
  (raw ratio > mutable +0x288 × 0.01 → status 3, ordinal +0x448). Each part is verified on its
  own. Its strength in the original is open.
- Docs: [DAMAGE_BEHAVIOUR_CHECK.md](../docs/DAMAGE_BEHAVIOUR_CHECK.md) "Static check of backlog
  row 26". CAPTURE_BACKLOG row 20 now gives the exact capture:
  - cases A and B;
  - the fields to sample: mutable car +0xCDF0, 0x460 bytes, and parts object +7F0..+878;
  - the comparison to run;
  - the sampler prep: a wider offset bound and a parts-object pointer read.
  Row 26 is narrowed to that capture.
- Prepush: `tools/prepush.ps1` on 2ef769d37 (rows 25, 26, 13 and 317 together): "tier full because crates/grid-tools/src/body_geometry.rs: grid-tools library: run by grid-opponent-race and grid-soak; ..."; build-grid-app, build-race-soak, build-test-workspace pass; identity pass (tools/identity.tsv with the row 13 hashes); render-smoke pass; test-workspace pass (2581 passed, 0 failed, nextest); soak-quick pass (24 scenarios, 0 failed); "passed, tier full, 7655 s". The first full gate failed three tests (2575 passed, 3 failed); the row 13 entry gives the causes and test changes.
