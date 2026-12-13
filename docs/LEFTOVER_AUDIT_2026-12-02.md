# Leftover audit of 2 December 2026: unfinished work that no tracker held

On 2 December 2026 the owner asked for a scan of every active and archived session for unfinished
work and emphasized its importance. This document holds the result. The
status column of section 2 tracks each item until it is closed, through Q29 in
[OWNER_QUEUE.md](OWNER_QUEUE.md).

## 1. Method

- Sources:
  - all 197 Claude Code transcripts of the project (15 October to 2 December, active and archived);
  - the three DRIG Codex threads;
  - the log entries F0001–F1100 (in full from F700, older ones only for features and owner requests).
- A script reduced each transcript to a digest: the brief, the wrap-up recaps, the final messages,
  and every paragraph that mentions unfinished work (1389 paragraphs in 138 sessions).
- Six reading agents listed every concrete leftover and checked it against origin/main `0aa86cb2`.
  They searched `log/`, [FIDELITY_BACKLOG.md](FIDELITY_BACKLOG.md), [OWNER_QUEUE.md](OWNER_QUEUE.md),
  [PROJECT_LOG.md](../PROJECT_LOG.md), the docs and the code. Each item got one of these classes:
  - done: a later entry did it;
  - tracked: an open row, Q or PROJECT_LOG line really covers it;
  - dropped or superseded: a recorded decision or a replacement covers it;
  - lost: no tracker holds it;
  - partial: tracked, but the tracker misses a part.
- The coordinator spot-checked the claims that a quick command could settle:
  - PROJECT_LOG.md is 34 756 bytes;
  - `ci.yml` has no fmt step;
  - the `readme-preview-v0.1.1` branch is still on origin;
  - `disassemble_packed_grid_shader.py` imports a sibling without a path;
  - the Codex worktree has 58 modified and 54 untracked files.
- The digests and the per-part results are machine-local under `local/leftover-audit/`. They hold
  transcript excerpts and are not published.

Counts (about 700 leftovers; duplicates across parts counted once in section 2):

| Part | Done | Tracked | Dropped/superseded | Partial | Lost |
|---|---:|---:|---:|---:|---:|
| Sessions 10-15..10-20 | 78 | 88 | 15 | 4 | 1 |
| Sessions 10-20..11-02 (with the coordinator of that time) | 53 | 37 | 17 | 5 | 5 |
| Sessions 11-03..11-27 | 34 | 72 | 12 | 11 | 6 |
| Sessions 11-27..12-02 (with the coordinator of that time) | 54 | 39 | 22 | 11 | 20 |
| Log entries | 37 | 23 | 12 | 6 | 15 |
| Codex threads | 7 | 3 | 7 | 8 | 4 |

Most lost items were "not covered" or "next" lines that stayed inside a log entry. The cause is the
one F1099 fixed: a session's "not done" list was not sent back to a session or put into a row. Since
F1099 the queue rule requires either.

## 2. Lost items

"Who" is `agent`, `owner`, or both. Bundles name the session that takes the item (section 3).
Size: S up to a few hours, M up to a day or two, L more.

### Tooling and process (bundle T)

| ID | Leftover | Source | Who | Size | Status |
|---|---|---|---|---|---|
| L01 | `tools/disassemble_packed_grid_shader.py` imports `disassemble_grid_shader` without putting its folder on `sys.path`, so it fails under `py -I` | 11-05 camera session | agent | S | done (F1118) |
| L02 | With a wrong game folder, `--list-tracks` and the event menu print nothing and exit 0; nothing checks the install | F909 | agent | S | done (F1118) |
| L03 | `tools\build_gate_nightly.ps1` never ran a full night (only the 19-minute repro) | F524 | agent | S | done (F1146): full 8 h night 2026-12-04 (108 runs, 28 failed, all classified; gate fixes for solo results and idle sleep; backlog rows 167, 168) |
| L04 | The older Ghidra runners (address_refs, field_stores, loader_survey, texture_survey) were never tried on the master project: test them or retire them | RE base, 10-21 | agent | S | done (F1118) |
| L05 | The daily disk cleanup has no free-space threshold (it did nothing at 6.7 GiB free) | 11-30 disk report | agent | S | partly done (F1118): rule in DISK_USAGE §13; the scheduled-task prompt (local/bundle-t/cleanup_prompt.md) needs the coordinator or owner to apply it |
| L06 | Sessions build in the debug profile (63 of 137 GiB in `C:\cargo-build`); cause not found | 11-30 disk report | agent | S | done (F1118) |
| L07 | PROJECT_LOG.md is 34 756 bytes, over its 30 KB limit (log_entry.py warns on every check) | F1090 era | agent | S | done (F1118) |
| L08 | Peak memory of nextest (one process per test) not measured on this memory-bound PC | F1090 | agent | S | done (F1118): nextest 117 s, test peak 2.83 GiB vs cargo test 1211 s, 4.40 GiB; no cap needed |
| L09 | The F888 build-lock limit kill was never seen on a real cargo build (stand-in tests only) | F1051 | agent | S | done (F1118) |
| L10 | `tools/prune_build_dirs.ps1` safety: refuse junctions and other reparse points, check that the hash dir is under the build root. It exists only on Codex's branch (`4621f80b`, G448/G451); main still runs `rd /s /q` without it | Codex thread | agent | S | done (F1118) |
| L11 | No Android aarch64 cargo check in prepush or CI after the F779 break | F779 | agent | S | done (F1118) |
| L12 | Bring the partial trackers of section 4 up to date | this audit | agent | M | done (F1118) |

### Distribution (bundle D)

| ID | Leftover | Source | Who | Size | Status |
|---|---|---|---|---|---|
| L13 | APKs get only a v3 signature, although v2 is passed and ANDROID.md says v2 and v3 | F1016, F1030 | agent | S | done (F1392): both blocks were always signed; plain `apksigner verify` checks only what minSdk 31 needs (v3). package_android.ps1 now also verifies v2 as for API 24-27 and fails without both |
| L14 | No Mac zip for RecompLauncher | RECOMPLAUNCHER.md | agent (Mac agent) | S | open |
| L15 | Mods: Android import picker for mods; merged directory listings | F1011 | agent | M | open |
| L16 | The README player text changed after F1005 is not mirrored to `site/content/*/_index.md` | F1008 | agent | S | done (F1392): EN and RU pages; README unchanged |
| L17 | RecompLauncher standard gaps: big-picture mode with controller menus, pad button icons, exit codes for a missing game, achievements, a graphics minimum | F1012 | owner picks, then agent | M | open |

### Career (bundle C)

| ID | Leftover | Source | Who | Size | Status |
|---|---|---|---|---|---|
| L18 | Ninja difficulty unlock (`unlockedDifficulty`) not ported | F756 | agent | S | done (F1134): `Career::unlocked_difficulties` [V 0x657280, 0x52EAE0]; the Race Options offer Ninja once the career won the top rank's International head-to-head. Career races still run at Normal: the port has no career Race Options (AUTHORED, unchanged) |
| L19 | Leaderboards lack the hire button (`driver_leaderboard_purchase_driver`) and the leaderboard speech | F792 | agent | S-M | done (F1134): Hire driver on the in-season Driver Rankings with the original's checks [V 0x546ED0, 0x4E1BC0, 0x4DA830] and rejection lines [V 0x547050]; the speech choice [V 0x59B3B0] is logged, not played (no front-end speech player) |
| L20 | Ravenwest guest cars not ported; nor the player's car and livery choice in an own-team field | F474 | agent | S-M | done (F1134): guest cars [V 0x638FA0, 0x649B70, 0x664310, 0x62BD60]. Player car and livery: the Select Car choice in the team livery; a driver offer's livery or a mod livery now reaches the race profile. The original's own-team entry (0x664030) sets neither and its setter was not traced [I] |
| L21 | The career end-to-end run does not cover a real season's opening money or the teammate share | F1093 | agent | S | done (F1134): the ignored test `a_career_from_an_empty_bank_reaches_le_mans_and_pays_the_teammate_share` starts from an empty bank, takes driver offers until the team is founded (opening money 12,900 of 52,900 earned), races open events, hires the cheapest affordable driver once the team mate slot opens, checks every payout and the team mate share, and drives Le Mans with him in season 2. Not done: a live autopilot season run in grid-app |
| L22 | Mod liveries in the career | F1011 | agent | M | done (F1134): a Livery row on the Car page of a model with mod liveries; saved per model; the player's car keeps it in the race |

### Audio (bundle A)

| ID | Leftover | Source | Who | Size | Status |
|---|---|---|---|---|---|
| L23 | Nobody listened to the impact work: the three-impacts-at-once limit in a 12-car race (F490), crash ducking (F496), gravel and grass kick-ups (F498). Replay sound (row 65) and the `wrap_oal` resampler (row 72) also have no listening check. Add them to the owner's listening checklist after measuring against captures where possible | F490, F496, F498 | agent, then owner | S | done (F1149: measured against six original captures, AUDIO_RESEARCH §46; start-pack limit, light hits, replay sound and the resampler settled; the Crashed duck and gravel/grass kick-ups could not be matched and are points 4–5 of the owner's checklist §47) |
| L24 | The original's 120-voice pool and voice stealing are not ported (AUDIO_RESEARCH §25) | F586, F589 | agent | M | done (F1149: AUDIO_RESEARCH §45; engines, tyres and collisions through the shared pool, differences listed there) |

### Phone performance (bundle P)

| ID | Leftover | Source | Who | Size | Status |
|---|---|---|---|---|---|
| L25 | Phone A/B splitting the two halves of the fast shadow filter (about 4 GPU ms without the present stalls), and the check that the next APK has no present stalls | F997 | agent (phone) | S-M | done (F1375: Xiaomi 13 Ultra, APK 0cf6b488 at 4f0f9559 bundled profile, 2 runs per arm: neither half repeats `fast`'s stalls (F997: 240 in 82 of 92 runs); one stall ≥150 ms each in `world_tap` (filter 2) and `car_once` (filter 4), none in default or `bevy`. GPU median: default 52.8 ms, `world_tap` 46.8 (−6.0), `car_once` 48.0 (−4.8). No default change without zoomed crops) |
| L26 | GPU cost of the original soft shadow filter (`GRID_SHADOW_CAR_SOFT`) on the phone | F677 | agent (phone) | S | done (F1375: original filter 1 against `bevy` (filter 0), same series: GPU median 52.8 against 40.5 ms (runs 44.0 and 36.9), median FPS 18.0 against 23.1; the original's soft filter costs about 12 GPU ms at this load) |
| L27 | Cost of dent deformation on the phone | dent session | agent (phone) | S | done (F1375: no steady cost; opponents' dents `lap_dpn` run in about 22 of 185 one-second windows per race and peak at 17–32 ms in one frame, about 32 frames over 2 ms per 190 s run; own dents `lap_dpo` peak at 3–5 ms. A dip source, not a mean cost. The `GRID_DENT_FAST=0` ABAB was not run) |
| L28 | The slab_allocator fix (row 139) was never checked in an Android race log | F1024 | agent (phone) | S | done (F1375: 0 `slab_allocator` lines in all 8 race logs of APK 0cf6b488; the owner's 31a276ca log of 2026-11-27 had 2) |
| L29 | ASTC encoding for GPUs without BC: only ETC2/EAC was built. Low value unless ETC2 quality or size is a problem | F203–F335 | agent (phone) | M | decided: not built (F1375: ETC2 memory equals BC within 0.8 %; whole-frame PSNR against the BC path 71–79 dB, above the 52.6 dB between two desktop GPUs on the BC path; the owner's Adreno 740 takes the BC path; no maintained pure-Rust ASTC encoder; reopen if a real non-BC phone shows an ETC2 artefact) |

### Simulation and robustness (bundle S)

| ID | Leftover | Source | Who | Size | Status |
|---|---|---|---|---|---|
| L30 | Android package test sometimes fails: the self-driving Viper wrecks at Washington (F951, again in v0.1.1); not investigated | F951 | agent | M | done for the wrecks (F1224): the autopilot/reference car got none of the AI grip inputs (request grips, grip factor 0x404C90); now it does, app autopilot wrecks 2/12 to 0/12, Lacetti pack retirements 17 to 2 over 20 seeds. The two leftovers are done. The lateral g gap followed a speed gap: the car manager's inter-car slipstream (0x9B2330) and the cars' activation byte +0x248 were missing; now ported (F1237), draft and clean acceleration match within about 0.2 m/s^2, Spa lateral g p95 at 50-60 m/s 1.55 against 1.50, Milan 1.85 against 2.04. The autopilot uses the AI aids (F1236). The launch matches the original to 4 s after the go. The port's rear half braked on the opening straight because AI cars yielded to, followed and were held behind AI cars by rules the original applies only to the player's car; fixed (F1273). With it the 60–68 m/s deficit is closed to within about 1 m/s (Milan leader 67.2 against 68.0 m/s at 10 s, field mean 66.3 against 67.0; 5th-gear clean and draft acceleration at 57–63 m/s within 0.15 m/s^2). The Milan bend gap is half speed, half line; the tyres are not the cause (F1250) |
| L31 | The Freestyle layout (Yokohama route_3, one car) cannot be soaked: "invalid required prototype lap gates" | F1017 | agent | S-M | done (F1215): a route without AI waypoints soaks with one car, chaos without autopilot; `--freestyle` option; 6 of 6 quick seeds pass |
| L32 | Two drift-soak retirements never examined: route_0 car 5 "ai-failure" at tick 2253, route_7 car 1 "terminal-damage" at tick 1839 | F1017 | agent | M | done (F1238): a live drift trace of the original (3 Yokohama races) shows that the original's Drift Battle fields come only from the `drift_battle` pool. F1225's soak ran touring Lacettis with touring brake lines, and that caused the overshoot. `grid-opponent-race --discipline drift_battle` now draws the pool field as grid-app does. The two corners no longer crash, and all 24 drift layouts exit 0. Two cars wedge against a barrier after a drift exit and retire by the 20 s stuck rule (Shibuya route_0, Yokohama route_2). Their recovery loop is the original rule: 2 s reverse/forward toggles, and no reset because rcResetAllowed is false. The Shibuya car is pinned by cushion pieces it broke loose (F1251). No port defect found; open only for a capture of the original in the same pose |
| L33 | traffic-jarama and donington-race in `scenario_progress.py` have no automated check (test still None) | F999 | agent | S-M | done (F1218): they run the built grid-soak and grid-opponent-race; both pass |
| L34 | 13 of 80 Donington chaos-prop seeds stop with "unsupported body event pool or query ownership" | F691, F697 | agent | M | done (F1214): fixed by F697; the rerun has 79/80 passing with no pool error. Seed 73 is the known brake-marker piece sinking (SOAK_TESTING failure row 4) |
| L35 | Basic-entity damage behaviours (35 templates, for example Le Mans armco) stay intact. Row 17 was closed with this still listed. One reader found the 35 collision templates done in F789/F804/F817, so check first whether the damage behaviours are a different thing | F653 | agent | M | done (F1213): the original never breaks basic entities, so the fixed boxes match; backlog row 164 closed, the vegetation tree link found on the way is row 179 |
| L36 | A detached panel pinned against a car that stopped for good (a disqualified derby car) jitters until the rule gives up after 20 s, then stays awake | F565 | agent | S-M | done (F1220): the lying rule leaves a panel alone after 2 s of turning without its face rising |
| L37 | Gate-link resync for drift routes with more than 4 gate links (research, then port) | F789 | agent | S-M | done (F1221): the original reseeks over all links only at race reset, AI enable and the resetTrackViewTimeout; ported, the 4-link rule is gone |
| L38 | Does the original cap a very long frame? Needs a live read of world +7C8 while the window is dragged. FRAME_STEPPING.md calls it a capture backlog item, but no capture row exists | 10-21 frame stepping | agent (capture on a free desktop) | S | done (F1216): yes, answered statically [O/D]. The frame clock smooths the delta and clamps it at 0.08 s. Physics runs in a 1/48 s sub-scheduler with at most 2 runs, so the largest step is 0.04 s. FRAME_STEPPING §1 corrected; the live confirmation read is written there, not run |

### Graphics (bundle G)

| ID | Leftover | Source | Who | Size | Status |
|---|---|---|---|---|---|
| L39 | Reflection views still turn facing foliage toward the main camera | F747 | agent | S-M | done (F1207: original rule, env maps draw only cards faced to the probe centre) |
| L40 | Tree impostor cards show small alpha holes at distance (brightness fixed in F721/F722) | F718, F719 | agent (crops) | S | partly (F1413): the original's -1 atlas mip bias, fewer holes; alpha to coverage rejected by eye; the rest is backlog row 282 |
| L41 | One common lamp optical fix, checked on BMW, Lacetti and Challenger (asked in G465/G473; last word G471 "pending exact native material inputs") | Codex thread | owner: Codex or Claude, then agent | M | open |

### Small single items

| ID | Leftover | Source | Who | Size | Status |
|---|---|---|---|---|---|
| L42 | The CI-built v0.3.0 `d3d9.dll` of the owner's fork differs in bytes from the tested local build and was never run in DiRT or GRID | F1098 | agent | S | done 2026-12-02: the v0.3.0 release DLL was run and fails on GOG GRID ([F1103](../log/F1103.md)); the CI-built v0.3.1 release DLL was run on GOG (menus, race) and Steam (startup), both pass ([F1110](../log/F1110.md)) |

## 3. Owner items found by the audit

| ID | Question or check | Source |
|---|---|---|
| O1 | Codex's worktree `C:\Users\debros\.codex\worktrees\grid-graphics-delivery\Reassembly` (branch `codex/grid-graphics-reflective-road`, HEAD `e3ba57fc`, last commit 2026-11-27) holds 58 modified and 54 untracked files in no git ref: logs G450 and G452–G481, `car_reflections/`, `ground_ao.rs`, `lamp_signals/lens.rs`, `route_cloth_cache.rs`, `source_diffuse.rs`/`.wgsl`, `source_ornament_light/`, `track_decals/`, `shadow_grid.rs` and more. Main's G440 cites G462, which exists only there. Have Codex commit it, or let the coordinator save it to a backup branch? **Owner, 2026-12-02: Codex commits it itself ("Codex will commit it"); the coordinator does not touch that worktree.** Related: nothing on main says when the branch lands (roadmap criterion 4; the 59-region parity program, the 27 untransferred commits) | Codex thread |
| O2 | The Le Mans night request (brighter rear running lights and lamps, a less white daylight sky, stronger stand shading; a 2.2 lamp gain was shown, no outcome recorded): does it still stand? | Codex thread (G455/G456) |
| O3 | L41: the lamp optical fix to Codex or to Claude? | Codex thread |
| O4 | Format the whole workspace once (about 4280 hunks) and add `cargo fmt --check` to CI: when? The diff conflicts with any uncommitted work, Codex's included | F913 |
| O5 | Rewrite git history to remove the usage figures that F937 deleted from the current files: yes or no | F937 |
| O6 | Persistent pipeline cache (a Bevy patch) to cut start time from 5–10 s toward 2–3 s; design done: yes or no **Owner, 2026-12-02: yes ("Yes, implement a persistent shader cache" (translated)); OWNER_QUEUE Q31, F1111 step 5.** Done: F1128 (Vulkan; new-exe first start 6.1 s → 2.4 s on Windows). | F848, F850 |
| O7 | Mac point-size resolutions as a menu option: yes or no | 11-26 |
| O8 | L17: which RecompLauncher standard gaps to close | F1012 |
| O9 | Delete the branch `readme-preview-v0.1.1` on origin (`44b67a2f`; F1035 applied it): word needed | F1035 |
| O10 | The weekly disk report task still runs from the OneDrive folder; the old task is paused, not deleted. Allow the coordinator to move it to `C:\Dev\Reassembly` and delete the old one? | 11-23 |
| O11 | Hardware checks: Predictive Back on Android 16 and a Bluetooth keyboard that passes only Escape and Back (F1027); Windows 10 as minimum (F1012); tilt steering on a friend's 120 FPS phone with the F636 cap (F636/F637); Linux audio, gamepads, older glibc, Steam Deck and case-sensitive data (Q5) | several |
| O12 | The token-retro process proposals of F733 (including a build machine): still wanted? | F733 |

## 4. Partial trackers to update (L12)

Each line names the tracker and the missing part.

- Row 16: say which of the 21 Yokohama drift flags (F783) the single-car tick still misses.
- Row 17 or a new row: see L35.
- Row 24: per-group physics materials of detached panels and other bodies, not only wheels.
- Row 36: stale text; Shibuya route_2 measured 0.03 spins per lap over 16 seeds in F805.
- Row 56: the F1017 Freestyle start and its soak gap (L31).
- Row 60: open (its first clause is struck through). The sponsor designer was done in F808; add the
  designer Undo (F807/F808). L18–L22 done in F1134.
- Row 65: add the replay-sound listening check (L23).
- Row 68: the T 4 test-drive lap-time layout, the Midnight Touge F 6 variant, byte 0x655 (F814).
- Row 69: leaving the post-race flow hides the board at once instead of playing its exit;
  `exitback`/`enterback` unused; timing not compared (F822).
- Row 70 or 71: the 120-voice pool (L24).
- Row 72: the `wrap_oal` resampler listening check (L23).
- Rows 83/10: the Yokohama Docks route_1 seed 3 repro through a `barrier_tall_fence_a` plate,
  about 57 spins per lap (F804/F806).
- Row 85 and ANDROID.md "What does not work yet": stale "not tried on a phone"; add the tilt
  failure on the friend's 120 FPS phone and the F636 cap check.
- Row 99: Le Mans route 1 and the Lacetti sweeps.
- Row 113: the window pop retest after warm-up.
- Row 122: the 0.24 versus 0.05 spread target and the interactive orbit-camera run (F747).
- Row 138: the F978 mod-archive diff.
- Q5: the Linux checks of O11.
- Q6: the half-black popup fade (F756, F773) and the original leaderboard list look (F792).
- Q9: stale; the topics were set on 11-30.
- Q14 and rows 97/98 (Mac 40+ FPS): F9 GPU timing unusable on Metal; pacer F985 and dynres F995
  unmeasured on Mac; F932 countdown fix unchecked on Mac; the wgpu mutex 5.6 %; page faults; DX12
  capture timeouts; tree billboards in the vertex shader; Donington transparent encode; the cold
  2–11 s loading freeze (F926).
- Q24: the GOG import on Android still needs the Steam grid.exe (F1088); the release notes must
  say so.
- PROJECT_LOG Android open line: the dent cost (L27), `check_visibility` and light visibility every
  frame (PERFORMANCE.md), the unnamed PostUpdate holder and about 11 ms of unconfirmed exclusive
  Render/PostUpdate time (F891).
- Capture backlog: the original AI's Normal lap time and a braking zone (AI_DRIVER_PORT.md); the
  shared RNG stream order between threads (MULTI_CAR_INTEGRATION.md); the long-frame cap (L38).
- Car data: whether the BMW 320si has an `exhaust` part (0x1F) with a non-zero loss (F339/F340);
  the other 29 default-setup values of 0x9C32F0 (SERIES.md, row 1 of the setup work).
- Build gate: the career screen and the APKs are not covered (F524).
- PERFORMANCE.md: the owner's windowed A/B of each present mode is only a doc note.
- Cockpit: the hand makes no reach at the 1→2 shift (COCKPIT.md, F1005).
- Garage lighting and reflections (GARAGE_WORLD.md) have no row.
- BARRIER_COLLISION.md section 5: stale (the pool overflow was fixed in F697).
- CAREER_SCREEN.md: stale; F793 gives AI cars their `lemans_restrictions.driver_id` (still
  unverified since F1000).
