# Progress measurement

How far DRIG is from the original Race Driver: GRID (2008), in three numbers: how much of the
original **game code** is documented, ported and verified; how much of the original **content**
(routes, cars, disciplines, modes) works; and how many fixed **gameplay scenarios** pass. The
numbers live in [progress/progress.json](progress/progress.json), the README badges read
`progress/badge-*.json`, and [progress/history.tsv](progress/history.tsv) with
[progress/history.svg](progress/history.svg) keeps one row per measurement day.

![DRIG progress history](progress/history.svg)

## 1. Current numbers

<!-- progress-numbers: refreshed by hand from `py -I tools/progress_report.py --summary` -->

Measured 2026-11-30 on `8b360088b4f2`.

| Measure | Value |
|---|---|
| Original game code **ported**, by bytes (by functions) | **18.92%** (6.07%) |
| of which **verified** | 5.65% (1.80%) |
| Game code **documented** | 32.27% (12.44%) |
| Original **content** working (mean of five categories) | **78.9%** |
| Gameplay **scenarios** | **10 of 12** locally with game data (2 have no automated check yet); CI can pass at most 6 of 12 |

The game code is 77.0% of the 7,372,082 bytes in the executable's 31,893 functions, which is 5,677,316 bytes in 22,246 functions. The rest is not counted:

- 14.4% is replaced by the engine: the PSSG renderer, the Neon platform layer, file and archive I/O, and the database runtime.
- 8.2% is third-party and runtime libraries: CRT, DemonWare, FreeType, zlib and the advertising SDK.
- 0.4% is compiler-generated initializers.

The game share is uncertain within 74.6-81.3% (section 3.5).

| Subsystem (game code) | Bytes | Documented | Ported | Verified |
|---|---:|---:|---:|---:|
| Physics & vehicle | 1,178,400 | 44.8% | 24.1% | 6.3% |
| AI drivers | 364,749 | 34.9% | 22.3% | 16.2% |
| Race rules & career | 847,228 | 23.9% | 16.2% | 11.8% |
| Camera & replay | 705,304 | 34.5% | 20.8% | 2.6% |
| UI & front end | 870,183 | 18.0% | 10.1% | 2.5% |
| Audio | 675,827 | 31.7% | 24.1% | 2.2% |
| Rendering & effects (game side) | 942,501 | 34.6% | 16.4% | 3.0% |
| Input & force feedback | 59,429 | 24.1% | 14.2% | 0.0% |
| Loading & data | 33,695 | 55.1% | 30.0% | 10.4% |

Only 31.7% of the game bytes have a subsystem from their own symbols.tsv rows. The rest take it from a neighbour (section 3.4).

Content scores by category: routes 89.1%, cars 88.6%, formats 77.8%, disciplines 88.9%, modes 50.0% (section 4).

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

## 5. Gameplay scenarios

[tools/scenario_progress.py](../tools/scenario_progress.py) runs the fixed, versioned scenario
suite (v1: 12 scenarios). Six scenarios need the original game data and two of those have no
automated check yet, so **CI can pass at most 6 of 12**; its score is capped by game data, not a
regression. progress.json also records the last local run with `--game-root` (date, revision,
passed, failed, not run).

## 6. Fidelity backlog

The [Fidelity backlog](FIDELITY_BACKLOG.md) lists known discrepancies. Rows are added as they are
found, so its closed share is no completion measure; the `fidelity-progress` workflow reports open
and closed counts only.

## 7. Refreshing

On the owner's PC (needs the private function list and unpacked executable in the main checkout's
`local/`):

```powershell
py -I tools/re/derive_code_regions.py            # only when functions.tsv or the signatures changed
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build_lock.ps1 -HoldMinutes 40 py -I tools\scenario_progress.py --game-root "C:\Program Files (x86)\Steam\steamapps\common\Grid" --json local\progress\scenarios-local.json
py -I tools/progress_report.py --scenarios local/progress/scenarios-local.json
```

Edit [progress/content.tsv](progress/content.tsv) when a route, car, discipline or mode starts
working. The report rewrites `docs/progress/` and replaces today's history row; commit the result.
The [DRIG progress workflow](../.github/workflows/progress.yml) checks that the badges and the chart
match the committed JSON (`--check`) and publishes `--summary` as the job summary; CI cannot
measure the code itself because the function list is private.

A chart generated by the report and committed was chosen over a GitHub Pages deployment or a chart
built in CI: the code numbers can only be measured locally anyway, the SVG needs no dependency or
write token, and GitHub renders it in this page and in the README.
