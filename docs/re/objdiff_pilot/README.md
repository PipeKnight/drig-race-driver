# objdiff pilot C++ candidates

C++ rewrites of twenty original `grid.exe` functions, compiled with the game's compiler
family and compared instruction by instruction with the original machine code. Results,
method and the remaining differences: [OBJDIFF_PILOT.md](../OBJDIFF_PILOT.md). Published
with the owner's approval in December 2026; GPL-3.0 like the rest of the repository.

## What is here

- `u01_*.cpp` … `u21_*.cpp`: one unit per original function (u04 was dropped, see the
  pilot doc). Each file starts with what the function does, its original address, the Rust
  port it was checked against and its match under MSVC 8.0 SP1.
- `neon/n01_*.cpp` … `neon/n36_*.cpp` and `neon/neon.h`: the 35 Neon engine units of the
  matching-rate trial (n20 has no source), written by hand and tuned against MSVC 8.0 SP1.
  Each file's header gives the original address, what the function does and its match;
  rates and walls are in OBJDIFF_PILOT.md, "Matching rate".
- `pilot.h`: the shared layouts and signatures. Padding stands for fields the pilot does not
  touch; field offsets follow the docs and the Rust ports.
- `units.json`: the units file for
  [`tools/re/objdiff_pilot.py`](../../../tools/re/objdiff_pilot.py): each unit's source,
  original address and decorated symbol, the names of the addresses the functions reference,
  and the compiler configurations (the main one first).
- `objdiff.json`, `report.json` and `report-info.json`: the objdiff project, its report for
  the main compiler run (progress measured over the Neon engine library, 3,959 functions and 994 KiB of code, not the whole executable, through three `unmatched/` units) and
  the original's version and hashes it was made from. The project's object paths point into the ignored `local/objdiff-pilot/`; the report
  holds only names, sizes and match figures (OBJDIFF_PILOT.md, "Published report").

The sources were written from the verified behaviour of each function, then reshaped
(statement order, types, loop form) until the compiler's output came close to the original.
They contain no decompiler output. The reference side never enters the repository: the
delinked reference objects, the original bytes, the disassembly and the raw reports stay
under ignored `local/`.

## Build and compare

Requirements (Windows):

- the unpacked `grid.exe` and the master function table in the main checkout's `local/`
  (docs/re/README.md); without them only `build` works;
- MSVC 8.0 SP1 (`cl` 14.00.50727.762), extracted from Microsoft's Windows SDK for Vista ISO
  with `msiexec /a` (OBJDIFF_PILOT.md, "Compiler"). Microsoft no longer distributes VS2005:
  never take it from an unofficial mirror;
- objdiff-cli 3.8.3 (github.com/encounter/objdiff releases);
- Python with capstone (`tools/re/re_common.py`).

Point the units file's machine-local paths at your copies, then run all four steps
(extract, build, project, report):

```powershell
$env:DRIG_VC8SP1 = "C:\Tools\vc8sp1"            # folder holding VC\Bin and VC\include
$env:DRIG_OBJDIFF_CLI = "C:\Tools\objdiff-3.8.3\objdiff-cli-windows-x86_64.exe"
py -I tools/re/objdiff_pilot.py run docs/re/objdiff_pilot/units.json
```

The script prints one line per function and a summary (`compared 20 functions, exact 9, mean
fuzzy 83.20%` for the current sources). Outputs go to `local/objdiff-pilot/` (`--out` picks
another folder under `local/`): `ref/` (reference objects), `cand-NAME/` (candidate objects
and `build.log`) and `report-NAME.json`. For the main compiler the project file is this
folder's `objdiff.json`: open this folder in the objdiff GUI to see the instruction diff of
one unit. After a source change, refresh the published report with
`py -I tools/re/objdiff_pilot.py publish docs/re/objdiff_pilot/units.json`.

Other compiler configurations of `units.json`: `--compiler vc8sp1-sse2` (`/fp:precise`),
`vc8sp1-sse`, `vc8sp1` (x87) and the stand-in `msvc1444` (MSVC 14.44 from the VS2022 Build
Tools; set `DRIG_VC14_VCVARSALL` to its `vcvarsall.bat`). `build` alone only compiles, so
you can check a source edit without the reference side.

## Adding or tuning a unit

Keep a candidate's behaviour identical to the verified original and its Rust port. Change only
the shape that decides code generation. Update the header comment's match figure and the unit
table in OBJDIFF_PILOT.md in the same commit. A new unit needs a `[V]` row in
[symbols.tsv](../symbols.tsv), an entry in `units.json` and names for every address it
references (an unnamed one shows up as a `ref_`/`sub_` relocation difference).
