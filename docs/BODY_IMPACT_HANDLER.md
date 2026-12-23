# Selected complete body-impact handler

The missing car handler now has an independently authored Rust implementation, checked against complete original execution. A subsequent [runtime connection](BODY_IMPACT_RUNTIME.md) joins it to solved contacts; this section records the independent handler proof.

The selected path includes original `9EF360` mode0 and its reached damage dispatcher, physical velocity getter, timer/suspension updates and all eleven notification slots. The owned native probe also executes `A726B0` → `B0CFC0` → registered `A01910` → `A6A1D0` → `9EF360` on the corresponding cases. Notification endpoints are explicit authored observers; no original car-handler code is replaced. The separate dynamic other-car response branch is excluded by the admitted car308=0 context.

## Ownership and observed behavior

The side getter follows registration8 → shape-objectD8 → physical424 → wrapper identity, which is compared to carDB0. Owned fixtures cover a single registered side, two matching sides (first wins), unmatched owners, a null D8 chain followed by a match, and both null chains. These are reachable owned graphs, not recovered full live class definitions. Setup routine `A01960` installs `A01910` through `A6A250` at three observed sites; the full setup/resource factory remains external.

The original outer constructor explicitly initializes eleven function slots at37098..370C0 and user slots at370C4..370EC to zero. Aligned evidence is `local/behavior/outer-wheel-callsite-20261013-draft-02.txt` atA0F406..A0F41C; adjacent alignedA0F2D3 initializes B13/B14. The existing source-prelude implementation already initializes both flags. The native handler fixture owns an extended37100-byte car buffer, checks the tail after normalizing its explicitly installed observer pointers, and compares the complete21000-byte car projection plus physical424 bytes and notifications. This is not a claim that37100 is the original total allocation size or that all original tail fields are zero.

Maximum-float event40 skips the handler. Other admitted impacts clear1568/BA5, optionally dispatch damage when B13/B14 are enabled, cap2E8 after a mass-related threshold, and limit3D0 in the low-velocity regime. The queried vector is physical220: **linear velocity**, as established by the existing physical solver and source runtime. Earlier notes called it angular velocity; that interpretation was incorrect. No arithmetic was changed by correcting the field name. Notifications retain slot order, point, side-adjusted normal (all four sign bits), peer registration identity, metadata word, impact and timestep.

Six scalar parameters are explicit inputs to Rust. The private analysis words were independently checked against the unchanged purchased Steam executable and all six match. These file-backed initial values are not measurements of arbitrary live global overrides. No proprietary scalar table is embedded in public Rust source.

## Car byte +0x308: the `repulsor_field` bonus code

The excluded branch of `9EF360` runs only when car byte +0x308 is set, a peer registration exists and the peer resolves to a car (`A6A1D0`, `996FF0`). It pushes the two bodies apart: up to 25 along the separation of their positions (+0.5 on Y) through `A69840`, plus a random angular kick from `rand()` through `A69860` [V static, row 25].

Only two car writers exist (byte scan of the unpacked executable for stores to `[reg+0x308]`):
- the car initializer `A0E880` clears it (ported, `source_vehicle.rs` setup);
- `6561F0`, called only from `race_reset_handler` `65B2C0` at `65B8C3`, sets it to 1 on the player's car when the profile's bonus entry `DB2A48` has state 2.

The bonus table `DB2A38` holds the `bonus_unlock` rows matched by `description_string` against the 15 names at `DB29FC` (loader `628D50`):

| Slot | Name | Effect in `6561F0` |
|---|---|---|
| DB2A38 | all_race_day | (unlock) |
| DB2A3C | no_damage | B13 = (state != 2): collision damage off |
| DB2A40 | ai_driver | bonus manager's object (+0xC4) +0x440 = 0, not the car ([BONUS_CODES](BONUS_CODES.md)) |
| DB2A44 | speed_boost | calls `9BA420` |
| DB2A48 | repulsor_field | car+0x308 = 1 |
| DB2A4C–DB2A70 | all_touring_cars, all_gt_cars, all_prototype_cars, ebay_car, all_muscle_cars, all_drift_cars, micromania_car, play_racing_car, g_tech_racing_car, foto_racing_car | (car unlocks, `bonus_vehicle_unlock` `65ABE0`) |

`657060` stores a bonus's state (1 or 2) and, for the four gameplay bonuses, calls `653F90`, which turns the career's options off while any of them has state 2 [I: state 2 is "active"]. So in normal play car+0x308 is 0 and every car-to-car impact takes the ordinary damage path for both cars; the push branch belongs to an unported bonus code (FIDELITY_BACKLOG row 530).

## Verification

The final comparison covers **768 cases**, with 541 reached non-sentinel handlers, 34 changed damage-level cases, 44 changed global RNG cases and 2,161 notification packets. Both debug and release Rust outputs and the second original run match the first original output byte-for-byte: **105,105,600 complete output bytes per profile**. Cases use the previously verified source-derived or authored damage descriptors, with explicitly authored handler flags, timing state, linear velocities, side graphs and notification sets. They are not captured whole live impact events.

Both sides receive positive damage-enabled cases; flags are varied independently of side selection. Covered branches include strict timer/velocity boundaries, signed-zero normal lanes, empty/single/sparse/all eleven notification sets, disabled damage flags, sentinel/no-match no-ops and first-match/dedup behavior. Complete notification packets include canonical owner/registration identities. All canaried contact, shape, registration, owner-chain, wrapper and component buffers are checked; physical input remains unchanged. The complete mapped image is restored and compared after execution, with no code replacements/import execution. Forty-eight native/debug/release malformed-input guards pass. The read-only audit checks eleven current pinned identities, reconstructs every request, and compares all96 complete output files. Native memory assertions are not independently recaptured memory.

Public implementation: `crates/grid-world/src/body_impact.rs`; bounded diagnostic: `crates/grid-probes/src/bin/grid-body-impact.rs`. Native tools: `tools/probe_body_impact_handler.c`, `tools/build_body_impact_handler_probe.cmd`; complete comparison/audit: `tools/validate_body_impact_handler.py`, `tools/audit_body_impact_handler.py`. The native probe reuses the existing collision-damage fixture admission helpers through an explicit compile-time guard; the original standalone probe entry remains unchanged when that guard is absent.

Private final evidence: `local/behavior/body-impact-handler-20261013-final-02/validation.json` (SHA-256 `7b0795ade83bbac3a92501d7eb2baca03e25a10d52f5d1e6bfb96ebd4013cf62`) and `local/behavior/body-impact-handler-audit-20261013-final-01.json`. Native/Rust executable and source hashes are pinned in that report. Original registration research: `20261013T0738084331510Z/{address-refs,contexts}.tsv` and `20261013T0740378053715Z/a01960.c.txt`; scalar evidence: `body-handler-scalars-20261013-draft-01.json`. All original code/data remains private.

Installed Python3.12.14, Rust/Cargo1.99.0, MSVC14.44.35207/SDK10.0.26100.0, Ghidra12.1.4/JDK21.0.9 and Capstone5.0.6 were reused. Formatting, all-target warnings-denied Clippy and both Python AST checks pass. Initial validation stopped before original execution because the private scalar JSON was a record containing `results`, not a bare list. That schema read was corrected and fresh directories used. The first successful sweep correlated dispatch flags with side selection; an independent flag schedule widened coverage in the final sweeps. Clippy caught constant byte-shift identity expressions in the module and CLI; both were simplified before final builds. Draft evidence remains; no native fault, numerical mismatch or relaxed numerical tolerance occurred. Several guessed filename/wildcard reads failed harmlessly and were replaced by inventory-based reads.

## Runtime connection still required

Original wrapper `A727A0` dispatches every occupied transient contact in order before clearing its count, then separately handles persistent contact chains. The current owned world has only the transient pool. Wheel contacts also use the registered body shape; their relative points are converted to world points before solving by the existing contact-group builder. A runtime connection must include those contacts, preserve the active count separately from stable reusable capacity, use solved impulse writeback, publish the changed owner/frame prefix consistently, and roll back the entire tick on callback failure. Persistent chains, arbitrary notification implementations, dynamic other-car response and full asynchronous scheduling remain outside this scope.
