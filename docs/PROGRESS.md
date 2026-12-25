# Progress measurement

How far DRIG is from the original Race Driver: GRID (2008), in three numbers: how much of the
original **game code** is documented, ported and verified; how much of the original **content**
(routes, cars, disciplines, modes) works; and how many fixed **gameplay scenarios** pass. The
numbers live in [progress/progress.json](progress/progress.json), the README badges read
`progress/badge-*.json`, and [progress/history.tsv](progress/history.tsv) with
[progress/history.svg](progress/history.svg) keeps one row per measurement day, reconstructed back to
the start of the project on 2026-10-06 for the code (section 8). The chart's legend lists, in this
order: Game code documented, ported and verified; Content working; Gameplay scenarios passed
(passed / total from the history); and Engine code matched, the share of the Neon engine library's
(Neon is the name `grid.exe` uses for the core of the engine released as EGO; re/OBJDIFF_PILOT.md, "Scope")
code that hand-written C++ reproduces byte for byte (objdiff), from
[progress/matching.tsv](progress/matching.tsv) (section 8). Series measured only from a later day
(content and scenarios 2026-11-30, engine code 2026-12-07) start at their first measurement; the
README says so in text, not in the legend.

![DRIG progress history](progress/history.svg)

## 1. Current numbers

<!-- progress:code -->
Measured 2026-12-25 on `06d64be07300`.

| Original game code | By bytes | By functions |
|---|---:|---:|
| **Ported** | 1,258,059 of 5,677,316 (22.16%) | 1,716 of 22,246 (7.71%) |
| of which **verified** | 374,048 of 5,677,316 (6.59%) | 514 of 22,246 (2.31%) |
| **Documented** | 2,251,786 of 5,677,316 (39.66%) | 3,950 of 22,246 (17.76%) |

- Original **content** working: **78.9%**, the mean of five categories (routes 89.1%, cars 88.6%, formats 77.8%, disciplines 88.9%, modes 50.0%; section 4).
- Gameplay **scenarios**: **12 of 12** passed in the last local run with game data (2026-12-25, `06d64be07300`), and CI can pass at most 6 of 12 (section 5).
- DRIG's **Rust code**: 390,204 non-blank lines in 729 files under `crates/` without the probes, plus 23,698 lines of one-off research probes in `crates/grid-probes`.

The game code is 77.0% of the 7,372,082 bytes in the executable's 31,893 functions, which is 5,677,316 bytes in 22,246 functions. The rest is not counted:

- 14.4% (5,298 functions) is replaced by the engine (Bevy, Rust readers): the PSSG renderer, the Neon platform layer, file and archive I/O, and the database runtime.
- 8.2% (3,037 functions) is third-party and runtime libraries: CRT, DemonWare, FreeType, zlib and the advertising SDK.
- 0.4% (1,312 functions) is compiler-generated initializers: dynamic initializers and `atexit` thunks.

| Subsystem (game code) | Bytes | Documented | Ported | Verified |
|---|---:|---:|---:|---:|
| Physics & vehicle | 1,216,100 | 48.1% | 24.6% | 6.3% |
| AI drivers | 367,744 | 45.8% | 27.2% | 21.3% |
| Race rules & career | 787,376 | 32.3% | 21.9% | 14.6% |
| Camera & replay | 639,074 | 41.4% | 25.7% | 2.9% |
| UI & front end | 886,943 | 24.9% | 14.4% | 3.4% |
| Audio | 666,028 | 38.7% | 29.1% | 2.3% |
| Rendering & effects (game side) | 1,019,855 | 44.8% | 18.0% | 3.6% |
| Input & force feedback | 49,338 | 33.5% | 17.1% | 0.0% |
| Loading & data | 44,858 | 58.6% | 23.3% | 7.8% |

Only 37.9% of the game bytes have a subsystem from their own symbols.tsv rows. The rest take it from a neighbour (section 3.4).
<!-- /progress:code -->

The game share is uncertain within 74.6-81.3% (section 3.5).

The figures between the `progress` markers in this page are written by `tools/progress_report.py`;
edit the text around them, not inside.

## 2. Prior art

| Project | What it counts | Fit for DRIG |
|---|---|---|
| [objdiff](https://github.com/encounter/objdiff) and [decomp.dev](https://decomp.dev) | Matching decompilations: the share of code bytes (and of functions) whose recompiled object code matches the original byte for byte, per translation unit; decomp.dev keeps the history graph and serves badges | Byte-weighted totals, per-unit breakdown, history and badges are reused here. Byte matching is not: DRIG is not a recompilation, so no function can "match" |
| [isledecomp](https://github.com/isledecomp/isle) with [reccmp](https://github.com/isledecomp/reccmp) (LEGO Island) | Source comments carry the original address of each function (`// FUNCTION: LEGO1 0x...`); the tool reports the share of functions found and their assembly similarity | DRIG already annotates Rust code with original addresses, and `tools/re/mine_symbols.py` collects them into [re/symbols.tsv](re/symbols.tsv); those annotations are the "ported" signal below |
| re3 (GTA III), OpenRCT2 in its first years, [OpenGOAL](https://opengoal.dev) (Jak and Daxter) | Ports that replace original code piece by piece and count the original functions (or files) already replaced | Closest in kind: DRIG rewrites behaviour in Rust instead of matching instructions, so "share of original game code ported" is the headline |

DRIG therefore reports a port-progress measure in the style of the last group, weighted by bytes like
objdiff, and found through reccmp-style address annotations. None of these projects publishes a
content or scenario measure; those two are DRIG's own, because a behavioural port can cover code
without the game working.

### Measuring machine-code matches separately

The original Windows `grid.exe` is a linked 32-bit x86 PE. An objdiff pilot needs two
relocatable x86 objects for the same unit. Keep the unpacked reference binary and the
extracted object private. Record its build ID or SHA-256, the unit's original address
range, and the symbol and relocation mappings used to extract it. Build the matching
source unit for 32-bit x86 COFF with a recorded compiler, flags and calling convention.
Start with one small leaf function whose boundaries and inputs are already verified.

Point `target_path` at the reference object and `base_path` at the candidate in a local
`objdiff.json`, with both build switches off if the two files are already built. Run
`objdiff-cli report generate -p PATH_TO_PROJECT -o report.json`. Check the mapped symbols
and report both the number of comparable functions and the exact-match count. Keep the
pilot's denominator local to the units actually compared.

This comparison can run on macOS, Linux or Windows. The arm64 macOS objdiff CLI can
compare x86 COFF inputs. A Windows setup may help when the original compiler or the
team's unpacked Ghidra project is hosted there.

**First pilot (December 2026, [re/OBJDIFF_PILOT.md](re/OBJDIFF_PILOT.md)).** Twenty small
`[V]` functions (15–158 bytes, mostly leaves with Rust ports) were delinked by
[`tools/re/objdiff_pilot.py`](../tools/re/objdiff_pilot.py) and compared by objdiff-cli 3.8.3
with C++ candidates ([re/objdiff_pilot/](re/objdiff_pilot/README.md), published with the
owner's approval). The compiler was the real VC8 family: MSVC 8.0 SP1
(`cl` 14.00.50727.762), extracted from Microsoft's Windows SDK for Vista (February 2007)
ISO, with `/O2 /GS- /EHsc /GR /fp:fast /arch:SSE2`.

- Result: **20 compared, 9 exact, mean fuzzy 83.20%**. The denominator is only these 20
  functions.
- The objdiff project and its report (no original bytes, only names, sizes and match
  figures) are committed as [re/objdiff_pilot/objdiff.json](re/objdiff_pilot/objdiff.json)
  and [re/objdiff_pilot/report.json](re/objdiff_pilot/report.json). The report measures the
  Neon engine library (3,959 functions, 994 KiB of code), not the whole executable: 57,592 of
  1,018,108 code bytes match exactly (5.6568%, 408 functions), fuzzy 8.0157%, in the 5% push
  that followed the matching-rate trial (OBJDIFF_PILOT.md, "Matching rate" and "5% push"). CI uploads it as the `GRID_PC_report` artifact on every push to main;
  see OBJDIFF_PILOT.md, "Published report".
- Per function: u01 total_reputation, u02 wheels_in_contact, u05 additional_ground_clearance,
  u09 set_gear_request, u11 ai_set_target, u12 touge contact, u17 Mt ctor,
  u18 final_boundary_reset_ctor and u19 find_substring score 100%. u16 97.35, u07 98.75,
  u21 91.05, u15 87.50, u08 84.29, u20 69.13, u06 60.00, u13 54.74, u14 43.70, u10 39.91,
  u03 37.50.
- The game was built with SSE scalar floats (`/arch:SSE2`) and without `/fp:precise` float
  spills.
- The MSVC 14.44 stand-in scored 1 exact and 45.31%. It is secondary and its exact count is
  not a result.
- Open: whether the game used VC8 RTM or SP1.

## 3. Code

### 3.1 Inputs

- `local/re-cache/functions.tsv` (main checkout, private): every function of the master Ghidra
  analysis of the unpacked executable, 31,893 entries with start and end. A function's size is
  `min(end + 1, next entry) - entry`, because a few Ghidra ends overlap the next function.
- [re/code_regions.tsv](re/code_regions.tsv): which address ranges are game code, replaced
  engine layers, libraries or compiler-generated code (3.2).
- [re/symbols.tsv](re/symbols.tsv): every address the project's docs, log and Rust comments cite,
  with the citing doc, the Rust port and the confidence of the claim.

### 3.2 Classification: game, replaced, library, generated

`tools/re/derive_code_regions.py` assigns every function a class and group. The MSVC linker
keeps each object file and each static library contiguous, so the same library forms one address
range; the tool finds those ranges from evidence:

1. **Direct evidence**, at most one tag per function, in priority order: a Ghidra Function ID
   match (CRT); a string the function references that matches a library signature (zlib and
   FreeType messages, DemonWare `bd*` classes, `PSSG`/`PError` renderer classes, `neon::Ne*`
   allocator and thread messages, file system, archive and database errors); a symbols.tsv row
   inside the function citing a non-rendering subsystem doc (game). Strings outrank docs because
   docs also cite library helpers that game code calls; rendering docs count for neither, because
   they study the PSSG middleware as well as game-side effects.
2. **Fill**: a function without evidence takes its neighbours' tag; a gap between two tags is
   split at its midpoint.
3. **Smoothing**: the run with the least evidence below `MIN_EVIDENCE` (3) has its tags dropped
   and step 2 repeats, until every run has enough. A string or Function ID tag counts 1, a doc
   tag `DOC_WEIGHT` (0.5). This removes inlined library templates in game code, a doc citing a
   CRT maths helper, or a single stray string.
4. The tail after the last library evidence (dynamic initializers, `atexit` thunks, class
   registrations) is `generated/initializers`.

| Class | Groups | Counted as |
|---|---|---|
| game | everything else, including the Neon **physics** engine (DRIG ports it as `grid-world`) | the headline denominator |
| replaced | `replaced/renderer` (PSSG renderer, shaders, scene graph), `replaced/platform` (memory allocators, threads and waitables, DirectInput, video player, Direct3D setup), `replaced/data_io` (file system, ToC/AES archives, the EGO database runtime) | not counted as unported: Bevy, the Rust standard library and the independent `grid-formats` readers provide these layers |
| library | `library/crt`, `zlib`, `freetype`, `demonware` (online), `ad_sdk` (in-game advertising) | excluded |
| generated | `generated/initializers` | excluded |

`--probe START END` lists the signature hits and top strings of a range for review; its output is
exploration only and is never committed. The committed table holds only ranges and counts.

### 3.3 Status levels

From the symbols.tsv `func` and `label` rows whose address falls inside the function, the highest
that holds:

| Status | Rule | Meaning |
|---|---|---|
| unknown | no row | not yet studied |
| documented | a row citing a doc under `docs/` | its behaviour is described |
| ported | a row whose `port` is a Rust path outside `crates/grid-probes` | Rust code cites the address as its source |
| verified | ported, and the row's confidence is `[V]` | the claim was checked against the original (a differential test, a capture or a static proof) |

Percentages are **cumulative** (ported includes verified, documented includes both) and are given
both by **bytes** (like objdiff; large functions weigh more) and by **function count**.

### 3.4 Subsystems

`tools/re/subsystems.py` maps each project doc to a subsystem (physics and vehicle, AI, race rules
and career, camera and replay, UI, audio, game-side rendering, input, loading and data). A game
function's subsystem comes from the docs its symbols.tsv rows cite (majority); a function without
one takes its nearest assigned neighbour's inside the same game run, and a run without any stays
"Unassigned". `subsystem_direct_share_bytes` in progress.json says how much was assigned directly.

### 3.5 Uncertainty

- **Observation**: about 14% of functions carry direct evidence; the class of the rest is inferred
  by the fill. Varying `MIN_EVIDENCE` over 2, 3, 5 and `DOC_WEIGHT` over 0.25, 0.5, 1.0 moves the
  game share between **74.6% and 81.3%** of all function bytes, the replaced share between 10.2%
  and 16.1% and the library share between 7.6% and 8.9% (measured 2026-11-30). With doc tags at
  full weight, documented game helpers absorb parts of the Neon platform layer.
- **Interpretation**: the Neon engine library (0xA65000-0xBEBBF7) interleaves physics with
  platform, database and file-system code in small object files; the fill places its boundaries
  only to within a few functions.
- **Ported is a proxy**: a Rust comment citing an address shows the port follows that function,
  not that every path of it is reproduced. Verified relies on the confidence tag of the citing
  row, which describes the documented claim.
- symbols.tsv rows exist only where the project needed an address; unknown game code is therefore
  partly code DRIG already reproduces from behaviour without citing addresses.

## 4. Content

[progress/content.tsv](progress/content.tsv) lists the original content in five categories, one
row per group of items in the same state, with the evidence (doc section or log entry):

| Category | Original total | Source of the total |
|---|---|---|
| routes | 92 route folders | FLOATING_AUDIT.md, TOUGE.md (the `track_model` table has 99 rows; the 7 extra rows are unexplained) |
| cars | 44: 43 drivable cars and the traffic car | CAMERA_VIEWS.md (44 cars ship a `cameras.xml`, one is traffic); RACE_HUD.md counts 45 car CSVs, the 45th is unexplained |
| formats | 9 `competition_format` rows | DISCIPLINES.md section 1.1 |
| disciplines | 18 `discipline` rows | DISCIPLINES.md section 1.2 |
| modes | 5: Race Day, GRID World career, Time Trial, test drive, multiplayer | interpretation from the flow.bin prefixes (FRONT_END_FLOW.md) and the main menu; DLC is out of scope |

A **working** item is offered in the app and runs; **partial** runs with known gaps, or loads and
laps but is not offered yet; **missing** does not run. A category scores working = 1, partial = 0.5,
and the content number is the mean of the five category scores (equal weight, so the five modes
count as much as the 92 routes). The states come from the docs and the event menu code at the
time of measurement (2026-11-30, inventory by route, car and discipline); they are claims of the
cited entries, not a fresh run of every item.

<!-- progress:content -->
Measured 2026-12-25:

| Category | Original items | Working | Partial | Missing | Score |
|---|---:|---:|---:|---:|---:|
| routes | 92 | 77 | 10 | 5 | 89.1% |
| cars | 44 | 35 | 8 | 1 | 88.6% |
| formats | 9 | 5 | 4 | 0 | 77.8% |
| disciplines | 18 | 14 | 4 | 0 | 88.9% |
| modes | 5 | 1 | 3 | 1 | 50.0% |
| **Content** (mean of the categories) | | | | | **78.9%** |
<!-- /progress:content -->

## 5. Gameplay scenarios

[tools/scenario_progress.py](../tools/scenario_progress.py) runs the fixed, versioned scenario
suite (v1: 12 scenarios). Six scenarios need the original game data (two of them run the built
`grid-soak` and `grid-opponent-race` instead of a cargo test), so **CI can pass at most 6 of 12**;
its score is capped by game data, not a regression. progress.json also records the last local run with `--game-root` (date, revision,
passed, failed, not run, and the status of each scenario).

<!-- progress:scenarios -->
| Scenario | Check | Local run with game data (2026-12-25, `06d64be07300`) | CI |
|---|---|---|---|
| `lap-timing` | Three laps, best lap and finish time | passed | runs on every push |
| `lapped-opponent` | A lapped opponent still owes the full race distance | passed | runs on every push |
| `timed-race` | A timed race ends at the limit and ranks by progress | passed | runs on every push |
| `flashback-limit` | Jumping in uses one flashback until the allowance runs out | passed | runs on every push |
| `drift-scoring` | A drift accumulates score, changes rating and banks points | passed | runs on every push |
| `career-payout` | An event pays prize money, reputation and sponsors | passed | runs on every push |
| `bmw-tour-grid` | BMW Si Tour layout order, lap counts and starting field | passed | needs game data, not run |
| `le-mans-payout` | Le Mans pays by class out of the event prize pool | passed | needs game data, not run |
| `rookie-career` | Driver offers lead to forming a team with the shipped career tables | passed | needs game data, not run |
| `drift-settings` | The shipped drift settings match the decoded values | passed | needs game data, not run |
| `traffic-jarama` | Jarama route 1, quick seed 22: 5,000 ticks with no soak failure | passed | needs game data, not run |
| `donington-race` | Donington route 0: 12 AI Lacettis, one lap, all cars finish within 12,000 ticks without physics failure | passed | needs game data, not run |

CI results: [scenario-progress workflow runs](https://github.com/PipeKnight/drig-race-driver/actions/workflows/scenario-progress.yml).
<!-- /progress:scenarios -->

## 6. Fidelity backlog

The [Fidelity backlog](FIDELITY_BACKLOG.md) lists known discrepancies. Rows are added as they are
found, so its closed share is no completion measure; the `fidelity-progress` workflow reports open
and closed counts only.

## 7. Refreshing

On the owner's PC (needs the private function list and unpacked executable in the main checkout's
`local/`), one command measures a fresh `origin/main` in a temporary worktree, commits the result as the
owner and pushes it; the coordinator runs it after each published release (F1038):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\progress_update.ps1              # about 20 s
powershell -NoProfile -ExecutionPolicy Bypass -File tools\progress_update.ps1 -Scenarios   # also rerun the scenario suite
```

The steps it runs, also usable by hand:

```powershell
py -I tools/re/derive_code_regions.py            # only when functions.tsv or the signatures changed
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build_lock.ps1 -HoldMinutes 40 py -I tools\scenario_progress.py --game-root "C:\Program Files (x86)\Steam\steamapps\common\Grid" --json local\progress\scenarios-local.json
py -I tools/progress_report.py --scenarios local/progress/scenarios-local.json
py -I tools/progress_backfill.py                 # only to rebuild the reconstructed history (section 8)
```

Edit [progress/content.tsv](progress/content.tsv) when a route, car, discipline or mode starts
working. The report rewrites `docs/progress/` and the generated figures in this page, and replaces
today's history row; commit the result.
The [DRIG progress workflow](../.github/workflows/progress.yml) checks that the badges and the chart
and this page's figures match the committed JSON (`--check`) and publishes `--summary` as the job summary; CI cannot
measure the code itself because the function list is private.

A chart generated by the report and committed was chosen over a GitHub Pages deployment or a chart
built in CI: the code numbers can only be measured locally anyway, the SVG needs no dependency or
write token, and GitHub renders it in this page and in the README.

## 8. History

The first measured row is 2026-11-30. The earlier code rows (`source` = `backfill` in
[progress/history.tsv](progress/history.tsv)) were reconstructed by
[tools/progress_backfill.py](../tools/progress_backfill.py): for each day from 2026-10-06 it takes
the last first-parent commit of `main` by committer date, mines that commit's docs, log,
PROJECT_LOG.md and Rust comments with today's `mine_symbols.py` rules, and measures the result
against today's function list and classification. The denominator (5,677,316 game bytes) is
therefore the same on every day, and a day's numbers say how much of today's game code the records
of that day already covered. 2026-10-06, the day the project started with no engine code, is set
to 0 for the game code series.

- **Not reconstructed:** content and scenarios. The content inventory was first written on
  2026-11-30 and the scenario suite did not exist earlier, so those cells are empty before
  2026-11-30, 2026-10-06 included. Nothing is interpolated: the chart draws such a series from its
  first measurement and labels a lone point with its value; the legend stays short and the README
  gives the start dates.
- **Days without a commit:** such a day gets the state of the last commit before it, which is what
  `main` held that day, not an estimate. Measurements are taken after releases, so the history
  can have gaps of several days (2026-12-02 to 2026-12-15 has no row); the chart joins every
  series with one solid line across such a gap (owner, 2026-12-16).
- **Method step on 2026-11-30:** the measured row reads the committed `docs/re/symbols.tsv`, which
  also holds curated rows the miner does not produce (4,797 rows against 4,601 re-mined at the same
  commit). Re-mined, 2026-11-30 gives documented 32.09%, ported 19.01%, verified 5.63%; measured,
  32.27%, 18.92%, 5.65%. The step between the last reconstructed and the first measured row is
  this method difference (at most 0.18 points), not progress.
- **Engine code matched (objdiff, Neon library):** one row per push of the objdiff matching
  work ([re/OBJDIFF_PILOT.md](re/OBJDIFF_PILOT.md)) in [progress/matching.tsv](progress/matching.tsv):
  the exact code bytes of the published report and its scope (about 1.02 MB of the Neon engine
  library, not the game code above). The series starts on 2026-12-07 with F1155 (0.0074%) and
  F1162 (0.3322%); several pushes on one day share that day's position, so the line climbs straight
  up there. Each push adds a row in the same commit as the report; `--check` fails when the last
  row differs from `docs/re/objdiff_pilot/report.json`. Each progress measurement (after a
  release) also adds a row dated that day with entry `measured`, taken from the same report, so the
  series reaches the release date like the other lines (owner, 2026-12-16).
- **Assumption:** the 2026-10-21 history rewrite changed commit authorship, not file contents or
  committer dates, so the rewritten commits stand for the state of each day. Observation: 25
  first-parent commits have an author date different from the committer date; the backfill uses the
  committer date.
