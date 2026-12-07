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

The denominator is only the 20 functions compared here, not the game. "Exact" means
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

Since F1153 (7 December 2026) the repository carries the
pilot's objdiff project and report next to the sources:

- [objdiff_pilot/objdiff.json](objdiff_pilot/objdiff.json): the objdiff project, 20 units.
  `target_path` (reference object) and `base_path` (candidate object) point into the ignored
  `local/objdiff-pilot/` (`../../../local/...`), `metadata.source_path` names the unit's
  `.cpp`. Opened in the objdiff GUI on a machine that has run the pipeline, it shows each
  unit's instruction diff; elsewhere the objects are missing by design.
- [objdiff_pilot/report.json](objdiff_pilot/report.json): `objdiff-cli report generate`
  output (report format version 2) for the main compiler run, VC8 SP1 `/arch:SSE2 /fp:fast`.

| Report measure | Value |
|---|---|
| Functions / exact (`matched_functions`) | 20 / 9 (45.0%) |
| Code bytes matched / total | 249 / 857 (29.05%) |
| `fuzzy_match_percent` (size-weighted) | 81.46% |
| Mean of the per-function fuzzy figures | 83.20% |

objdiff weights the report-level fuzzy figure by function size, so it differs from the
function mean of the Status table.

**No original bytes.** The report holds only unit, section and function names, demangled
names, source paths, sizes, byte counts, match percentages and object-local offsets (all
`0`, one function per object). `objdiff_pilot.py publish` refuses a report with any field
outside that list or a string that is not a known unit, symbol or section name, demangled
name, source path or number. The check of 7 December 2026 found 32 field kinds, all on the
list, no hex or base64-like run of 16 or more characters and no string longer than 75
characters.

### What decomp listings require (researched 7 December 2026)

- **decomp.dev** ([decomp.dev](https://decomp.dev/), read 7 December 2026) was the main
  progress site for objdiff-based projects. Its front page is now titled "Sunsetting
  decomp.dev": it keeps tracking existing projects and their pages, but the main index and
  adding new projects are disabled, and its code may not be forked. The page names AI-driven
  hostile forks and ports as the reason. New projects cannot be submitted there at present.
- **How decomp.dev read a report.** The project template
  [dtk-template](https://github.com/encounter/dtk-template)
  (`.github.example/workflows/build.yml`, last changed 15 August 2025, and
  `docs/github_actions.md`) builds on every push and pull request inside a private container
  image that holds the original files, runs `ninja ... build/VERSION/report.json`, and
  uploads it with `actions/upload-artifact@v4` as an artifact named `VERSION_report`
  (path `build/VERSION/report.json`). decomp.dev fetched that artifact from the main
  branch's workflow runs; projects were added at `decomp.dev/manage/new` once the workflow
  ran on main. Other projects use the same convention, for example
  [dbalatoni13/nfsmw](https://github.com/dbalatoni13/nfsmw) (`.github/workflows/build.yml`,
  `${{ matrix.version }}_report`, upload-artifact v4). A committed `report.json` alone was
  not what the site read; the artifact was.
- **x86 / MSVC projects.** [isledecomp/isle](https://github.com/isledecomp/isle) (MSVC 4.2,
  x86) does not use objdiff: its `reccmp` tool and the ReproBit workflow upload a
  `ReproBit-Verification-Report` artifact and publish a `report.json` to releases and
  Pages. There is no single x86 convention.
- **Curated lists.** [awesome-game-decompilations](https://github.com/CharlotteCross1998/awesome-game-decompilations)
  states no report requirement and marks AI-assisted projects with a warning sign.
  decomp.wiki showed no readable content and decomp.me refused the automated request (403),
  so their requirements are unknown.

No list found on 7 December 2026 both requires an objdiff report and still accepts new
projects. The published `report.json` and `objdiff.json` keep DRIG ready for one that does.

### Optional CI artifact (not added)

GitHub Actions cannot rebuild the report: it has neither `grid.exe` nor MSVC 8.0, and the
template's way around that (a private container image with the originals) would put game
files into a registry, which needs the owner's decision. A workflow that needs neither:

```yaml
on: { push: { branches: [main], paths: [docs/re/objdiff_pilot/report.json] } }
jobs:
  report:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: actions/upload-artifact@v4
        with: { name: GRID_PC_report, path: docs/re/objdiff_pilot/report.json }
```

It re-uploads the committed, locally generated report under the dtk-style name, so a
tracker that reads `VERSION_report` artifacts would find it. It uses no secrets and no
original files. It is not in the repository: add it only when a listing asks for an
artifact, with the owner's approval.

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

`publish` checks `report-vc8sp1-sse2-fast.json` (see "No original bytes") and writes
`objdiff_pilot/report.json`; commit it with the source change and update the tables above.
