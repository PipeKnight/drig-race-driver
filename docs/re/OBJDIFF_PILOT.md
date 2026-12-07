# objdiff pilot: twenty original functions against rebuilt C++

First real machine-code comparison of DRIG. It belongs to the separate C++ matching track of
[PROGRESS.md](../PROGRESS.md) ("Measuring machine-code matches separately"), not to the Rust
port. Started in F1150 (December 2026).

## Status

Results from the **real game compiler family**: MSVC 8.0 SP1 (`cl` 14.00.50727.762), with
`/O2 /GS- /EHsc /GR /fp:fast /arch:SSE2`. objdiff-cli 3.8.3, 7 December 2026.

| Compiler run | Compared | Exact | Mean fuzzy |
|---|---|---|---|
| **VC8 SP1 `/arch:SSE2 /fp:fast`** (main result) | 20 | **9** | **83.20%** |
| VC8 SP1 `/arch:SSE2 /fp:precise` | 20 | 8 | 80.67% |
| VC8 SP1 `/arch:SSE /fp:precise` | 20 | 7 | 72.85% |
| VC8 SP1 `/fp:precise`, no `/arch` (x87) | 20 | 6 | 69.12% |
| Stand-in MSVC 14.44 `/arch:IA32` (secondary) | 20 | 1 | 45.31% |
| Stand-in MSVC 14.44 `/arch:SSE2` (first run) | 20 | 2 | 50.61% |

The denominator here is only the 20 functions compared; the published report counts the Neon
engine library instead (see "Scope"). "Exact" means
objdiff's fuzzy match is 100%: the same instructions, operands and relocation targets.
The candidates were written before the real compiler was available and have not been tuned
against it. The remaining gaps are source shape (see "Units"). The owner decided (7 December
2026) not to chase full matches now: the goal of the pilot is an objdiff report for a limited
set of functions, published in the repository (see "Published report").

objdiff's fuzzy score is penalty-based and clamps at 0. A 0% therefore means "too
different", not "unpaired". The JSON report omits the per-function
`fuzzy_match_percent` field when it is 0.

## Method

1. **Reference.** The unpacked `grid.exe` (main checkout
   `local/compatibility/grid-unpacked.exe`, SHA-256 `aac46a64…4f34514`; PE linker 8.0, image
   base 0x400000, no Rich header) and the master Ghidra function table
   (`local/re-cache/functions.tsv`). A function's size is `min(end + 1, next entry) − entry`.
2. **Delinking.** [`tools/re/objdiff_pilot.py`](../../tools/re/objdiff_pilot.py) `extract`
   writes one 32-bit x86 COFF object per unit, with one `.text` section per function:
   - every base-relocation (`.reloc`, type 3 HIGHLOW) fixup inside the function becomes an
     `IMAGE_REL_I386_DIR32`;
   - every `call`/`jmp`/`jcc rel32` whose target lies outside the function becomes an
     `IMAGE_REL_I386_REL32`;
   - the relocated field holds only the addend (zero), as in a compiler's object;
   - targets are named through the units file. Unmapped addresses get `ref_XXXXXXXX` /
     `sub_XXXXXXXX` names, so they can never match a candidate symbol by accident. Float
     constants get MSVC's `__real@xxxxxxxx` names, so they match the candidate's.

   The extractor reported 20 functions and 20 mapped relocations, with no unmapped target.
   The Ghidra delinker gives the same code and relocations (see "Delinker evaluation").
3. **Candidates.** C++ written from the verified behaviour of each function (the Rust port,
   its doc and the disassembly). `objdiff_pilot.py build --compiler NAME` compiles them to
   x86 COFF in `cand-NAME/`. The sources and the units file are
   [objdiff_pilot/](objdiff_pilot/README.md) (see "Publication" below).
4. **Report.** `objdiff_pilot.py project` writes a local `objdiff.json` (`target_path` = the
   reference object, `base_path` = the candidate, both build switches off). `report` runs
   `objdiff-cli report generate -p local/objdiff-pilot -o report-NAME.json -f json` and
   prints the per-function fuzzy match. The denominator is only the 20 functions compared here.

## Compiler

The original linker version is 8.0, so the game was built with Visual C++ 2005 (VC8, `cl`
14.00). Microsoft no longer distributes VS2005, and DRIG does not take it from unofficial
mirrors. VC8 SP1's compiler still ships officially in the **Windows SDK for Windows
Vista, February 2007 Update** (Microsoft Download Center, id 14477,
`6.1.6000.16384.10.WindowsSDK_Vista_Feb2007Update_rtm.DVD.Rel.iso`).

- ISO SHA-256 `f544c8ec782921a64ffed4b41206aa3d6e16d0cf47c78a5bc26308ae0c2251ea`
  (1,237,436,416 bytes). The download page publishes no hash.
- Only `Setup\WinSDKCompiler-x86.msi` was used, through an administrative extract
  (`msiexec /a … TARGETDIR=C:\Users\debros\Tools\vc8sp1 /qn`, exit 0). Nothing was
  installed system-wide. MSI SHA-256
  `080e23e8de2d38949bc1ed9ea0dff64416a9c06b2b266c6a5f4921776b80ee0e`.
- Authenticode status is **Valid** for the MSI and for its seven x86 cabinets
  (`WinSDKCompiler-WinSDKCompiler_X86_VC8Cpp*.cab`, `WinSDKCompiler-x86.cab`). The signer is
  `CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US`
  (certificate thumbprint `564E01066387F26C912010D06BD78D3CF1E845AB`).
  The extracted `cl.exe`, `c1.dll`, `c1xx.dll`, `c2.dll` and `link.exe` carry no embedded
  signature (status NotSigned, as was usual for VC8 binaries). They are trusted through the
  signed MSI and cabinets they come from.
- Versions: `VC\Bin\cl.exe`, `c1.dll`, `c1xx.dll`, `c2.dll` 14.00.50727.762
  (SP.050727-7600); `link.exe` 8.00.50727.762. The units file runs `VC\Bin` with
  `INCLUDE=VC\include`, without vcvars.

**Flags.** The flag search found two settings:

- `/arch:SSE2`. The original stores and multiplies scalar floats with `movss`/`mulss`
  (u05, u11, u12, u16, u20), which VC8 emits only with `/arch:SSE` or `/arch:SSE2`.
  `/arch:SSE2` gives the best result on every unit.
- `/fp:fast`. Under `/fp:precise`, VC8 rounds x87 intermediates to `float` through a stack
  spill (`fstp`/`fld [esp+…]`). The original never does (u06, u11, u15).
  `/fp:fast` removes the spills (u11 rises to 100%, u15 from 77% to 88%).

Some x87 code remains in the original (float returns in `st0`, u06 and u15), as VC8 also
emits under `/arch:SSE2`. The other flags are a plausible release set, not yet proven:
`/O2` (which implies `/Oy`), `/GS-`, `/EHsc`, `/GR`.

**Open question: RTM or SP1?** The PE header only says linker 8.0. VC8 RTM is
50727.42 and SP1 is 50727.762. Nine exact matches show that SP1 reproduces these functions.
They cannot rule out RTM, because small leaf functions rarely differ between the two. DRIG
does not chase RTM from unofficial mirrors. If later units show a systematic codegen
difference, record it here. The same ISO also carries an RTM 50727.42 compiler, but only as
the x86→IA64 cross compiler, which cannot produce x86 code.

**Stand-in (secondary).** Before VC8 was available, the pilot ran MSVC 14.44.35207 x86 from the
local VS2022 Build Tools (`/O2 /Oy /GS- /EHsc /GR /fp:precise /arch:IA32`). Its numbers are
kept for comparison only. Its exact count is not a matching result. Some of its differences
from VC8 come from the compiler itself, not from source errors:

- placement `new` has no null check or unwind state, so `alloc_contacts` (0xB19E20) has no EH
  frame (the original has one, `__ehhandler$`);
- it folds the two licence calls of `garages` (u14) differently (0% there, 43.70% under VC8);
- its results swing strongly with `/arch` (u20: 40.85% with `/arch:SSE2`, 5.39% with `/arch:IA32`).

## Delinker evaluation

The [ghidra-delinker-extension](https://github.com/boricj/ghidra-delinker-extension) 0.9.3
(boricj; release asset `ghidra_12.1.4_PUBLIC_20261030_ghidra-delinker-extension.zip`,
SHA-256 `51dd590418a0be43c76ab9a0c3c44f66bd94e2945556444ff3e513d9fbc3e425`) ran headless
(`DelinkProgram.java`, exporter "COFF relocatable object") on a `master.py snapshot` copy
of the master project, never on the master itself. It was loaded through a private
`APPDATA`, so no Ghidra install was changed. It exported the same 20 address ranges:

- **Relocations:** identical offsets and types (DIR32/REL32) in 20/20 units.
- **Code bytes:** identical `.text` contents in 20/20 units. Both keep only the addend in a
  relocated field.
- **Names differ:** the delinker names targets with Ghidra's labels (`DAT_…`, `FUN_…`,
  `PTR_…`, `LAB_…`) and with stale master names, such as `engine_audio_shift_new` for
  0xA682A0, now `Mt_next`. objdiff pairs relocations by symbol name. These names would
  never match a compiled candidate unless every target were first renamed in Ghidra.

Decision: keep `objdiff_pilot.py extract` (`.reloc` + capstone) as the delinker for the
matching track. It needs no Ghidra project, and the units file maps names to MSVC's
decorated form directly. The Ghidra delinker remains a cross-check: run it on a snapshot
when the extractor meets a function whose relocations it cannot derive from `.reloc`.

## Units

| Unit | Address | Bytes | Name | Why chosen | VC8 SP1 % | Stand-in % |
|---|---|---|---|---|---|---|
| u01 | 0x0062C4A0 | 16 | total_reputation | leaf, sum of five ints, no relocations | **100** | 100 |
| u02 | 0x00990FC0 | 16 | wheels_in_contact | leaf, boolean over four wheel flags | **100** | 67.00 |
| u03 | 0x0062C1D0 | 19 | career_region_key | leaf, one data relocation (key table) | 37.50 | 37.50 |
| u05 | 0x00997280 | 15 | additional_ground_clearance | leaf, one global store | **100** | 60.00 |
| u06 | 0x00A7DE00 | 25 | drift_mph | float leaf, three float constants | 60.00 | 57.00 |
| u07 | 0x00958310 | 26 | is_type_11 | leaf, type test | 98.75 | 86.67 |
| u08 | 0x006A22A0 | 29 | award | leaf, branchy integer rule | 84.29 | 48.57 |
| u09 | 0x0098E190 | 29 | set_gear_request | leaf, clamp and store | **100** | 71.88 |
| u10 | 0x004CB690 | 34 | sponsor_slot_from_index | leaf, `__stdcall` out-parameter | 39.91 | 37.27 |
| u11 | 0x00996240 | 35 | ai_set_target | leaf `__thiscall`, one float constant | **100** | 25.00 |
| u12 | 0x00631210 | 38 | touge contact | leaf, float compare and assign | **100** | 29.30 |
| u13 | 0x00A683E0 | 41 | Mt range | near-leaf, one call (Mt_next) | 54.74 | 46.32 |
| u14 | 0x004DA640 | 45 | garages | near-leaf, two calls into the career licences | 43.70 | 0 |
| u15 | 0x00A683B0 | 48 | Mt uniform float | near-leaf, x87, one call and two constants | 87.50 | 27.12 |
| u16 | 0x00826700 | 53 | db_value_or_zero | leaf, bounds-checked vector read of a double | 97.35 | 57.00 |
| u17 | 0x00A68440 | 54 | series_Mt (Mt ctor) | leaf, MT19937 seeding loop | **100** | 25.31 |
| u18 | 0x007E1110 | 25 | final_boundary_reset_ctor | constructor, one vtable relocation | **100** | 21.71 |
| u19 | 0x00A66880 | 21 | find_substring | wrapper, one CRT call (`strstr`) | **100** | 54.29 |
| u20 | 0x00B0ECE0 | 158 | contact_ctor | grid-world `EMPTY_CONTACT`, constructor with EH frame | 69.13 | 5.39 |
| u21 | 0x00B19E20 | 130 | alloc_contacts | grid-world `EMPTY_CONTACT`, heap allocation + placement-new loop | 91.05 | 48.88 |

"VC8 SP1 %" is the main run (`/arch:SSE2 /fp:fast`); "Stand-in %" is MSVC 14.44 `/arch:IA32`.
Every unit has a `[V]` row in [symbols.tsv](symbols.tsv) and a Rust port (u20 and u21 in
grid-world, the others in grid-tools). `career_rank_key` (0x0062C2C0) was dropped: it has
the same shape as u03 with another table (0xDB4C60), so it would add no information.

The remaining VC8 differences, from the private objdiff instruction diffs:

- u07: the original returns `bool` in `al` (`mov al, 1`); the candidate uses the full `eax`.
- u08: the original loads the member into a register once; the candidate uses the memory
  operand twice.
- u03: the original sets the zero result first and branches over the load; the candidate
  branches to a separate `xor eax, eax; ret`.
- u21: the loop is the same, but the counter test sits elsewhere and `ebp`/`ebx` are swapped.
- u06, u15: the candidate's float constants are `double` (`fmul qword [__real@40ac2…]`)
  where the original's are `float` (`fmul dword`); the source needs `f` suffixes.
- u20: the original stores the zero vectors with single `movss` stores; the candidate uses
  `movq` pairs.

All of these come from the source's shape (types, statement order, loop form), not from the
compiler. Fixing them is the next round of candidate tuning.

## Publication

The owner approved publishing the candidate C++ sources (December 2026). They are in
[objdiff_pilot/](objdiff_pilot/README.md) with the units file and a build guide; they were
written from the verified behaviour and contain no decompiler output. The machine-local tool
paths in the units file are `%VAR%` references. Never committed: the reference objects,
extracted bytes, disassembly, decompiler output and the raw `report-*.json`, which stay
under `local/objdiff-pilot/`.

## Published report

Since F1153 (7 December 2026) the repository carries the pilot's objdiff project and report
next to the sources. Since F1155 the report measures
the Neon engine library (see "Scope") instead of the 20 compared functions, and CI publishes
it as an artifact:

- [objdiff_pilot/objdiff.json](objdiff_pilot/objdiff.json): the objdiff project, 10 units:
  the 7 pilot units inside the scope, each with a `target_path` (reference object) and a
  `base_path` (candidate object) in the ignored `local/objdiff-pilot/` (`../../../local/...`)
  and a `metadata.source_path`, and three `unmatched/CATEGORY` units (`auto_generated`,
  target only) holding every other function of the scope. The categories are objdiff
  `progress_categories`, so the report has per-category measures. Opened in the objdiff GUI on
  a machine that has run the pipeline, the project shows each pilot unit's instruction diff;
  elsewhere the objects are missing by design. The 13 pilot units outside the scope are only
  in the local whole-pilot project (`local/objdiff-pilot/pilot-vc8sp1-sse2-fast/`), which
  gives the per-function results of the Status table.
- [objdiff_pilot/report.json](objdiff_pilot/report.json): `objdiff-cli report generate`
  output (report format version 2) of the scoped project for the main compiler run, VC8 SP1
  `/arch:SSE2 /fp:fast`.
- [objdiff_pilot/report-info.json](objdiff_pilot/report-info.json): what the report was made
  from: the original (GRID 1.3.0.0, Steam app 12750, build 252066; SHA-256 of the Steam
  `grid.exe` and of the unpacked executable the function table comes from), the SHA-256 of the
  private function table (`functions.tsv`) and of `code_regions.tsv`, the scope (name, address
  ranges, functions, code bytes, pilot units inside it), compiler and flags, objdiff-cli
  version and the SHA-256 of every published source. `publish` refuses to write it unless the
  local unpacked executable has the recorded hash.

### Scope

The owner chose on 7 December 2026 to measure progress over the game's engine, not the whole
executable ("limit it to the physics engine, or just the game engine in general"). The
report's denominator is therefore:

**Progress measured over the Neon engine library subset of `grid.exe` (3,959 functions,
994 KiB of code, 0x00A650F0-0x00B84A15), not the whole executable.**

How it was chosen, from the RE base:

- [code_regions.tsv](code_regions.tsv) classifies every function of the master function table
  (docs/PROGRESS.md 3.1, 3.2). The MSVC linker keeps each static library contiguous, and
  PROGRESS.md 3.5 identifies the Neon engine library as one block that interleaves physics
  with platform, database and file-system code. Its lower bound is the end of the DemonWare
  library (`library/demonware`, ends 0x00A650EA); its upper bound is the start of the PSSG
  renderer (`replaced/renderer`, starts 0x00B84A20), which is graphics middleware that Bevy
  replaces and is left out. The range is 15 rows of code_regions.tsv.
- The report categories follow those rows' groups:

  | Category | code_regions group | Functions | Bytes |
  |---|---|---|---|
  | `physics`: Neon simulation code (physics, collision, maths) | `game` | 1,792 | 591,698 |
  | `platform`: Neon platform layer (memory, threads, input, video) | `replaced/platform` | 1,001 | 169,274 |
  | `data_io`: Neon data I/O (files, archives, database runtime) | `replaced/data_io` | 1,166 | 256,656 |
  | Scope | | **3,959** | **1,017,628** |

  Of the `physics` category's bytes, 508,926 (86%) belong to the "Physics & vehicle"
  subsystem of PROGRESS.md 3.4; the rest are helpers whose citing docs are AI, race or
  rendering docs. DRIG's `grid-world` ports this block: 125,542 of its physics bytes have a
  Rust port that cites them.
- The definition is `units.json`'s `scope` (`ranges` and the group-to-category map), so the
  report is reproducible from the committed files plus the private function table, and the
  scope is extended by adding a range or a category (for example the vehicle model in the game
  code, which lies outside the library) and rerunning `run` and `publish`.
- **Pilot functions inside the scope: 7 of 20** (477 of 857 bytes): u06 drift_mph, u13
  Mt::range, u15 Mt::uniform, u17 Mt constructor, u19 find_substring, u20 Contact constructor
  and u21 alloc_contacts. The other 13 (career, garage, AI, gearbox and front-end helpers in
  the game code) are outside it and are not counted.
- Rejected alternative: the "Physics & vehicle" subsystem of PROGRESS.md 3.4 alone (3,615
  functions, 1,258,991 bytes with symbols.tsv of 7 December 2026, in 137 address runs). The
  subsystem comes from the docs that cite each function and from neighbour filling, so it
  moves with every symbols.tsv change and misfiles some functions (u02 wheels_in_contact, a
  vehicle getter, is filed under audio); it contains only 1 pilot function.

**Honest denominator.** The unmatched objects are built from the master function table: one
zero-filled section per function of the scope, named `sub_XXXXXXXX`, with the function's
size. objdiff counts each as an unmatched function, so the report's totals are the scope's
code, as in dtk projects whose unsplit code stays in unmatched units. No original byte is
copied into these objects; their size and names are all that count. The pilot functions are
left out of them, so the total is exactly the scope's 1,017,628 bytes.

| Report measure (Neon engine library) | Value |
|---|---|
| Code bytes matched exactly / total (`matched_code_percent`) | 75 / 1,017,628 (**0.0074%**) |
| `fuzzy_match_percent` (size-weighted) | **0.0375%** |
| Functions matched / total | 2 / 3,959 (0.051%) |
| Category `physics` | 75 / 591,698 bytes (0.0127%), fuzzy 0.0646%, 2 / 1,792 functions |
| Categories `platform`, `data_io` | 0% |

For reference only (not published in the report): over the **whole executable** the same
pilot is 249 of 7,372,082 code bytes (0.0034%), fuzzy 0.0095%, 9 of 31,893 functions; over
the game code class 249 of 5,677,316 bytes (0.0044%). Within the 20 pilot functions it is
249 of 857 bytes (29.05%), fuzzy 81.46% size-weighted, 83.20% function mean (Status table);
those are not progress on the game.

**No original bytes.** The report holds only unit, section, category and function names,
demangled names, source paths, sizes, byte counts, match percentages and object-local
offsets (all `0`, one function per object). `objdiff_pilot.py publish` refuses a report with
any field outside that list or a string that is not a known unit, symbol, section or category
name, demangled name, source path or number. It drops the per-function and per-section lists
of the `unmatched/` units (3,952 zero-match `sub_` entries); their unit, category and total
measures stay as objdiff computed them. The check of 7 December 2026 (an independent parser
besides `publish`) found 46 field kinds, all on the list, no hex or base64-like run of 16 or
more characters and no string longer than 75 characters; the published report is 9.4 KB.

### CI artifact

[`.github/workflows/objdiff-report.yml`](../../.github/workflows/objdiff-report.yml) runs on
every push to main and by hand. It checks out only `docs/re/objdiff_pilot/`, writes the
scope and measures to the run summary, and uploads the committed `report.json` and
`report-info.json` as the artifact **`GRID_PC_report`** (90 days), the dtk `VERSION_report`
name that ByteMatch, decomp.fun, decompilati.onl's GitHub App and suivi-decomp look for.
GitHub Actions cannot rebuild the report (it has neither `grid.exe` nor MSVC 8.0, and the
dtk template's private container with the originals would put game files into a registry),
so the report stays generated locally and committed; the workflow uses no secrets, no game
files and a read-only token. It is a separate workflow with a 5-minute limit on one small
runner, so it does not lengthen `ci.yml`; `.github/` is in prepush's docs tier, so it adds no
cargo work. Actions are pinned to commit hashes (checkout v7.0.1 `3d3c42e5`, upload-artifact
v7.0.2 `cf430e03`).

Since F1157 (owner's request of 7 December 2026 to list
DRIG on the decomp sites) the same job then uploads `report.json` to decmp.dev with
decmp's uploader v1.1.0, version `GRID_PC`, platform `win32`, title
"Race Driver: GRID". decmp.dev verifies the run's GitHub OIDC token instead of a secret, so
the job requests `id-token: write`; the first upload creates the project. The step runs only on
pushes and may fail without failing the job (the artifact is the primary output).
F1157 used the action form `decmp/upload-action@ef3c6d68` (v1.1.0). Every run failed at job
set-up, artifact included: line 29 of the action's `action.yml` (v1.0.0 and v1.1.0) holds an
unquoted `permissions: pull-requests: write` that GitHub's parser rejects. Since
F1158 the step runs the same uploader as decmp's
documented script release instead: it downloads `https://api.decmp.dev/action/v1.1.0.mjs`,
checks SHA-256 `10fb0039…a5f8` (equal to `api.decmp.dev/action/manifest.json` and byte-identical
to the tag's `dist/index.js`) and runs it with Node, with `DECMP_*` variables as inputs.

### Listing sites (researched 7 December 2026)

Read from each site's own pages on 7 December 2026, before any submission; the "DRIG status"
column below is that research state, and "Submissions" after the table records what was then
done. "Scoped report" says whether the site's rules accept a report whose total is a
subset: none of the sites below recomputes the denominator from the binary; each takes the
report's own totals, so it shows the Neon engine figures, and no page states a rule that the
total must be the whole executable.

| Site | What a listing needs (site's own pages) | DRIG status | Gap | Owner action |
|---|---|---|---|---|
| [ByteMatch](https://bytematch.dev) ([getting started](https://bytematch.dev/docs/getting-started)) | GitHub sign-in as an admin of the repo, then Manage → Add project. The report arrives as an artifact named `<VERSION>_report` (pattern changeable per project) from successful push runs on the default branch, or through an upload-token API or an optional GitHub App. No percentage threshold. The version is only the artifact's label; nothing checks the original's version, which report-info.json records instead. Scoped report: yes (shows the report). | Ready once this workflow has run on main. | None | Sign in, add the project, keep the default artifact pattern. |
| [decomp.fun](https://decomp.fun/submit/) | Public repo; a default-branch workflow uploading an objdiff report artifact with "report" in its name (fork PR runs do not count); at least **5% of code decompiled** (matched code bytes / total code bytes of the report); at least **half of the files the report counts as decompiled must exist in the repo**; the game picked from a Wikidata list (Windows); submitting account at least 30 days old; at most 3 submissions a day; fully automatic. Scoped report: its 5% is taken over the report's total, so over the scope. | Not ready: 0.0074%. The source rule holds (all 7 in-scope pilot units have their `.cpp` in the repo). | 50,806 more matched bytes (see "Gaps") | Submit only after 5% of the scope matches. |
| [decompilati.onl](https://decompilati.onl/docs/getting-started) | Register the project first: GitHub login with push access and **a cover image (required)**. Then either its GitHub App (artifact `<version>_report`, successful default-branch runs) or an API key (`POST /api/v1/progress`, key shown once) taking objdiff `report.json` as JSON (no protobuf). No threshold. Scoped report: yes. | Report and artifact ready. | Cover image; App or key | Register with a cover image of the owner's choosing (not game art), install the GitHub App (no secret needed). |
| [decmp.dev](https://decmp.dev) ([org](https://github.com/decmp)) | Sign in with GitHub and add the project (push, maintain or admin access, public repo), or let the first upload create it. Uploads use `decmp/upload-action@v1` with GitHub OIDC (`id-token: write`), objdiff JSON, one run per version. No threshold, no issue needed (the "open an issue" text belongs to its guide site). It labels projects "AI-assisted" from signals such as an `AGENTS.md`. Scoped report: yes. | Upload step added (see "CI artifact"); the first upload creates the project. | None | None; expect the AI-assisted label. |
| suivi-decomp (github.com/adrbn/suivi-decomp) | Repository returns 404 (API, raw and HTML) on 7 December 2026, no archive copy. A search-index copy of its README: reads `report.json` from main-branch CI artifacts (first `*_report` artifact), projects added through its `projects.json`, refreshed every 6 hours. | Artifact ready. | Site unavailable | None now; recheck later. |
| [Frogress](https://progress.deco.mp) ([repo](https://github.com/decompals/frogress)) | A site admin creates the project and hands out a slug and `api_key` (contact ethteck on Discord or GitHub); measures are then sent with `POST /data/<project>/<version>/` per version (category → measures; not objdiff-specific). API live; repo last changed 18 December 2023. Scoped report: yes (the project sends its own measures). | Not registered; no upload step. | Registration; an API key as a CI secret | Contact the admin; decide whether to store the key as a repository secret. |
| [AllRecomps](https://allrecomps.com/decomp-progress/) | Curated list of 355 projects with "Code matching %" and a report date, taken from the project's technical report. No form; suggestions by e-mail (address on its contact page) with the official repo, the original game and the purpose. Scoped report: hand-entered; say the figure is over the Neon engine subset. | Ready to suggest. | None | Optional e-mail suggestion. |
| [Recomp](https://recompsoftware.com/progress/) ([submit](https://recompsoftware.com/submit/)) | Reads progress daily from the best source: ByteMatch, decomp.dev or progress.deco.mp first; then the project's own progress site, its objdiff report from the latest main build, a README badge, or a hand-entered figure. Headline: `matched_code_percent`. **Only projects registered on a tracker appear in movers and milestones** (it points to ByteMatch). Entries come from /submit (a prefilled GitHub issue, checked by hand); each carries a provenance label (Human-led, AI-assisted, AI-generated, Not stated). | No tracker source yet. | A tracker registration | After ByteMatch lists DRIG, submit (or update) the catalogue entry through /submit, naming ByteMatch as the progress source; choose the provenance label (DRIG is built with AI agents). |

decomp.dev itself ("Sunsetting decomp.dev", read the same day) keeps existing projects but has
disabled its index and new projects; its notice does not ban AI-assisted projects.

### Submissions (7 December 2026)

Done on the owner's behalf in the owner's GitHub sessions, after the owner authorised it; no
password, code, e-mail address or other personal detail was entered anywhere. Both project
descriptions state the scope: a Rust reimplementation, with the objdiff report covering the
Neon engine library only.

| Site | Result | Page | GitHub access granted |
|---|---|---|---|
| ByteMatch | Listed. Project added from Manage (display name "Race Driver: GRID (DRIG)", short name GRID, platform pc, branch main, IGDB "Race Driver: Grid", year 2008, default artifact pattern, PR comments off, cover `docs/assets/screenshots/spa.jpg`). It shows the GRID_PC report of 47fa93c: 0.01% (75 of 1,017,628 bytes). | [bytematch.dev/PipeKnight/drig-race-driver](https://bytematch.dev/PipeKnight/drig-race-driver) | Sign-in only ("ByteMatchDev" GitHub App user authorisation); its App is not installed. |
| decmp.dev | Listed. The first upload from CI (run of 47fa93c: "Uploaded GRID_PC: 0.01% code matched, 10 units") created the project, with the three Neon categories. | [decmp.dev/PipeKnight/drig-race-driver](https://decmp.dev/PipeKnight/drig-race-driver) | None (GitHub OIDC from the workflow; no secret). |
| decompilati.onl | Project registered (platform Windows, GitHub repository, cover a 400×225 downscale of `docs/assets/screenshots/spa.jpg`). Its GitHub App imports every `<version>_report` artifact; a history import of the earlier runs was started. AI-contributions field left "Not stated"; the "mainly AI-generated" box left unticked (owner's choice, see below). | [decompilati.onl/projects/race-driver-grid-drig](https://decompilati.onl/projects/race-driver-grid-drig) | OAuth sign-in: public information, read-only. App installation 190041608: read access to Actions and metadata, on PipeKnight/drig-race-driver only. |
| Recomp | Correction filed, pending review: [andrewnakas/recompsoftware#68](https://github.com/andrewnakas/recompsoftware/issues/68). DRIG was already listed (from #59) as a Rewrite labelled AI-generated, quoting the README Disclaimer. On the owner's decision (7 December 2026) the issue asks for the label AI-assisted (Recomp's rule: "AI-assisted when the authors say they used AI coding tools while directing the work"; projects can ask) and names ByteMatch (and decmp.dev) as the progress source, with the Neon-only scope note. | [recompsoftware.com/p/drig-race-driver](https://recompsoftware.com/p/drig-race-driver/) | None. |
| AllRecomps | Not sent: suggestions go by e-mail from the owner's own mail; the text is drafted. | — | None. |
| Frogress | Not sent: needs the admin (ethteck) on GitHub or Discord, and its API key would need a repository secret (owner decision); the text is drafted. | — | None. |
| decomp.fun, suivi-decomp, decomp.dev (old) | Skipped: below 5%; repository 404; closed to new projects. | — | None. |

Provenance wording: the descriptions say DRIG is "built with AI agents". The owner chose
"AI-assisted" for Recomp (7 December 2026). The README Disclaimer, in the owner's words, still
calls the project entirely AI-made, so Recomp may keep its label until the README says otherwise;
decompilati.onl's "mainly AI-generated" box stays unticked.

### Gaps

- **decomp.fun 5%.** 5% of the scope is 50,881 bytes, 50,806 more than the 75 matched now.
  The scope's functions average 257 bytes (median 101): at the mean that is about 198 more
  exact functions; taking the smallest first, 1,466; the 6 largest functions of the scope
  alone would cover it, but large functions are the hardest to match. Functions no larger than
  the pilot's largest (158 bytes) are 2,656 of the scope, 178,484 bytes (17.5%), so 5% from
  small leaves alone means matching about 28% of them. The pilot's rate (9 exact of 20 small
  functions before any tuning, 2 of 7 inside the scope) gives the order of magnitude: several
  hundred tuned candidates. Not started: the owner decided not to chase full matches now.
- **decomp.fun source rule.** Met as long as every in-scope unit with matched code keeps its
  `.cpp` in `docs/re/objdiff_pilot/`.
- **Whole executable, for comparison.** The same 5% over the whole executable would need
  368,355 more bytes (about 1,594 functions at its mean), seven times the scoped gap.
- No site needs a change to the report itself. The remaining steps are the owner's
  registrations above, a cover image for decompilati.onl, and an approved upload step for
  decmp.dev (and Frogress, with a secret).

## Reproduce

```
py -I tools/re/objdiff_pilot.py run docs/re/objdiff_pilot/units.json
```

Set `DRIG_VC8SP1` and `DRIG_OBJDIFF_CLI` first ([objdiff_pilot/README.md](objdiff_pilot/README.md)).
Rebuilt from the published sources, both the VC8 run and the stand-in run give the same
per-function results as the private run before publication.

`run` does extract, build, project and report. Without `--compiler` it uses the first
compiler of the units file (`vc8sp1-sse2-fast`). `--compiler msvc1444` reruns the stand-in,
and `summary REPORT.json` re-prints a table. The outputs (`cand-NAME/`, `report-NAME.json`)
go under `local/objdiff-pilot/`. For the main compiler, `project` writes the published
`objdiff_pilot/objdiff.json`; other compilers get theirs in the output folder.

To refresh the published report after a source change:

```
py -I tools/re/objdiff_pilot.py run docs/re/objdiff_pilot/units.json
py -I tools/re/objdiff_pilot.py publish docs/re/objdiff_pilot/units.json
```

`publish` checks `report-vc8sp1-sse2-fast.json` (see "No original bytes"), checks the
unpacked executable's hash against `units.json`'s `original`, and writes
`objdiff_pilot/report.json` and `report-info.json`; commit them with the source change and
update the tables above. `extract` also writes the three zero-filled
`unmatched-CATEGORY.obj` objects of the scope from the function table and `code_regions.tsv`
(about 1.5 MB, under `local/`); `project` writes the scoped project (published) and the
whole-pilot project `local/objdiff-pilot/pilot-NAME/`, and `report` reports both
(`report-NAME.json`, scoped; `pilot-report-NAME.json`, all 20 units). To change the scope,
edit `scope` in `units.json` and run both commands. On 7 December 2026 two regenerations from
scratch gave byte-identical `report.json` and `report-info.json`.
