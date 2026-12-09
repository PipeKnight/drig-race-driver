# Production wheel history and material grip (F108)

Recorded 8 October 2026. `wheel_history::calculate` independently reproduces original `009ba490` under supplied body/wheel/material/vector inputs, zero wheel+ec angle, fixed second body axis Y and inactive tyre table (factor one). The original whole calculator executes its grip and zero-angle trigonometric helpers without stubs, patches or writable mapped pages.

**364 cases / 3,276 words exact debug and release**: 24 analytic controls, all 84 installed MECHANICS scalar sets and 256 seeded supplied states. Outputs are two clocks (+b8/+bc), reset scalar+6c, recontact flag+fd, three history values (+11c/+120/+124), material stamp+128 and returned grip. Native material identities are opaque caller tokens; private reference pointers are normalized before comparison. Other field meanings/units remain qualified rather than assigning heat/wear names solely from arithmetic.

No contact increments both clocks, caps+bc at five, clears+6c, decays/clamps history+11c and clamps+120, leaving dirt history/stamp unchanged. Contact resets+b8, sets+fd only when the prior clock exceeds 0.5, and subtracts delta from a positive+bc without clamping a negative result. Boundary controls include adjacent f32 values around 0.5 and exact/overshooting clock caps.

With contact, the original computes lateral and spin-adjusted longitudinal slip from its pointed force view, takes their f32 norm, and evaluates the material speed grip. It multiplies wheel+138/+e4 through the returned x87 intermediate before a f32 store. `tyre_grip::extended` now exposes that intermediate so composition avoids an earlier f32 rounding. The original history updates additionally use supplied body scalars/flags, load operands, wear and dirt flags. Constants and multiplication order come from aligned instructions; source provenance of all body scalars is still open.

Building dirt increases+124 and records the supplied material identity; clearing dirt decreases it with only a lower clamp. The zero-angle alignment expression scales grip against the supplied contact normal/body direction and threshold. The wheel+ec angle's precise physical meaning is not established; this contract does not label it steering or camber.

Evidence `local/behavior/wheel-history-20261008-01/validation.json`, `02/validation.json`; original calculator `20261007T1821202118267Z/9ba490.c.txt`; `wheel-history-instructions-20261008.json` (use aligned 009ba490 through return009bab08), `wheel-history-constants-20261008.json`. Probe SHA **380074e0fac489cf8592134de0e88dea998cc08847677bb195f554a6a54cd419**. Initial comparisons found no numerical differences. The previous 1,394-case/4,182-word grip diagnostic regresses exactly in both profiles after the extended return refactor, `tyre-grip-extended-regression-20261008-01/`, `02/`.

**94 workspace tests**, formatting and warnings-denied Clippy pass, `wheel-history-tests-20261008.txt`, `wheel-history-final-clippy-20261008.txt`. Initial Clippy assignment-order warnings are retained; a scoped allowance preserves the original change-first arithmetic. Existing MSVC14.44.35207/SDK10.0.26100.0/Rust1.99.0/Python3.12.14 tools reused, no game/user-file changes. The table is deliberately inactive; installed table values being one does not prove live table/row activation. General wheel angles, actual incoming source states, main-update cadence, subsequent grip multipliers and force application remain separate.

## Nonzero wheel angles (F109)

`calculate_angled(input, angle, second_body_axis)` extends the calculator while `calculate` retains zero angle and second axis Y. Both original helpers receive f64-converted wheel+ec and return f64, subsequently converted to f32. The vector is `cosine * direction - sine * second_body_axis`; multiplication/subtraction and pair-grouped dot products remain f32 before the alignment square root and threshold.

**700cases/6300words exact debug/release**, `local/behavior/wheel-angle-20261008-01/validation.json`, `02/validation.json`: 364 former cases, 80 authored angle/normal/threshold combinations and 256 seeded rotated or bounded four-lane axes. Angles include both signs of zero, tiny values, quarter/half/full turns, ±1000 and seeded values within ±10000. This validates the supplied finite domain, not arbitrary-angle math-library equivalence. Original whole9ba490 invokes its original trigonometric routines; no helper adapters, patches, stubs or writable mapped pages. Probe SHA **30651ce6e289e5d34d98b159c04a8e53fc329075608149a1322c289840b1aaa0**.

Old56word mode remains exact in debug/release, `wheel-angle-regression-20261008-01/`, `02/`. **94workspace tests**, formatting and warnings-denied Clippy pass, `wheel-angle-tests-20261008.txt`, `wheel-angle-clippy-20261008.txt`. No numerical/check failures. Initial shell reads used incorrect crate paths and were corrected without edits. No tools installed or game/user files changed. The physical meaning of wheel+ec, source inputs, active table and full downstream vehicle-force behavior remain open.

## Tyre warm-up index and stock grip

9 December 2026. **The original updates a separate, dimensionless warm-up
index per wheel. Its effect on grip is disabled by the stock vehicle
initializer.** This is an interpretation of the arithmetic; no temperature
unit or official field name was recovered for this index.

- [D] `0x009BA490` adds a contact-dependent contribution to wheel `+0x11C`.
  The contribution depends on the wheel's activity, with terms for speed and
  the two tyre response lanes. Each update decays the result by a
  time-dependent factor and clamps it to `0..1`. This runs independently of
  the grip-enable byte. `0x00996BE0`, called by the vehicle reset `0x00A09CE0`,
  clears the index for all four wheels.
- [D] `0x00A00E10` calls `0x0098DB40` after the history update. If body
  byte `+0xB12` is nonzero, the helper multiplies grip by
  `1 - 0.15 * (1 - index)`: 85% when the index is zero, 100% at one.
  The adjacent `+0x120` wear and `+0x124` dirt terms are separate.
  [F110](GRIP_HISTORY_FACTOR.md) verified the conditional multiplier against
  the native helper with both supplied flag values.
- [D] The stock vehicle builder `0x00A0E880` clears body `+0xB12` at
  `0x00A0F2CC`. The full master displacement survey found two direct uses
  of that byte: this zero store and the grip check at `0x0098DB77`. No
  enabling write was found in the direct-use survey. This establishes
  the factory default and the conditional path; it does not exclude an
  indirect write or establish the byte's value in a live race.
- [D] Brake heat is a different wheel field, `+0x13C`, with a verified
  Kelvin-to-Celsius conversion in `0x009975D0`. See the
  [disc emission evidence](TREAD_NORMAL_DETAIL.md#brake-disc-temperature-and-emission).
  The diagnostic channel table `0x00993230` labels *Track Temperature*
  separately; the label is not evidence that tyre temperature is calculated
  in degrees.

Rust already carries the index and its gated modifier in
[`wheel_history.rs`](../crates/grid-world/src/wheel_history.rs) and
[`grip_history.rs`](../crates/grid-world/src/grip_history.rs).
This audit makes no simulation change.
