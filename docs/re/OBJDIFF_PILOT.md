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

A later matching-rate trial added 36 Neon functions (`neon/n01`-`n36`), 22 of them exact. It
measured about 2,900 exact bytes per agent-hour; see "Matching rate". The 5% push that
followed reached 57,592 exact bytes, **5.6568%** of the scope (408 functions), on 7 December
2026; see "5% push".

**Trial verdict (12 December 2026).** The trial is closed with a positive verdict: matching
works with the real compiler family and costs less than forecast. Of 495 functions attempted
(85,547 bytes), 408 match exactly (57,592 bytes, 5.6568% of the Neon scope's 1,018,108 bytes and
10.31% of its 3,959 functions); size-weighted fuzzy 8.0176%. The forecast was 15-36
agent-hours to 5% (see "Extrapolation"); the 5% push reached it in three pushes on one day at
3,000-4,000 exact bytes per agent-hour. The 87 non-exact functions (27,955 bytes) are mostly
register allocation or scheduling walls (56 of 101 wall classifications: 10 of 14 in the trial,
17 of 34, 16 of 27 and 13 of 26 in the three pushes; some walls closed later), then control flow, stack slot packing, instruction selection, referent and
tool walls; 16 of them (5,366 bytes) are above 99% fuzzy. ByteMatch, decompilati.onl and
decmp.dev show the same totals; decomp.fun has not decided (see "Submissions").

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

**`/GS` per unit.** One translation unit in the scope was built with `/GS`: its seven EH
functions at 0x00A65120-0x00A65A40 store the security cookie in their frames, and no other
in-scope function does (a scan of the scope's EH functions for the cookie load). A global `/GS`
loses exact matches everywhere else, because VC8 adds the cookie to any function with a local
array. So the main run keeps `/GS-` and a unit may carry `"flags_remove": ["/GS-"]` and
`"flags_add": ["/GS"]` in units.json (n101, n150); `objdiff_pilot.py build` compiles each flag
set with its own `cl` call.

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

## Matching rate

A bounded trial on 7 December 2026 (MSVC 8.0 SP1 `/O2 /GS- /EHsc /GR /fp:fast /arch:SSE2`,
objdiff-cli 3.8.3) measured how fast hand-written C++ reaches byte-exact matches inside the
report's scope. The question was how long 5% of the scope takes. The sources are in
[objdiff_pilot/neon/](objdiff_pilot/neon/). Raw diffs, disassembly and the per-function clock
(`clock.tsv`) are under ignored `local/match-trial/`.

**Sample.** `py -I tools/re/match_trial.py sample docs/re/objdiff_pilot/units.json --seed
20261207` takes every in-scope function of the master function table that is not already a
unit. It sorts them into three size bins: small (under 100 B), medium (100-399 B) and large
(400-1,500 B). Within each bin it draws a fixed quota per category with
`random.Random(20261207)` (`--quota 8 2 2`): 8 physics, 2 platform and 2 data_io. That makes 12
functions per bin, 36 in all and 12,118 bytes. The draw favours physics, as the brief asked.
Functions over 1,500 B (101 functions, 282,162 B, 28% of the scope) were left out on purpose.
The functions were worked in a fixed order (small, medium, large, rotating).

**Rules.** For each function, the work was: look it up with `grid_re.py lookup`, decompile
it, write the C++ by hand, and loop with `match_trial.py one`. No fakematches: no inline asm,
no byte emission. A function stopped at an exact match. It also stopped when several source
variants no longer moved the score and the residue was a compiler decision the source does
not control. That gave a wall with a reason. The 45-minute cap was never reached. The longest
function took 4.6 minutes, because every compile-and-diff round takes seconds. The minutes
are the agent's wall-clock time from `match_trial.py clock`.

**Setup cost**, counted apart from the per-function times, was about 20 minutes, estimated
rather than clocked. It covered the trial tool, the seeded draw, and `@string` naming of
string literals in `objdiff_pilot.py`. It was done before the clock started. The clock note
for n02 says it includes about 15 minutes of that tooling, but n02's clocked window is only
3.4 minutes. The window is counted as measured.

| Unit | Address | Bytes | Bin | Category | Name | Result | Min | Wall reason |
|---|---|---|---|---|---|---|---|---|
| n01 | 0x00A6A310 | 20 | small | physics | `byte_slot` | exact [V] | 0.7 | |
| n02 | 0x00A69100 | 125 | medium | physics | `xml_custom_text` | exact [V] | 3.4 | |
| n03 | 0x00B15B70 | 758 | large | physics | `schedule_sweeps` | 87.80% [I] | 4.4 | register allocation (SSE helper form, loop entry) |
| n04 | 0x00B5A8E0 | 47 | small | physics | `com_stop` | exact [V] | 0.5 | |
| n05 | 0x00B27850 | 110 | medium | physics | `dispatch_value` | exact [V] | 0.7 | |
| n06 | 0x00A6C120 | 673 | large | physics | `object_tables_clear` | exact [V] | 1.8 | |
| n07 | 0x00AB57E0 | 38 | small | platform | `arena_free_space` | exact [V] | 1.7 | |
| n08 | 0x00A850C0 | 110 | medium | platform | `node_factory` | exact [V] | 1.9 | |
| n09 | 0x00A93B20 | 1,068 | large | platform | `bigint_divide` | 81.84% [I] | 4.5 | register allocation (strength reduction, 16-bit spills) |
| n10 | 0x00A693D0 | 14 | small | physics | `body_query` | exact [V] | 0.9 | |
| n11 | 0x00B26A10 | 109 | medium | physics | `post_value` | exact [V] | 0.5 | |
| n12 | 0x00B100F0 | 1,381 | large | physics | `derive_matrices` | 61.48% [I] | 4.0 | register allocation (SSE scheduling, stack layout) |
| n13 | 0x00B36760 | 30 | small | physics | `shape_set_delete` | exact [V] | 0.6 | |
| n14 | 0x00B3C4A0 | 320 | medium | physics | `plane_contact` | 81.12% [I] | 2.3 | register allocation (SSE; no CSE of rotate halves) |
| n15 | 0x00B41910 | 630 | large | physics | `box_support` | 72.82% [I] | 2.1 | register allocation (SSE, hoisted loop invariant) |
| n16 | 0x00AAA030 | 41 | small | data_io | `forward_defaults` | 77.59% [I] | 2.6 | other (a byte temporary reloaded per copy) |
| n17 | 0x00B07CA0 | 110 | medium | data_io | `contact_list_push` | exact [V] | 1.0 | |
| n18 | 0x00B72A00 | 421 | large | data_io | `tree_read` | 99.05% [I] | 2.4 | register allocation: ecx/edx swapped in the `TreeBranch` argument setup (was 94.64%; c2scope lever below) |
| n19 | 0x00A6A1F0 | 20 | small | physics | `body_owner_data` | exact [V] | 0.6 | |
| n20 | 0x00AD9FC0 | 377 | medium | physics | (no source) | wall | 1.1 | unknown layout (list and vector over an engine allocator) |
| n21 | 0x00B466A0 | 617 | large | physics | `cylinder_support` | 49.86% [I] | 2.2 | register allocation (SSE scheduling, stack slots) |
| n22 | 0x00A6A1C0 | 11 | small | physics | `body_handle_dtor` | exact [V] | 1.2 | |
| n23 | 0x00B83C40 | 281 | medium | physics | `load_child_node` | 97.46% [I] | 2.1 | register allocation |
| n24 | 0x00AE0CF0 | 1,189 | large | physics | `cylinder_cut` | 65.51% [I] | 3.5 | register allocation (SSE common subexpressions) |
| n25 | 0x00AB48B0 | 37 | small | platform | `channel_slot` | exact [V] | 0.4 | |
| n26 | 0x00AB7E50 | 182 | medium | platform | `slot_pool_ctor` | 88.69% [I] | 1.8 | other (store forwarding, loop alignment) |
| n27 | 0x00ABACA0 | 549 | large | platform | `pssg_load` | 86.39% [I] | 4.2 | other (basic-block layout) |
| n28 | 0x00B30130 | 86 | small | physics | `joint_set_dtor` | exact [V] | 0.6 | |
| n29 | 0x00B2B4D0 | 120 | medium | physics | `collision_node_create` | exact [V] | 0.5 | |
| n30 | 0x00B12F80 | 724 | large | physics | `gravity_drag` | exact [V] | 2.1 | |
| n31 | 0x00A7D800 | 53 | small | physics | `island_add_body` | exact [V] | 0.8 | |
| n32 | 0x00B848E0 | 156 | medium | physics | `chunk_reader_ctor` | exact [V] | 0.9 | |
| n33 | 0x00B12710 | 507 | large | physics | `set_transform` | exact [V] | 3.4 | |
| n34 | 0x00A97E90 | 94 | small | data_io | `path_fill` | exact [V] | 1.4 | |
| n35 | 0x00B764B0 | 112 | medium | data_io | `resource_create` | exact [V] | 0.8 | |
| n36 | 0x00B73910 | 998 | large | data_io | `movement_schema` | 92.24% [I] | 4.6 | register allocation (stack slots shared by temporaries) |

The table's percentages are those of the published report. `match_trial.py one` diffs a unit
alone. It shows n06 at 99.98% and n11 at 99.83%, because without the other units' symbol map
one call or handler relocation names a linker-folded (ICF) target differently. The full
`run` maps those relocations, so both count as exact. Callees named along the way:
`str_copy` (0x00A66940) and `str_append` (0x00A668D0), both `__stdcall`; the tree helpers
`buy_node` (0x00ACEA50), `insert` (0x00ACF300) and `erase` (0x00ACF490); the allocator copy
(0x0046A760); the `Resource` constructor (0x00B74B20); and the matching placement
`operator delete` (0x00A66E50).

**Results.** 22 of 36 functions are exact (3,306 of 12,118 bytes). The other 14 are walls
(13 fuzzy, mean 79.8%, and n20 without source). The report rose from 75 to 3,381 matched
bytes (0.0074% to 0.3322%), fuzzy 0.9967%. Total clocked time was 68.1 minutes.

| Slice | Functions | Minutes | Exact bytes / attempted | Walls | Exact bytes per hour |
|---|---|---|---|---|---|
| small (< 100 B) | 12 | 11.9 | 450 / 491 | 1 (8%) | 2,270 |
| medium (100-399 B) | 12 | 17.0 | 952 / 2,112 | 4 (33%) | 3,360 |
| large (400-1,500 B) | 12 | 39.1 | 1,904 / 9,515 | 9 (75%) | 2,920 |
| physics | 24 | 40.7 | 2,805 / 8,358 | 8 | 4,140 |
| platform | 6 | 14.4 | 185 / 1,984 | 3 | 770 |
| data_io | 6 | 12.9 | 316 / 1,776 | 3 | 1,470 |
| first half (n01-n18) | 18 | 36.0 | 1,386 / 6,005 | 7 | 2,310 |
| second half (n19-n36) | 18 | 32.2 | 1,920 / 6,113 | 7 | 3,580 |
| **all** | **36** | **68.1** | **3,306 / 12,118** | **14 (39%)** | **2,910** |

Within physics, the rates were 2,860 B/h small, 3,240 B/h medium and 4,860 B/h large. The
large physics figure comes from the two rigid-body functions n30 and n33, which used headers
written for earlier units.

**Walls by reason** (task categories):

| Reason | Walls | Units |
|---|---|---|
| Register allocation | 10 | n03, n09, n12, n14, n15, n18, n21, n23, n24, n36 |
| Other | 3 | n16, n26, n27 |
| Unknown layout | 1 | n20 |
| Inlining | 0 | n36 was an inlining gap until the tree's base constructors were made `__forceinline` |
| Flags | 0 | |

SSE-intrinsic math accounts for 6 of the 10 register-allocation walls: n03, n12, n14, n15,
n21 and n24. Only two of the eight SSE-heavy physics functions matched (n30, n33).

**Shared headers paid off.** Both halves of the order have the same bin mix. The second half
ran 1.5 times faster in bytes per hour, with the same number of walls (7 each). The reuse was
concrete:

- the vector and rotation helpers of n24 carried into n30;
- the lane-select masks of n21 carried into n33;
- n30's `to_world` carried into n33;
- learning from n34 that `str_copy` is `__stdcall` lifted n27 by about one point.

Mapping EH handlers (`__ehhandler$...`) and string literals (`@string`) became routine. Once
a family's types existed, the next function of that family took 1-3 minutes. Early names
cost a little later: n12's type was renamed from `PhysPose` to `RigidBody` when n33 needed
the same class.

### Extrapolation to 5%

5% of the scope is 50,881 B. That was 50,806 B more than the 75 bytes matched before the
trial. The trial matched 3,306 B, which leaves **47,500 B**. The rates below are measured
clock rates (exact bytes per agent-hour). The forecast adds 15% for overhead: log entries,
the report run and publish check, the push gate, and tidying shared headers as they grow. An
agent-day here is 8 hours of matching work. The calendar figures assume each session gets
about 8 such hours a day. Parallel sessions are assumed to run at about 85% efficiency,
because they share `units.json` and the report and their pushes go one at a time. The
VC8 compile and objdiff loop does not take the cargo build lock, so the machine is not the
bottleneck.

| Case | Rate | Agent-hours | Agent-days | Calendar days: 1 / 2 / 3 sessions |
|---|---|---|---|---|
| Optimistic: second-half rate, family-ordered work | 3,600 B/h | 15 | 2 | 2 / 1 / 1 |
| Central: whole-trial rate | 2,900 B/h | 19 | 2.4 | 2.5 / 1.5 / 1 |
| Pessimistic: harder families, platform/data_io, relearning | 1,500 B/h | 36 | 4.5 | 4.5 / 2.7 / 1.8 |

So the range is **15-36 agent-hours (2-4.5 agent-days)**. In calendar time that is 2-5 days
for one session, 1-3 days for two and 1-2 days for three.

Main uncertainties:

- **Small sample.** There were 12 functions per bin and 2 per bin for platform and data_io.
  The large-bin exact share of 3 in 12 has a 95% interval of roughly 5-57%.
- **Family effects cut both ways.** The second-half speed-up came from staying within known
  families. A campaign that moves into new families pays the first-function cost again
  (n12 and n03 each took about 4 minutes and still walled).
- **Pool depletion.** The trial drew at random. A campaign picks the easiest functions first,
  which is faster at the start and slower later.
- **Daily throughput.** Calendar days depend on how many effective hours a session gets each
  day, which the coordinator's scheduling and limits set, not on the CPU.
- **Early stopping.** Walls were called after 4-10 variants, not at 45 minutes. A longer cap
  could turn the near misses into exact matches (n23 at 97.5%, n18 at 94.6%, n36 at 92.2%),
  but the trial did not measure that.
- **Report accounting.** ICF-folded callees, `@string` literal names and `#pragma
  function(memcpy)` each needed tooling or source tricks the first time. A new kind of
  relocation may again cost setup time.

### Cheapest path to 5%

- **Physics, medium and large, family by family.** At 3,200-4,900 B/h this is the best rate.
  Medium physics is 98,713 B and large physics is 232,132 B. At the trial's exact shares
  (39% and 29% of the bytes), that pool holds about 105 KB of matchable code, more than twice
  the remaining gap. Good families to work through: rigid-body and matrix code
  (n30, n33), containers over the engine allocator (n06, n17, n31) and EH-framed factories
  and destructors (n29, n35, n22, n28).
- **Small functions are reliable but slow per byte.** 11 of 12 matched, at 2,270 B/h. The
  whole small physics pool is only 41,578 B. Use them to fill gaps, not as the main route.
- **Avoid** SSE-intrinsic-heavy math (6 of 8 walled), platform code (770 B/h) and functions
  over 1,500 B (not sampled, and dominated by the same SSE and EH patterns).
- Prefer callers whose callees already have names. Every named callee removes one relocation
  mismatch from all of its callers.

### 5% push (from 7 December 2026)

The owner approved matching up to 5% of the scope. The work runs as parallel workers, one per
address range of the scope (about 40 functions each, in address order, so neighbouring
functions share one family header: `neon/b1A.h`, `b1B.h`, `b1C.h`, `b2F.h`, `b2A.h`, `b2B.h`,
`b2C.h`). The parent merges
each worker's units and symbols into units.json, re-runs the walls, runs the full report and
pushes about every +1%. Worker brief, lists, results and clocks are under ignored
`local/match-5pct/`.

| Push | Date | Exact bytes | Scope | Functions |
|---|---|---|---|---|
| F1155 (pilot) | 7 Dec 2026 | 75 | 0.0074% | 1 |
| F1162 (trial) | 7 Dec 2026 | 3,381 | 0.3322% | 24 |
| first push (F1164) | 7 Dec 2026 | 18,071 | 1.7758% | 135 |
| second push (F1167) | 7 Dec 2026 | 29,066 | 2.8563% | 209 |
| third push | 7 Dec 2026 | 57,592 | **5.6568%** | 408 |

From the third push the scope total is 1,018,108 B instead of 1,017,628 B: ten functions got
an `extent` (see "Third push"). Without that the claim still holds: (57,592 - 480) /
1,017,628 = 5.61%. The same figures, one row per push, are in `docs/progress/matching.tsv`,
which `tools/progress_report.py` draws as the "Engine code matched" series of `docs/progress/progress-light.svg` and `progress-dark.svg` and checks against report.json (`--check`).

**First push.** 145 functions attempted in four ranges plus the `/GS` unit: 111 exact
(14,690 B), 34 walls (fuzzy units kept with their source).

| Range | Functions | Exact | Exact bytes | Walls |
|---|---|---|---|---|
| b1A 0xA64000 (n101-n117) | 35 | 23 | 3,451 | 12 |
| b1B 0xAD8000 (n201-n238) | 38 | 24 | 3,461 | 14 |
| b1C 0xB24000 (n301-n344) | 44 | 39 | 4,725 | 5 |
| b2F 0xB34000 (n402-n428) | 25 | 22 | 2,341 | 3 |
| `/GS` unit (n150) | 3 | 3 | 712 | 0 |

The rate was about 14,700 B in 1.1 hours of wall clock with four workers and the parent, about
5 agent-hours in all, so roughly 3,000 B per agent-hour: the trial's central rate, now run in
parallel. ICF-folded functions (byte-identical, the linker kept another function's name for a
handler, vtable or tree erase) count as exact in the report; b1C has nine.

**Second push.** 101 functions attempted in three more ranges (two more were left: hub
constructors with an unknown allocator type): 74 exact (10,995 B), 27 walls.

| Range | Functions | Exact | Exact bytes | Walls |
|---|---|---|---|---|
| b2A 0xA68000 (n501-n545) | 45 | 34 | 4,941 | 11 |
| b2B 0xA6C000 (n601-n622) | 22 | 16 | 3,366 | 6 |
| b2C 0xB2D000 (n701-n734) | 34 | 24 | 2,688 | 10 |

The workers' matching clocks add up to about 2.8 hours for the 10,995 B, about 3,900 B per
worker-hour; with reading, merges and re-runs it stays near the first push's 3,000 B per
agent-hour, above the 1,500 B/h stop line. The b2C walls are five template pairs: each shape
appears twice with the same size and score (n701/n722, n706, n710/n727, n711/n728, n716/n732),
so one fix would close two.

**Second push walls by reason** (27):

| Reason | Walls | Units |
|---|---|---|
| Register allocation or scheduling | 16 | n501, n508, n526, n537, n543, n605, n701, n706, n710, n711, n714, n716, n722, n727, n728, n732 |
| Referent (a declared type differs from the original's) | 3 | n506 (the original tests a byte: the callee takes `bool`), n544 (allocator type unknown), n619 (allocator test) |
| Catch funclet outside the reference bounds | 3 | n523, n539, n616 |
| Tool | 2 | n613 (the delinker zeroes relocation addends), n534 (references to the high half of 64-bit statics do not pair; also a register wall) |
| Call set plus registers | 1 | n527 (hash map insert) |
| Dead-code folding | 1 | n615 |
| Stack slot packing | 1 | n622 (99.76%) |

New levers of the second push: STL internals match through explicit instantiation
(`template class std::_Tree<...>;`) rather than through a use that instantiates them; an inline
`Heap::destroy` helper reproduces the original's register use in a destructor; reading an
owner pointer into a named local before a virtual call fixes the call's shape; an inline base
class carries a lock member. n507 closed at the merge when another range's symbol names made
its mid-table references pair.

**First push walls by reason** (worker classification, after the parent's re-runs; 34 in all):

| Reason | Walls | Units |
|---|---|---|
| Register allocation or scheduling | 17 | n102, n107 (3), n117, n201, n218-n220, n231, n232, n234, n236, n237, n408, n409, n411 |
| Control flow, block layout or loop shape | 4 | n108, n112, n225, n335 |
| Stack slot packing | 3 | n224, n322, n344 |
| Instruction selection | 2 | n101 (the original re-reads the volatile reference count with `cmp [mem], 0` after the decrement; VC8 SP1 loads it into a register), n104 |
| Jump table | 2 | n204 (layout), n115 (the reference ends before its tables, the candidate COMDAT includes them) |
| Catch funclet outside the reference bounds | 2 | n321, n342 |
| Inlining | 2 | n114 (VC8 inlines a call the original makes), n233 (STL helpers out of line in the original) |
| ICF handler at a size boundary | 1 | n235 |
| Other | 1 | n109 (97.91%) |

**Wall method.** Before a wall was called register allocation, it was classified in four steps
(referent, call set, control flow, register/schedule), and the register levers were tried one
at a time. The method follows the wall-identifier skill of lemiur's Game-Decompilation-Skill
(CC BY 4.0) and the register model of c2scope's `docs/c2/regalloc.md` (MIT); see
LICENSES/ for both notices. What closed walls:

| Lever | Closed | Functions |
|---|---|---|
| Scratch cursor: name an intermediate pointer a programmer would name | 11 (1,243 B) | n416-n422 (`JointScene* scene`), n214-n217 (`JointSpace* space`) |
| Stack slot sharing through `__forceinline` helper scopes, plus a single-exit result | 1 (256 B) | n150 RecordHeader::read |
| Referent: a missing symbol entry for an in-unit callee | 2 (456 B) | n150 RecordEntry::read and RecordInfo::read |
| `/GS` per unit (flags) | 3 (712 B) | n150; n101 rose from 75.55% to 97.89% |
| Aggregate pair argument; `int` accessor | 0 (raised) | n36 92.24% to 99.43%, n23 97.46% to 99.39% |

Not closed by the levers: n201, n218-n220 (one to four tries each), n101 (an instruction
selection wall, above). n18, n23, n36, n408, n411, n219 and n220 wait for c2scope's tracer.

**c2scope tracer on the walls (7 December 2026).** c2scope b0fd622 set up in its own folder
(`local/third_party/`, toolchain junctions under `local/c2scope-tc/`): its setup check passed
305 of 320, the 15 failures environment-only as in the first try. `c2trace regmap` (source-level
`--func` name, the original's code read from the unpacked executable by `re_common.PE`) compares
every variable's register with the original's: n18 56 variables, 47 agree; n23 29, 25; n36 81,
74; n219 15, 14; n220 20, 18 (the destructor needs the class-qualified form `EntryTable::~EntryTable`). The
disagreements point at scratch-register rotation picks, not at a missing source shape, except
in n18, where they cluster on the branch case's operands. Trying source shapes there with a
scripted variant runner (each variant applied, diffed and reverted) found one lever: naming the
count table and the record index (`unsigned* counts = child_counts->counts; int rec = *record;
unsigned count = counts[rec];`) lifts n18 from 94.64% to 99.05%. What is left is ecx and edx
exchanged around the `TreeBranch` constructor's arguments; nine further variants (a named
`AllocRef`, `this->allocator`, `const` and signedness changes, `names[rec]`, reordering the two
names, a named `TreeBranch*`, an `int` loop) did not move it or made it worse. Earlier tries in
the same run (a `TreeReader* self` alias: 96.11%) are superseded. No exact function gained, so the matched bytes stay 57,592.

**Third push.** Seven more ranges with their own family headers (`neon/b2D.h`, `b2E.h`,
`b2G.h`, `b3A.h`, `b3B.h`, `b3C.h`, `b3D.h`), two wall-retry workers (r1 on b2C/b2E/b2F, r2 on
b2A/b2D/b2F) and one tool change. +199 functions, +28,526 B, from 2.8563% to **5.6568%**.

| Range | Functions | Exact | Exact bytes | Walls |
|---|---|---|---|---|
| b2D (n801-n839) | 39 | 34 | 3,976 | 5 |
| b2E (n901-n923) | 23 | 19 | 2,748 | 4 |
| b2G (n1001-n1032) | 32 | 24 | 3,597 | 8 |
| b3A (n1101-n1140) | 40 | 37 | 5,496 | 3 |
| b3B (n1201-n1240) | 40 | 36 | 5,203 | 4 |
| b3C (n1301-n1327) | 27 | 26 | 2,729 | 1 |
| b3D (n1401-n1406) | 6 | 5 | 809 | 1 |

The other functions are the wall retries and the extent closures in older ranges: r1 closed
10 functions (2,230 B: n408, n706, n710, n711, n714, n716, n727, n728, n732, n907); r2 closed 3
(818 B: n409, n411, n501) and raised n835 from 96.62% to 99.19%, n544 from 71.44% to 90.74% and
n1011 from 83.51% to 85.00%; extents closed six older walls (n115, n204, n321, n523, n539,
n616) besides n1103, n1117 and n1403 inside the new ranges.

`extent`: a unit function may name an exclusive end address. The reference then runs to it
instead of to Ghidra's body end, so a catch funclet or a jump table that the compiler emits
after the body belongs to the function, as in the candidate COMDAT. Ten functions use it
(+480 B on the scope total). It closed 9 walls; n1021 (89.71%) keeps an allocator-shape gap.
The build also changed: cl gets at most 40 sources per call, stale objects are deleted, and a
failing source no longer skips the other batches (each batch runs; the exit code says one
failed). A name pass from identical-code folding (`icf_names`) was tried and dropped: it gave
no exact function the objdiff names did not already give.

Rate: the third push ran from about 16:30 to 17:53 (UTC+2), about 1.4 hours of wall clock
with at most four workers and the parent, so at least 4,000 B per agent-hour. Seven worker
clocks add up to 3.3 hours (b2D 38 min, b2G 42, b3A 35, b3B 34, b3C 19, r2 19, b3D 13; b2E and
r1 kept no total).

**Third push walls by reason** (26 in the new ranges, after the retries):

| Reason | Walls | Units |
|---|---|---|
| Register allocation or scheduling | 13 | n835 (99.19%), n836 (99.84%), n1006, n1011, n1017 (also instruction selection), n1108, n1129, n1237-n1240 (alias analysis around a SharedRef copy), n1312, n1406 |
| Instruction selection | 3 | n902, n916, n918: VC8 SP1 hoists `mov reg,[obj]; add reg,0x38` before the arguments of a virtual call in a loop; the original folds it into `call [reg+0x38]`. No flag or source shape tried removed it (r1), so it may be a compiler-build difference |
| Control flow | 3 | n837-n839 (an EH state flag whose bit 0 is set but never tested) |
| Stack slot packing | 3 | n915 (99.63%), n1016 (99.98%), n1019 |
| Referent | 2 | n1119, n1021 (allocator shape) |
| Other (EH state or frame shape) | 2 | n1002, n1029 |

Older walls reclassified by r2: n527 is a referent wall (the original's `vector::resize` takes
the fill value by reference, a different STL version); n543 and n544 stay register walls.

What closed walls in the third push:

| Lever | Closed | Functions |
|---|---|---|
| `extent` (tool) | 9 | n115, n204, n321, n523, n539, n616, n1103, n1117, n1403 |
| Wall retry r1: named destination and element pointers, member order in `set_capacity`, `int result` chaining | 10 (2,230 B) | as above |
| Wall retry r2: inline allocate/shrink/release helpers on the allocator, a TextBuf copy assignment, an explicit arena handle constructor | 3 (818 B) | n409, n411, n501 |
| c2scope register trace | 0 | n1108 diagnosed (9 of 17 variables agree; the pack's `or` operand order differs and three temporaries come from a phase the trace does not cover); two pack-order variants both stayed at 75% |

The four-step wall classification (lemiur's wall-identifier) was applied by every worker before
a wall was called register allocation. It moved n527, n1021 and n1119 out of the register class
and pointed the retries at shape levers, which closed the 13 retry functions. New source shapes
from the range workers: local declaration order changes register choice (b3B); a user-declared
empty destructor produces the derived vptr store; `bool usable = heap != 0; if (usable)` in heap
deallocation (b3D); map-erasing destroy loops need named heap and data locals and
`next = erase(it); it = next;`; a constructor that takes the heap and initialises the allocator
first gives the vector constructor's store order (b3C); a named `count = size()` local stops
MSVC from factoring size arithmetic (b2E, n915 from 92.6% to 99.6%); writing std::set `_Insert`
as the VC8 template with explicit instantiation is exact (b2E).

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

**Neon and EGO.** GRID is usually described as the first game on Codemasters' EGO engine.
Public sources (for example the Wikipedia article on the EGO engine) describe EGO as a
development of Neon, the engine Codemasters built with Sony and used for Colin McRae: DiRT
(2007). That lineage is outside knowledge, not checked against the binary. What the binary
itself shows (observation, strings of the Steam `grid.exe`, 7 December 2026): the engine's
messages name it Neon (`--- Neon Error ---`, `Neon Thread`, function names such as
`neon::NeMemoryCyclic::allocateAligned`), and its source paths sit under an `external\neon\`
folder of the build tree. No string names an EGO engine. DRIG therefore calls this block the
Neon engine library: it is the core of what was released as EGO, named the way `grid.exe`
names it.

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
left out of them, so the total is the scope's 1,017,628 bytes plus the 480 B that ten
`extent` fields add (1,018,108; see "5% push", "Third push").

| Report measure (Neon engine library) | Value |
|---|---|
| Code bytes matched exactly / total (`matched_code_percent`) | 57,592 / 1,018,108 (**5.6568%**) |
| `fuzzy_match_percent` (size-weighted) | **8.0176%** (8.0157% before the n18 lever) |
| Functions matched / total | 408 / 3,959 (10.31%) |
| Category `physics` | 42,854 / 592,085 bytes (7.238%), fuzzy 10.581%, 298 / 1,792 functions |
| Category `platform` | 3,649 / 169,274 bytes (2.156%), fuzzy 3.168%, 30 / 1,001 functions |
| Category `data_io` | 11,089 / 256,749 bytes (4.319%), fuzzy 5.303%, 80 / 1,166 functions |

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
| [decomp.fun](https://decomp.fun/submit/) | Public repo; a default-branch workflow uploading an objdiff report artifact with "report" in its name (fork PR runs do not count); at least **5% of code decompiled** (matched code bytes / total code bytes of the report); at least **half of the files the report counts as decompiled must exist in the repo**; the game picked from a Wikidata list (Windows); submitting account at least 30 days old; at most 3 submissions a day; fully automatic. Scoped report: its 5% is taken over the report's total, so over the scope. | Submitted 7 December 2026 at 5.6568%; the automatic check had not finished when last read (see "Submissions"). | Check result | None unless the check refuses. |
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
| decomp.fun | Submitted, check pending. Sent 7 December 2026 from the owner's signed-in GitHub session after the owner's go-ahead: repository `PipeKnight/drig-race-driver`, system Windows, game typed as "Race Driver: Grid" (Wikidata Q978768). The form has only these three fields, so no description or scope wording was sent. The POST was answered 200 and the page showed "Checking PipeKnight/drig-race-driver…"; at least 40 minutes later it still did, `/submissions.json` had no entry for DRIG (newest entry 1 December 2026) and `/PipeKnight/drig-race-driver/` answered 404. Two refusal reasons seen on other projects in its public list could apply here: "the progress report's numbers don't add up (totals, matched sizes and per-file sizes disagree)" (a scoped report whose `unmatched-CATEGORY` units carry the rest of the scope) and the source-file share (our `source_path` values are relative to `docs/re/objdiff_pilot/`). Record the verdict here when it arrives. Checked again 12 December 2026: still no DRIG entry and the page answers 404, but `/submissions.json` holds no entry from anyone after 1 December 2026 either, so the site's checker looks stalled rather than DRIG refused. A second submission needs the owner's word. | [decomp.fun/PipeKnight/drig-race-driver](https://decomp.fun/PipeKnight/drig-race-driver/) (once listed) | None beyond the site's existing sign-in. |
| suivi-decomp, decomp.dev (old) | Skipped: repository 404; closed to new projects. | — | None. |

Provenance wording: the descriptions say DRIG is "built with AI agents". The owner chose
"AI-assisted" for Recomp (7 December 2026). The README Disclaimer, in the owner's words, still
calls the project entirely AI-made, so Recomp may keep its label until the README says otherwise;
decompilati.onl's "mainly AI-generated" box stays unticked.

### Gaps

- **decomp.fun 5%.** Reached by the third push of the 5% push: 57,592 of 1,018,108 bytes
  (5.6568%; see "Matching rate"). The paragraph below was written before the trial.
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
