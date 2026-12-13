# Local chassis motion and source-update integration — F177

11 October 2026, Europe/Kiev. Independent Rust now extends the source contact, suspension, controls, wheel-force and assistance update through whole `9BE1E0 -> 9BDF30 -> 67C200`. This publishes a separate local chassis matrix at body `10..4C`, filtered acceleration at `50..5C` and two noise phases at `60/64`. It does not advance or replace the physical pose at `15E0..161F`.

## Recovered behavior

The complete original chassis routine consumes the current and previous linear velocity, physical side/forward axes, suspension heights, local wheel geometry, tuning coefficients and two owned sample tables. Its order is:

1. Filter acceleration with a clamped blend. Compute velocity difference times inverse delta before applying the blend. Project onto side/forward axes, clamp each projection and store the projected vector back as filtered history. Construct the visual offset from separately scaled projections.
2. Interpolate amplitude between two tuning endpoints according to speed. Advance both phases by `(rate * abs(delta)) * 20`. Subtract 60 once only when a phase is strictly greater than 60. Interpolate the first table to produce a clamped scale, then interpolate both tables to form X/Z noise.
3. Calculate suspension roll from left/right axle means and pitch from front/rear means. Combine roll, noise, up, acceleration offset and pitch in the observed instruction order. Normalize using the hardware `RSQRTPS` seed and original refinement.
4. Compare axle heights above their thresholds. The shared excess becomes translation height. Unequal excess produces a front or rear slope limit using wheel Z relative to the supplied center. When the normal exceeds that limit, reconstruct and normalize it from horizontal, perpendicular and up components.
5. Whole `9BDF30` clears normal W before constructing the basis. Whole `67C200` supplies cross products with positive-zero W. Calculate forward before conditionally negating all four side lanes when side X is negative; the forward vector is retained. Publish the normal times height as translation with W forced to one.

The phase boundary matters: exactly 60 is retained, so the first interpolation index reads the adjacent owned word. The next sample uses `(index + 1) % 60`. Rust and the native guard retain this behavior, require finite table storage through `248` and reject updated phases outside `[0,60]` before invoking original code. Replacing the comparison with `>=`, repeatedly wrapping arbitrary inputs or silently clamping the index would change the selected contract.

The SIMD reduction is `(Z product + W product) + (X product + Y product)`. Normalization preserves `(1 - (seed * square) * seed) * (seed * .5) + seed`. The acceleration, noise, slope and matrix operations retain their observed float grouping, including signed-zero publication. The decompiler's regrouping is not the arithmetic specification.

## Implementation and ownership

`grid-world::vehicle_chassis::apply` validates finite consumed operands, positive bounded delta, finite inverse delta, nonnegative projection caps, nonzero finite wheel spans and bounded updated phases. Equal interpolation endpoints are legal: the original (called unconditionally from `A043DC`) divides by the zero span, and its `comiss`/`jbe` clamp sends `x / 0` to 0 or 1. Only an exact `0 / 0` passes NaN into the visual matrix; the port takes 0 there [I]. The traffic car `tra` is the one source row with empty cells 340 onward, so both endpoint pairs read 0 (F1266). It clones the body, computes the complete stage, validates output and commits only on success. Nonfinite or singular normalization is rejected. Stored addresses remain opaque.

`vehicle_contact_update::apply_with_chassis` joins F175 vector preparation/source contacts, F173 controls/forces and F176 post-force assistance with this stage on a complete `Frame` clone. Failure preserves body, view, solver, material bindings and diagnostics. `grid-vehicle-force` adds source-backed `MF01` diagnostics; earlier modes retain their boundaries. Body-only `grid-vehicle-chassis` uses `MA01`, records of `0x2604` bytes, a maximum of 64 records and private create-new output.

The native adapter calls unchanged whole original helpers in the hash-checked isolated reference mapper. It executes no program entry point, imports or TLS callbacks, follows no foreign captured pointers and replaces no helper. One private lazy-math data page at `E58000` becomes writable with its prior protection saved; its original contents are restored before each case and on cleanup. Executable sections are compared against their initial bytes. The fastcall bridge with dummy EDX preserves ECX plus stack-float `thiscall`. The embedded manifest is `asInvoker`, `uiAccess=false`; x87 uses 53-bit nearest rounding.

The joined reference explicitly composes four adapters: source vector/suspension/grip, prepared controls/forces, post-force assistance, then chassis motion. Rust uses one API call. Each original/repeated-original/Rust branch carries its own outputs with the existing authored history transfer. Source geometry and full material mechanics are used. Earlier controls/history, tuning/table inputs and material-table binding remain supplied; this is not whole `A03670` or a world tick.

## Verification

| Comparison, per debug/release profile | Calls | Complete bytes | Guard outcomes |
|---|---:|---:|---:|
| Whole chassis: 320 initial + 512 carried | 832 | 8,097,024 | 92 |
| Source contacts/forces/assists/chassis: 120 initial + 192 carried | 312 | 4,799,808 | 75 |
| Fresh prior F176 post-force regression | 1,549 | 15,074,868 | 102 |
| Fresh prior F176 source integration regression | 312 | 4,799,808 | 71 |

Every compared word and repeated-original result matches. Standalone coverage includes 802 matrix changes, 527 filtered-acceleration changes, 780 phase changes and 698 nonzero translations. Controls include speed/blend clipping, tilted bases, retained fourth lanes, unequal front/rear heights, zero rates and phases around/exactly 60. The physical pose is independently asserted unchanged by the chassis stage.

The joined path has 312 chassis-matrix and acceleration changes, 292 phase changes, 101 source contacts/nonzero grips, 1,227 wheel-spin changes and 17 active post-force angular recoveries. It preserves the physical pose produced by the preceding source suspension stage. Guards cover nonfinite operands, unsafe phases, zero spans, invalid delta, framing and existing-output preservation. A late arithmetic-overflow case returns a checked failure from both original and Rust adapters. Unit tests prove local/physical separation, rollback after acceleration computation and whole-frame rollback after completed contact, controls, solver and assistance execution.

All **134 library tests** pass: 113 world, 20 formats and one tools. Formatting and all-target warnings-denied Clippy pass. Python syntax and the final report audit are recorded with private evidence.

## Noise tables (row 160, December 2026)

The two owned sample tables are filled once per car by **0x996AD0** (`chassis_noise_tables_init`) [D]. The outer car constructor A0E880 calls it at 0xA0EB52. The car reset A09CE0 calls it again at 0xA09DB0, in the `param_1 == 0` branch after 996C70, 996BE0 and 996D80. The routine:

1. zeroes both phases at car +0x60 and +0x64;
2. loops 60 times. Each pass draws two CRT `rand()` values (0xBF4DA7) and maps each one as `((rand() & 0xff) − 127.5) · 0.0078431377`. The SSE single-precision constants are at 0xD15434 and 0xD15430 (bits 0x3C008081, about 1/127.5). The first value goes to table 0 (car +0x68 + 4i), the second to table 1 (car +0x158 + 4i).

Every entry is therefore one of 256 evenly spaced values in [−1, 1]. Table 1 ends at +0x247. The flag bytes +0x248/+0x249 are not touched.

The port ran the chassis model on zero tables: `interp(table, phase)` was always 0, so the noise term vanished at every speed. That is the missing standing-car tremble the owner reported (row 160).

Since row 160, `StandardCar::fill_chassis_noise` (grid-tools) ports 996AD0, and `Runtime::load` calls it for every car: the player, opponents and soak cars.

- **[I] seed.** The CRT stream is per OS thread and starts at 1 (docs/CAR_TO_CAR_DEFORMATION_RESEARCH.md Q3). The original's values depend on how many `rand()` calls that thread made before the car was built, so they cannot be reproduced statically. The port uses the car's loader seed (200679 for the player, 200679 + i for opponents) as the CRT state. The distribution and the amplitude are the original's; the exact sample sequence is not.
- **Not ported.** The refill on reset (A09CE0) is not ported. The tables keep their load-time values, which changes only the sample sequence.

The noise amplitude comes from the shipped CSV, the same for every car:

| Field | CSV column | Value | Meaning |
|---|---|---|---|
| 0x14B4 | 351 | 0.0004 | amplitude at standstill and up to 10 m/s |
| 0x14B0 | 350 | 0.002 | amplitude from 30 m/s up |
| 0x14AC | 349 | 10 | low speed endpoint |
| 0x14A8 | 348 | 30 | high speed endpoint |
| 0x14C4 | 353 | −0.45 | table 0 scale: lower bound |
| 0x14C0 | 352 | 0.05 | table 0 scale: upper bound |
| 0x14C8 | 354 | 0.1 | rate of phase 1 (+0x64) |
| 0x14CC | 355 | 1.0 | rate of phase 0 (+0x60) |

The noise adds at most `amp · √2` to the up normal's X/Z before normalisation. At a standstill that is a tilt of at most 0.0004 · √2 rad, about 0.032°. The phase-0 rate gives 20 samples per second, so the samples come from a 3 s loop. Because the scale is clamped from table 0, part of that time is still.

**Measured in the port** (ignored test `standing_cars_tremble_on_the_chassis_noise`, GRID_GAME_ROOT). Six cars (lac, bmw, vip, c5r, sky, stk) on the Donington grid, held as the app holds them in the countdown (handbrake, idle, a full-throttle blip of 0.48 s every 3.2 s), 1000 ticks after 200 ticks of settling, run in lockstep with the same car on zeroed tables:

- the noise tilts the up row by at most 0.0305° (RMS 0.0115°, at most 0.0178° from one tick to the next) and changes it on 730 of 1000 ticks;
- the numbers are the same for every car, because the CSV values and the seed are the same;
- the car never exceeds 0.06 m/s, so the amplitude is the standstill 0.0004;
- the physics pose is bit-identical with and without the tables: the chassis matrix feeds nothing back.

0.0305° is within the 0.032° bound above. On a 1080p frame with a 70° vertical field of view it is about one pixel at the edge of a mounted view.

**Live evidence of the original** (2026-12-13, Fnew-grid-tools-cpu-time-test-no-long-cf5c) [V]. `capture_grid_camera.py sample` read car +0x10 every 2 ms of wall time from the research copy, in the foreground with macro input, on Long Beach with the Viper. Analysis: `local/orig-cap/an160w.py` (steps deduplicated on the physical pose, tilt of the up row from the window's mean, and the residual after a centred 9-step mean, which removes slow suspension motion):

| window | engine speed +0x1894 | speed | steps | tilt from mean, max / RMS | per-step max | residual max / RMS |
|---|---|---|---|---|---|---|
| standing, idle (3 s) | 74 | ≤0.006 m/s | 210 at 70/s | 0.0284° / 0.0143° | 0.0156° | 0.0232° / 0.0085° |
| held in the start countdown, revving (6.9 s) | 105..657 | ≤0.025 m/s | 289 at 42/s | 0.0754° / 0.0221° | 0.0166° | 0.0225° / 0.0067° |
| standing, idle after a stop (4.5 s) | 74 | ≤0.017 m/s | 332 at 74/s | 0.1705° / 0.0295° | 0.0169° | 0.0195° / 0.0069° |

- The original runs 9BE1E0 while the car is held at the start: the pose and car +0x10 change on almost every step in the countdown, and the up row changes on 86–89 % of steps.
- The tremble is the same at idle and while revving: the per-step and residual amplitudes do not grow with engine speed. Its spectrum has no peak; it is noise per physics step, not an engine frequency. This matches the noise-table source and confirms that no RPM-driven source exists.
- The larger tilt from the mean while revving and after the stop is slow body motion (dominant 0.4–0.7 Hz): torque reaction and settling, not tremble.
- The port matches: 0.0305° max and 0.0115° RMS at a standstill against the original's 0.0284° and 0.0143°.

The original draws the car on the same frame. car_scene_update 0xA18460 calls model_frame 0x9AE3A0 for the car's scene node, so the body, the cockpit (`interiorRoot`) and the mounted cameras all carry this matrix. Since row 160 the app draws every car on `camera::drawn_frame` (model frame · T(−car +0x1630)), through `DrivingState::shown_pose`. With identity rows this is exactly the physics pose. The drawn body therefore also gets the acceleration lean and the suspension roll and pitch that row 66 listed as missing.

## Failures, scope and next work

- Native compilation initially rejected a shadowed local under `/WX`; it was renamed before execution. An unnecessary Rust parenthesis warning was removed. Refactoring the shared integration test removed its implicit `f32` type anchor; an explicit float type fixed the compile error before running it.
- Clippy proposed commuting an addition and replacing the explicit original sign multiplication. Scoped allowances retain the observed operand order; the repeated check passes. No numerical mismatch or native fault occurred in the chassis comparisons.
- The first debug draft had 84 guard outcomes. Final comparisons add late arithmetic overflow, malformed framing and output preservation, giving 92. The joined draft already matched; final reports use the complete 75-outcome guard suite.
- The shared native adapter was rebuilt and both preceding F176 comparisons rerun in both profiles. A changed adapter hash reflects the shared-source dispatch change; original executable code remains byte-identical during each run.
- No whole driver, full source vehicle initialization, physical-world connection, Bevy driving or completed lap is claimed. The dated progress estimates remain unchanged. Next recover the earlier `A03670` state/control/history interval and authoritative world transfer; do not advance the pose twice when joining existing source suspension and physical scheduling.

## Private evidence and reproducibility

All reference bytes and generated records remain ignored under `local/behavior/`:

- Whole chassis finals: `vehicle-chassis-20261011-debug-final-01/validation.json`, `vehicle-chassis-20261011-release-final-01/validation.json`.
- Joined finals: `vehicle-contact-chassis-20261011-debug-final-01/validation.json`, `vehicle-contact-chassis-20261011-release-final-01/validation.json`.
- Fresh regressions: `vehicle-post-force-chassis-regression-20261011-debug-01/`, corresponding `release-01/`, and `vehicle-contact-assists-chassis-regression-20261011-debug-01/`, corresponding `release-01/`.
- Surveys: `20261010T2054199422959Z/9be1e0.c.txt`, `20261010T2057582065641Z/9bdf30.c.txt`, `20261007T1659177524167Z/67c200.c.txt`. Aligned `vehicle-chassis-aligned-20261011.json`, corrected tail `vehicle-chassis-tail-aligned-20261011.json` and constants `vehicle-chassis-constants-20261011.json`. The first tail range started before an instruction boundary; ignore its first two artifacts and use the corrected aligned tail.
- Test log: `vehicle-chassis-library-tests-20261011.log`. Preservation: `local/scene/preservation-20261011-vehicle-chassis.json`, **11 October 00:09:39.139804 UTC**, all 130 original resources and executable unchanged.

Reference SHA-256 `aac46a6449522e26ddd1f8b0cf1a6075852e4aeecd97b7d121453c5ce4f34514`. Native chassis adapter `dcd1acc2ac1af95b60fee4ca0465a13b68149a6f6476d4cd272ef432fe1fece9`; chassis CLI debug `e0f567d2c30440be69c759d74b64a725231872658b3eb6a5f422bd2418a38121`, release `35261b009aa2ce5b617c879b764247339c26f491a26da003f26c772114b67371`. Rebuilt F176 native adapter `053adf83fc38bf171ca167999f107d23729a6ad326635af719ea7f52822490cb`. Per-execution hashes are retained in each report.

Existing tools reused: Rust/Cargo 1.99.0, Python 3.12.14, MSVC 14.44.35207, Developer Prompt 17.14.41, Windows SDK 10.0.26100.0, Ghidra 12.1.4/JDK 21.0.9 and Capstone 5.0.6; Bevy 0.19.1. Native flags `/W4 /WX /O2 /MT /std:c17 /fp:strict /arch:SSE2`. No installation, desktop input or game/settings edits. Desktop permission was renewed during this work; the expired overnight automation remains paused.

Build using `build_vehicle_chassis_probe.cmd`, the existing prior adapter scripts and `cargo build -p grid-probes --bin grid-vehicle-chassis --bin grid-vehicle-force --locked` (also release). Run `validate_vehicle_chassis.py` and `validate_vehicle_contact_chassis.py` with fresh private output directories and explicit `--profile debug|release`. Regress using the preceding F176 validators.
