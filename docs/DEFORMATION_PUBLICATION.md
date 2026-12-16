# Deformation publication after geometry rebuilding

13 October 2026. `deformation_publication::calculate` adds the reached deformation-mode and body4 view branches of A03220 to the existing decay/velocity publication. It requires **C7F2=0 on entry**: collision-shape and wheel rebuilding must already have succeeded. It does not clear that flag or pretend to execute A01960. Existing legacy guards stay unchanged.

The admitted graphical collection is empty (carC8A4=0), with bounded12 light-state records and four wheel presentation records. Mutable observer D004 is absent, so original mode-one notification has no recipient. Mode1 still writes CDF4/CDFC=1 as original. Body4 invokes the original logical view consumers: the12 nonzero light states become2 only when sampled displacement, less the grid offset, exceeds the settings threshold; param2=false makes broken state sticky. The four wheel bytes follow sampled XYZ displacement, axle-specific start/range and the original f32-to-i32/clamp rule. Their native renderer consumer is the [screen AO fade texture](ROAD_MATERIAL_RESPONSE.md#vehicle-screen-ao-fade-texture): the bytes replace its outer four texels.

## Whole original comparison

Each debug/release profile independently passes **256 cases /34,875,392 complete bytes**, original/repeat/Rust exact: full21000-byte owned car, complete424-byte physical body and retained delta. Activity includes680 changed light-state words,166 cases with changed wheel presentation bytes and86 mode-one inputs. Cases use two verified source grids/settings and the purchased PARTS threshold, with authored deformation maps, light/wheel anchors and prior states, source/default and authored wheel thresholds, timers, velocities, modes and bypass controls. They do not claim original source view construction or new live observations.

27 guards /77 rejection or existing-output preservation outcomes pass. Foreign wrapper/settings/observer roles, nonempty graphical collections, pending shape rebuilding, invalid light/grid/wheel data and malformed framing reject before execution. The audit reconstructs requests/guards and verifies78 files and five current identities/profile, current executables and full output equality. It checks the complete permitted mutation set, physical velocity publication, immutable node/settings data and unchanged opaque owner words. A late invalid view test leaves earlier staged decay, mode and velocity changes uncommitted.199 regular libraries, formatting, all-target Clippy and Python syntax checks pass.

The original probe invokes whole A03220 with its real A03030,9EA4F0,9D1A90,9D1820 and other reached helpers. Stable setup/no pending rebuild prevents A01960 from being called. Owned wrappers/settings links are relocated and restored. Owner/physical canaries and the complete restored mapped image match; five private lazy-data pages are restored, code unchanged, no imports/TLS/entry point used. This is the bounded owned21000-byte context, not a complete original car factory/allocation proof.

Rebuilt legacy publication also matches its retained original256 calls /34,875,392 bytes per profile, including carried-state inputs. The shared numerical publication body was extracted without weakening the old public API; the new adapter validates and computes its additional branches explicitly.

## Source and caller facts

Aligned A033B5..A033EB supplies **car+C8A0** as the receiver for the view helpers. The view has a part collection count at4,12 state/position records at370 with32-byte stride, four threshold words at4F0..4FC, four wheel positions at500 and four output bytes at540.

99F380 initializes the state/position records and all four thresholds to file-backed CAFCD4=.1. Outer A0E880 writes carCD90..CD9C=.1 again after Standard construction (A0F479/A0F492). Settings1C00 is `PARTS.m_smashLightCluster`, with the same .1 default; both purchased Lacetti and BMW specify.1. These are static/source observations, not a whole original parser/factory execution claim.

Standard construction retains the owned settings token C7F8=D240. The source runtime normalizes DB0 to0 but leaves that settings token; future deformation initialization must fill/retain the corresponding owned settings and preserve existing history/A480=-1. The source reader's1054-byte FEMS prefix alone does not cover the view consumer at1C00. Further wheel consumers use FEMS fields1CB8 (`m_wheel_deformation_amount`, file default.25) and1CBC (`m_wheel_movement_level`, default.8); the actual purchased files supply.001 and1. These fields will be supplied from resources before enabling wheel rebuilding.

## Private evidence and failures

Under `local/behavior/`:

| Evidence | SHA-256 |
| --- | --- |
| deformation-publication-debug-20261013-final-01/validation.json | 4f8f55aef4fd752f6fb7184421af9ff9b9e2a165ef0b7c57521b6859c482279e |
| deformation-publication-release-20261013-final-01/validation.json | d0b6dd4d87145ecd0b24db70098e9e000c2803a0a77ea205e25b57abf7995901 |
| deformation-publication-audit-20261013-final-01.json | 8bd0e317bf865b326b1d2a9a110f9ab6444a564171b345140604d4cc1f10da1e |
| deformation-publication-legacy-20261013-final-01/validation.json | f4f1c37ab161966a7a3ae97341d529a6857a0271a44e5b4c886202c527b76b54 |
| deformation-publication-probe.exe | 826ea3c7ab08dfdfb50aa8d10ba0c91e8c73c4b5b7b4bf5651e71bc301c6b50e |
| target/debug/grid-deformation-publication.exe | 3cfb9ecb1255fe7f34192ed5602b3f0faf5f964f1fecdce07784d5d56dc0cfd0 |
| target/release/grid-deformation-publication.exe | f1ffa12ca0331d47aa90924e1872aac5866816bc68ef9964554ca7d52d91157c |

PE identity `aac46a6449522e26ddd1f8b0cf1a6075852e4aeecd97b7d121453c5ce4f34514`. Fresh surveys: `20261013T1801489678035Z/`, `20261013T1809174043830Z/` (27 bounded field references), `20261013T1811410391956Z/`; aligned `dirty-consumer-call-order-20261013.{json,txt}` and source/default/string reports with `dirty-view-source` / `dirty-wheel-source` prefixes. Installed Rust/Cargo1.99.0, Python3.12.14, MSVC14.44.35207/SDK10.0.26100.0, Ghidra12.1.4/JDK21.0.9, Capstone5.0.6 reused. No installation, desktop input or Steam/settings change.

The first pilot's complete original/Rust comparison passed, but its extra invariant incorrectly required the entire descriptor to remain unchanged. A03220's already-known decay/callback fields are inside that descriptor; the invariant now allows only C780/C784/C790/C794/C798. No arithmetic or tolerance changed. A test used invalid leading-decimal Rust literals and failed compilation; corrected before the199-test final run. Guessed file names/wildcard read errors were resolved through inventory. No native fault or numerical mismatch occurred.

Next stage actual collision geometry and whole wheel9BB1E0 state before calling this adapter. Then join source initialization/owned settings, both physical callbacks and source-world publication transactionally, with reset/replay and a refreshed playable build. Existing **df108f6656a6** remains current; no help or new recording is required from the owner.
